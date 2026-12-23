//! Kalender und Termine. Wie bei den Mails sind alle Schreibvorgänge
//! wiederholbar; nicht gelieferte Felder behalten ihren bisherigen Wert.

use std::collections::HashSet;

use sqlx::{Row, SqliteConnection};

use super::{Db, from_json, to_json};
use crate::model::{BodyType, Calendar, Event, MessageBody, Recipient};

/// Präfix der Sync-Stände für die Termine eines Kalenders.
fn events_resource_prefix(calendar_id: &str) -> String {
    format!("events:{calendar_id}:")
}

/// Sync-Stand der Termine eines Kalenders im Zeitraum `window_key`. Der
/// Zeitraum gehört zum Namen, weil ein Delta-Link nur für den Zeitraum gilt,
/// mit dem der Abgleich begann.
pub fn events_resource(calendar_id: &str, window_key: &str) -> String {
    format!("{}{window_key}", events_resource_prefix(calendar_id))
}

/// Verwirft die Sync-Stände eines Kalenders außer `keep`, etwa wenn sich der
/// Zeitraum verschoben hat. Der nächste Abgleich lädt den Bestand dann neu.
pub async fn clear_event_sync_states_except(
    db: &Db,
    account_id: &str,
    calendar_id: &str,
    keep: &str,
) -> sqlx::Result<()> {
    sqlx::query(
        "DELETE FROM sync_state
         WHERE account_id = ? AND substr(resource, 1, ?) = ? AND resource <> ?",
    )
    .bind(account_id)
    .bind(events_resource_prefix(calendar_id).chars().count() as i64)
    .bind(events_resource_prefix(calendar_id))
    .bind(keep)
    .execute(db)
    .await?;
    Ok(())
}

// ---------- Kalender ----------

/// Legt einen Kalender an oder aktualisiert ihn; `position` ist seine Stelle
/// in der Liste des Anbieters.
pub async fn upsert_calendar(
    conn: &mut SqliteConnection,
    account_id: &str,
    calendar: &Calendar,
    position: i64,
) -> sqlx::Result<()> {
    let owner = calendar.owner.as_ref();
    sqlx::query(
        "INSERT INTO calendar
             (account_id, id, name, color, hex_color, is_default, can_edit, teams_meetings,
              owner_name, owner_address, position)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT (account_id, id) DO UPDATE SET
             name          = COALESCE(excluded.name,          calendar.name),
             color         = COALESCE(excluded.color,         calendar.color),
             hex_color     = COALESCE(excluded.hex_color,     calendar.hex_color),
             is_default    = excluded.is_default,
             can_edit      = COALESCE(excluded.can_edit,      calendar.can_edit),
             teams_meetings = COALESCE(excluded.teams_meetings, calendar.teams_meetings),
             owner_name    = COALESCE(excluded.owner_name,    calendar.owner_name),
             owner_address = COALESCE(excluded.owner_address, calendar.owner_address),
             position      = excluded.position",
    )
    .bind(account_id)
    .bind(&calendar.id)
    .bind(&calendar.name)
    .bind(&calendar.color)
    .bind(&calendar.hex_color)
    .bind(calendar.is_default)
    .bind(calendar.can_edit)
    .bind(calendar.teams_meetings)
    .bind(owner.and_then(|o| o.name.as_deref()))
    .bind(owner.and_then(|o| o.address.as_deref()))
    .bind(position)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Löscht einen Kalender samt seinen Terminen und Sync-Ständen.
pub async fn delete_calendar(
    conn: &mut SqliteConnection,
    account_id: &str,
    calendar_id: &str,
) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM event WHERE account_id = ? AND calendar_id = ?")
        .bind(account_id)
        .bind(calendar_id)
        .execute(&mut *conn)
        .await?;
    let prefix = events_resource_prefix(calendar_id);
    sqlx::query("DELETE FROM sync_state WHERE account_id = ? AND substr(resource, 1, ?) = ?")
        .bind(account_id)
        .bind(prefix.chars().count() as i64)
        .bind(&prefix)
        .execute(&mut *conn)
        .await?;
    sqlx::query("DELETE FROM calendar WHERE account_id = ? AND id = ?")
        .bind(account_id)
        .bind(calendar_id)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

pub async fn calendar_ids(
    conn: &mut SqliteConnection,
    account_id: &str,
) -> sqlx::Result<HashSet<String>> {
    let ids: Vec<String> = sqlx::query_scalar("SELECT id FROM calendar WHERE account_id = ?")
        .bind(account_id)
        .fetch_all(&mut *conn)
        .await?;
    Ok(ids.into_iter().collect())
}

/// Alle Kalender eines Kontos, der Standardkalender zuerst, sonst in der
/// Reihenfolge des Anbieters.
pub async fn list_calendars(db: &Db, account_id: &str) -> sqlx::Result<Vec<Calendar>> {
    let mut conn = db.acquire().await?;
    list_calendars_in(&mut conn, account_id).await
}

/// Wie `list_calendars`, innerhalb einer Transaktion.
pub async fn list_calendars_in(
    conn: &mut SqliteConnection,
    account_id: &str,
) -> sqlx::Result<Vec<Calendar>> {
    let rows = sqlx::query(
        "SELECT id, name, color, hex_color, is_default, can_edit, teams_meetings,
                owner_name, owner_address
         FROM calendar WHERE account_id = ?
         ORDER BY is_default DESC, position, name COLLATE NOCASE, id",
    )
    .bind(account_id)
    .fetch_all(&mut *conn)
    .await?;
    rows.iter()
        .map(|r| {
            let owner_name: Option<String> = r.try_get("owner_name")?;
            let owner_address: Option<String> = r.try_get("owner_address")?;
            Ok(Calendar {
                id: r.try_get("id")?,
                name: r.try_get("name")?,
                color: r.try_get("color")?,
                hex_color: r.try_get("hex_color")?,
                is_default: r.try_get("is_default")?,
                can_edit: r.try_get("can_edit")?,
                teams_meetings: r.try_get("teams_meetings")?,
                owner: (owner_name.is_some() || owner_address.is_some()).then_some(Recipient {
                    name: owner_name,
                    address: owner_address,
                }),
            })
        })
        .collect()
}

// ---------- Termine ----------

/// Spalten, die `event_from_row` liest.
macro_rules! event_columns {
    () => {
        "id, calendar_id, series_master_id, event_type, subject, body_preview, body_type,
         body_content, start_at, end_at, is_all_day, location, organizer_name,
         organizer_address, attendees, response_status, response_requested, is_organizer,
         is_cancelled, show_as, sensitivity, is_online_meeting, join_url, categories,
         is_reminder_on, reminder_minutes, has_attachments"
    };
}

/// Legt einen Termin an oder aktualisiert ihn. Der Kalender wird immer übernommen.
pub async fn upsert_event(
    conn: &mut SqliteConnection,
    account_id: &str,
    event: &Event,
) -> sqlx::Result<()> {
    let organizer = event.organizer.as_ref();
    let body = event.body.as_ref();
    sqlx::query(
        "INSERT INTO event
             (account_id, id, calendar_id, series_master_id, event_type, subject, body_preview,
              body_type, body_content, start_at, end_at, is_all_day, location, organizer_name,
              organizer_address, attendees, response_status, response_requested, is_organizer,
              is_cancelled, show_as, sensitivity, is_online_meeting, join_url, categories,
              is_reminder_on, reminder_minutes, has_attachments)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT (account_id, id) DO UPDATE SET
             calendar_id        = excluded.calendar_id,
             series_master_id   = COALESCE(excluded.series_master_id,   event.series_master_id),
             event_type         = COALESCE(excluded.event_type,         event.event_type),
             subject            = COALESCE(excluded.subject,            event.subject),
             body_preview       = COALESCE(excluded.body_preview,       event.body_preview),
             body_type          = COALESCE(excluded.body_type,          event.body_type),
             body_content       = COALESCE(excluded.body_content,       event.body_content),
             start_at           = COALESCE(excluded.start_at,           event.start_at),
             end_at             = COALESCE(excluded.end_at,             event.end_at),
             is_all_day         = COALESCE(excluded.is_all_day,         event.is_all_day),
             location           = COALESCE(excluded.location,           event.location),
             organizer_name     = COALESCE(excluded.organizer_name,     event.organizer_name),
             organizer_address  = COALESCE(excluded.organizer_address,  event.organizer_address),
             attendees          = COALESCE(excluded.attendees,          event.attendees),
             response_status    = COALESCE(excluded.response_status,    event.response_status),
             response_requested = COALESCE(excluded.response_requested, event.response_requested),
             is_organizer       = COALESCE(excluded.is_organizer,       event.is_organizer),
             is_cancelled       = COALESCE(excluded.is_cancelled,       event.is_cancelled),
             show_as            = COALESCE(excluded.show_as,            event.show_as),
             sensitivity        = COALESCE(excluded.sensitivity,        event.sensitivity),
             is_online_meeting  = COALESCE(excluded.is_online_meeting,  event.is_online_meeting),
             join_url           = COALESCE(excluded.join_url,           event.join_url),
             categories         = COALESCE(excluded.categories,         event.categories),
             is_reminder_on     = COALESCE(excluded.is_reminder_on,     event.is_reminder_on),
             reminder_minutes   = COALESCE(excluded.reminder_minutes,   event.reminder_minutes),
             has_attachments    = COALESCE(excluded.has_attachments,    event.has_attachments)",
    )
    .bind(account_id)
    .bind(&event.id)
    .bind(&event.calendar_id)
    .bind(&event.series_master_id)
    .bind(&event.event_type)
    .bind(&event.subject)
    .bind(&event.body_preview)
    .bind(body.map(|b| b.content_type.as_str()))
    .bind(body.map(|b| b.content.as_str()))
    .bind(&event.start)
    .bind(&event.end)
    .bind(event.is_all_day)
    .bind(&event.location)
    .bind(organizer.and_then(|o| o.name.as_deref()))
    .bind(organizer.and_then(|o| o.address.as_deref()))
    .bind(to_json(&event.attendees))
    .bind(&event.response_status)
    .bind(event.response_requested)
    .bind(event.is_organizer)
    .bind(event.is_cancelled)
    .bind(&event.show_as)
    .bind(&event.sensitivity)
    .bind(event.is_online_meeting)
    .bind(&event.join_url)
    .bind(to_json(&event.categories))
    .bind(event.is_reminder_on)
    .bind(event.reminder_minutes)
    .bind(event.has_attachments)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Löscht einen Termin, aber nur, wenn er noch im genannten Kalender liegt;
/// sonst könnte eine späte Meldung einen verschobenen Termin löschen.
pub async fn delete_event_in_calendar(
    conn: &mut SqliteConnection,
    account_id: &str,
    calendar_id: &str,
    event_id: &str,
) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM event WHERE account_id = ? AND calendar_id = ? AND id = ?")
        .bind(account_id)
        .bind(calendar_id)
        .bind(event_id)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

pub async fn event_ids_in_calendar(
    conn: &mut SqliteConnection,
    account_id: &str,
    calendar_id: &str,
) -> sqlx::Result<HashSet<String>> {
    let ids: Vec<String> =
        // Neue Termine, die es beim Anbieter noch nicht gibt, fehlen bei ihm
        // naturgemäß; ein Vollabgleich darf sie nicht aussortieren.
        sqlx::query_scalar(
            "SELECT id FROM event
             WHERE account_id = ? AND calendar_id = ? AND substr(id, 1, 6) <> 'local:'",
        )
            .bind(account_id)
            .bind(calendar_id)
            .fetch_all(&mut *conn)
            .await?;
    Ok(ids.into_iter().collect())
}

/// Termine aller Kalender, die den Zeitraum `[start, end)` berühren, nach
/// Beginn sortiert. `start` und `end` sind UTC im Format der Termine.
/// Ein Termin ohne Dauer zählt, wenn er im Zeitraum beginnt.
pub async fn events_between(
    db: &Db,
    account_id: &str,
    start: &str,
    end: &str,
) -> sqlx::Result<Vec<Event>> {
    let rows = sqlx::query(concat!(
        "SELECT ",
        event_columns!(),
        " FROM event
         WHERE account_id = ?1 AND start_at < ?3
           AND (end_at > ?2 OR (end_at = start_at AND start_at >= ?2))
         ORDER BY start_at, end_at DESC, id"
    ))
    .bind(account_id)
    .bind(start)
    .bind(end)
    .fetch_all(db)
    .await?;
    rows.iter().map(event_from_row).collect()
}

/// Termine mit einer der `addresses` (kleingeschrieben) als Organisator oder
/// Teilnehmer: die letzten `limit` vor `now` und die nächsten `limit` ab dann,
/// nach Beginn sortiert. Abgesagte und selbst abgelehnte fehlen.
pub async fn person_events(
    db: &Db,
    account_id: &str,
    addresses: &[String],
    now: &str,
    limit: i64,
) -> sqlx::Result<Vec<Event>> {
    let rows = sqlx::query(concat!(
        "WITH hit AS (
             SELECT * FROM event
             WHERE account_id = ?1
               AND COALESCE(is_cancelled, 0) = 0
               AND COALESCE(response_status, '') <> 'declined'
               AND (lower(organizer_address) IN (SELECT value FROM json_each(?2))
                    OR EXISTS (
                         SELECT 1 FROM json_each(COALESCE(NULLIF(attendees, ''), '[]')) a
                         WHERE lower(json_extract(a.value, '$.address'))
                               IN (SELECT value FROM json_each(?2))))
         )
         SELECT ",
        event_columns!(),
        " FROM (
             SELECT * FROM (SELECT * FROM hit WHERE end_at <= ?3
                            ORDER BY start_at DESC, id LIMIT ?4)
             UNION ALL
             SELECT * FROM (SELECT * FROM hit WHERE end_at > ?3
                            ORDER BY start_at, id LIMIT ?4)
         )
         ORDER BY start_at, id"
    ))
    .bind(account_id)
    .bind(serde_json::json!(addresses).to_string())
    .bind(now)
    .bind(limit)
    .fetch_all(db)
    .await?;
    rows.iter().map(event_from_row).collect()
}

pub async fn get_event(db: &Db, account_id: &str, event_id: &str) -> sqlx::Result<Option<Event>> {
    let row = sqlx::query(concat!(
        "SELECT ",
        event_columns!(),
        " FROM event WHERE account_id = ? AND id = ?"
    ))
    .bind(account_id)
    .bind(event_id)
    .fetch_optional(db)
    .await?;
    row.as_ref().map(event_from_row).transpose()
}

// ---------- Erinnerungen ----------

/// Termine mit Erinnerung, die in `[start, end)` beginnen und für diesen
/// Beginn noch nicht gemeldet wurden. Abgesagte und selbst abgelehnte
/// Termine erinnern nicht. Ob eine Erinnerung fällig ist, entscheidet der
/// Aufrufer (ganztägige Termine beginnen in Ortszeit).
pub async fn reminder_candidates(
    db: &Db,
    account_id: &str,
    start: &str,
    end: &str,
) -> sqlx::Result<Vec<Event>> {
    let rows = sqlx::query(concat!(
        "SELECT ",
        event_columns!(),
        " FROM event e
         WHERE account_id = ?1 AND start_at >= ?2 AND start_at < ?3
           AND is_reminder_on = 1 AND reminder_minutes IS NOT NULL
           AND COALESCE(is_cancelled, 0) = 0
           AND COALESCE(response_status, '') <> 'declined'
           AND NOT EXISTS (
               SELECT 1 FROM reminder_notified r
               WHERE r.account_id = e.account_id AND r.event_id = e.id
                 AND r.start_at = e.start_at)
         ORDER BY start_at, id"
    ))
    .bind(account_id)
    .bind(start)
    .bind(end)
    .fetch_all(db)
    .await?;
    rows.iter().map(event_from_row).collect()
}

/// Merkt sich, dass die Erinnerung des Termins mit diesem Beginn gemeldet ist.
pub async fn mark_reminder_notified(
    db: &Db,
    account_id: &str,
    event_id: &str,
    start: &str,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO reminder_notified (account_id, event_id, start_at) VALUES (?, ?, ?)
         ON CONFLICT DO NOTHING",
    )
    .bind(account_id)
    .bind(event_id)
    .bind(start)
    .execute(db)
    .await?;
    Ok(())
}

/// Vergisst gemeldete Erinnerungen an Termine, die vor `before` begannen.
pub async fn prune_reminder_notified(db: &Db, account_id: &str, before: &str) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM reminder_notified WHERE account_id = ? AND start_at < ?")
        .bind(account_id)
        .bind(before)
        .execute(db)
        .await?;
    Ok(())
}

/// Löscht einen Termin, gleich in welchem Kalender.
pub async fn delete_event(
    conn: &mut SqliteConnection,
    account_id: &str,
    event_id: &str,
) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM event WHERE account_id = ? AND id = ?")
        .bind(account_id)
        .bind(event_id)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

/// Löscht alle gespeicherten Vorkommen und Ausnahmen einer Serie.
pub async fn delete_series(
    conn: &mut SqliteConnection,
    account_id: &str,
    series_master_id: &str,
) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM event WHERE account_id = ? AND series_master_id = ?")
        .bind(account_id)
        .bind(series_master_id)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

/// Wendet eine Änderung lokal auf alle Vorkommen einer Serie an. Nur die
/// Felder von `change`, die `Some` sind, ändern sich. Mit `shift` beginnt
/// jedes Vorkommen um so viele Minuten verschoben und dauert so lange; das
/// ist eine Näherung, bis der Abgleich die Serie vom Anbieter bringt.
pub async fn update_series_local(
    conn: &mut SqliteConnection,
    account_id: &str,
    series_master_id: &str,
    change: &Event,
    shift: Option<(i64, i64)>,
) -> sqlx::Result<()> {
    let body = change.body.as_ref();
    sqlx::query(
        "UPDATE event SET
             subject            = COALESCE(?, subject),
             location           = COALESCE(?, location),
             body_type          = COALESCE(?, body_type),
             body_content       = COALESCE(?, body_content),
             attendees          = COALESCE(?, attendees),
             show_as            = COALESCE(?, show_as),
             sensitivity        = COALESCE(?, sensitivity),
             is_reminder_on     = COALESCE(?, is_reminder_on),
             reminder_minutes   = COALESCE(?, reminder_minutes),
             response_status    = COALESCE(?, response_status),
             is_online_meeting  = COALESCE(?, is_online_meeting)
         WHERE account_id = ? AND series_master_id = ?",
    )
    .bind(&change.subject)
    .bind(&change.location)
    .bind(body.map(|b| b.content_type.as_str()))
    .bind(body.map(|b| b.content.as_str()))
    .bind(to_json(&change.attendees))
    .bind(&change.show_as)
    .bind(&change.sensitivity)
    .bind(change.is_reminder_on)
    .bind(change.reminder_minutes)
    .bind(&change.response_status)
    .bind(change.is_online_meeting)
    .bind(account_id)
    .bind(series_master_id)
    .execute(&mut *conn)
    .await?;
    if let Some((delta, duration)) = shift {
        sqlx::query(
            "UPDATE event SET
                 start_at = strftime('%Y-%m-%dT%H:%M:%SZ', start_at, ?1),
                 end_at   = strftime('%Y-%m-%dT%H:%M:%SZ', start_at, ?1, ?2)
             WHERE account_id = ?3 AND series_master_id = ?4 AND start_at IS NOT NULL",
        )
        .bind(format!("{delta:+} minutes"))
        .bind(format!("{duration:+} minutes"))
        .bind(account_id)
        .bind(series_master_id)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

fn event_from_row(r: &sqlx::sqlite::SqliteRow) -> sqlx::Result<Event> {
    let organizer_name: Option<String> = r.try_get("organizer_name")?;
    let organizer_address: Option<String> = r.try_get("organizer_address")?;
    let body_type: Option<String> = r.try_get("body_type")?;
    let body_content: Option<String> = r.try_get("body_content")?;
    Ok(Event {
        id: r.try_get("id")?,
        calendar_id: r.try_get("calendar_id")?,
        series_master_id: r.try_get("series_master_id")?,
        event_type: r.try_get("event_type")?,
        subject: r.try_get("subject")?,
        body_preview: r.try_get("body_preview")?,
        body: match (body_type.as_deref().and_then(BodyType::parse), body_content) {
            (Some(content_type), Some(content)) => Some(MessageBody {
                content_type,
                content,
            }),
            _ => None,
        },
        start: r.try_get("start_at")?,
        end: r.try_get("end_at")?,
        is_all_day: r.try_get("is_all_day")?,
        location: r.try_get("location")?,
        organizer: (organizer_name.is_some() || organizer_address.is_some()).then_some(Recipient {
            name: organizer_name,
            address: organizer_address,
        }),
        attendees: from_json(r.try_get("attendees")?)?,
        response_status: r.try_get("response_status")?,
        response_requested: r.try_get("response_requested")?,
        is_organizer: r.try_get("is_organizer")?,
        is_cancelled: r.try_get("is_cancelled")?,
        show_as: r.try_get("show_as")?,
        sensitivity: r.try_get("sensitivity")?,
        is_online_meeting: r.try_get("is_online_meeting")?,
        join_url: r.try_get("join_url")?,
        categories: from_json(r.try_get("categories")?)?,
        is_reminder_on: r.try_get("is_reminder_on")?,
        reminder_minutes: r.try_get("reminder_minutes")?,
        has_attachments: r.try_get("has_attachments")?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{delta_link, open_in_memory, set_delta_link, upsert_account};
    use crate::model::Attendee;

    const ACCOUNT: &str = "acc-1";

    async fn setup() -> Db {
        let db = open_in_memory().await;
        upsert_account(&db, ACCOUNT, "alex@example.org", None)
            .await
            .unwrap();
        db
    }

    fn event(id: &str, start: &str, end: &str) -> Event {
        Event {
            id: id.into(),
            calendar_id: "cal-1".into(),
            subject: Some(id.into()),
            start: Some(start.into()),
            end: Some(end.into()),
            ..Event::default()
        }
    }

    #[tokio::test]
    async fn person_events_find_organizer_and_attendees_around_now() {
        let db = setup().await;
        let mut conn = db.acquire().await.unwrap();
        let anna = |id: &str, start: &str, end: &str| Event {
            organizer: Some(Recipient {
                name: None,
                address: Some("Anna@Example.org".into()),
            }),
            ..event(id, start, end)
        };
        let events = [
            anna("old", "2026-12-01T09:00:00Z", "2026-12-01T10:00:00Z"),
            anna("last", "2026-12-16T09:00:00Z", "2026-12-16T10:00:00Z"),
            Event {
                attendees: Some(vec![Attendee {
                    name: None,
                    address: Some("anna@example.org".into()),
                    kind: None,
                    response: None,
                }]),
                ..event("running", "2026-12-17T08:30:00Z", "2026-12-17T09:30:00Z")
            },
            Event {
                is_cancelled: Some(true),
                ..anna("off", "2026-12-18T09:00:00Z", "2026-12-18T10:00:00Z")
            },
            Event {
                response_status: Some("declined".into()),
                ..anna("no", "2026-12-18T09:00:00Z", "2026-12-18T10:00:00Z")
            },
            event("alone", "2026-12-18T09:00:00Z", "2026-12-18T10:00:00Z"),
            anna("later", "2026-12-19T09:00:00Z", "2026-12-19T10:00:00Z"),
        ];
        for e in &events {
            upsert_event(&mut conn, ACCOUNT, e).await.unwrap();
        }
        drop(conn);
        let who = ["anna@example.org".to_owned()];
        let ids = |found: Vec<Event>| found.into_iter().map(|e| e.id).collect::<Vec<_>>();
        let now = "2026-12-17T09:00:00Z";
        let all = person_events(&db, ACCOUNT, &who, now, 5).await.unwrap();
        assert_eq!(ids(all), ["old", "last", "running", "later"]);
        let near = person_events(&db, ACCOUNT, &who, now, 1).await.unwrap();
        assert_eq!(ids(near), ["last", "running"]);
    }

    #[tokio::test]
    async fn reminder_candidates_skip_cancelled_declined_and_notified() {
        let db = setup().await;
        let mut conn = db.acquire().await.unwrap();
        let with_reminder = |id: &str, start: &str| Event {
            is_reminder_on: Some(true),
            reminder_minutes: Some(15),
            ..event(id, start, start)
        };
        let events = [
            with_reminder("due", "2026-12-17T09:00:00Z"),
            Event {
                is_reminder_on: Some(false),
                ..with_reminder("off", "2026-12-17T09:00:00Z")
            },
            Event {
                reminder_minutes: None,
                ..with_reminder("no-minutes", "2026-12-17T09:00:00Z")
            },
            Event {
                is_cancelled: Some(true),
                ..with_reminder("cancelled", "2026-12-17T09:00:00Z")
            },
            Event {
                response_status: Some("declined".into()),
                ..with_reminder("declined", "2026-12-17T09:00:00Z")
            },
            with_reminder("notified", "2026-12-17T09:00:00Z"),
            with_reminder("later", "2026-12-18T09:00:00Z"),
        ];
        for e in &events {
            upsert_event(&mut conn, ACCOUNT, e).await.unwrap();
        }
        drop(conn);
        mark_reminder_notified(&db, ACCOUNT, "notified", "2026-12-17T09:00:00Z")
            .await
            .unwrap();
        // Doppelt merken schadet nicht.
        mark_reminder_notified(&db, ACCOUNT, "notified", "2026-12-17T09:00:00Z")
            .await
            .unwrap();

        let ids = |found: Vec<Event>| found.into_iter().map(|e| e.id).collect::<Vec<_>>();
        let found =
            reminder_candidates(&db, ACCOUNT, "2026-12-17T00:00:00Z", "2026-12-18T00:00:00Z")
                .await
                .unwrap();
        assert_eq!(ids(found), ["due"]);

        // Verschoben: Der neue Beginn meldet sich wieder.
        let mut conn = db.acquire().await.unwrap();
        upsert_event(
            &mut conn,
            ACCOUNT,
            &with_reminder("notified", "2026-12-17T10:00:00Z"),
        )
        .await
        .unwrap();
        drop(conn);
        let found =
            reminder_candidates(&db, ACCOUNT, "2026-12-17T00:00:00Z", "2026-12-18T00:00:00Z")
                .await
                .unwrap();
        assert_eq!(ids(found), ["due", "notified"]);

        // Alte Einträge werden vergessen, neuere bleiben.
        mark_reminder_notified(&db, ACCOUNT, "due", "2026-12-17T09:00:00Z")
            .await
            .unwrap();
        prune_reminder_notified(&db, ACCOUNT, "2026-12-17T09:30:00Z")
            .await
            .unwrap();
        let left: Vec<String> =
            sqlx::query_scalar("SELECT event_id FROM reminder_notified ORDER BY event_id")
                .fetch_all(&db)
                .await
                .unwrap();
        assert!(left.is_empty(), "{left:?}");
    }

    #[tokio::test]
    async fn finds_events_touching_the_range() {
        let db = setup().await;
        let mut conn = db.acquire().await.unwrap();
        for e in [
            event("before", "2026-12-07T08:00:00Z", "2026-12-07T09:00:00Z"),
            event(
                "ends-at-start",
                "2026-12-07T23:00:00Z",
                "2026-12-08T00:00:00Z",
            ),
            event(
                "overlaps-start",
                "2026-12-07T23:00:00Z",
                "2026-12-08T01:00:00Z",
            ),
            event("inside", "2026-12-08T10:00:00Z", "2026-12-08T11:00:00Z"),
            event(
                "zero-length",
                "2026-12-08T12:00:00Z",
                "2026-12-08T12:00:00Z",
            ),
            event(
                "starts-at-end",
                "2026-12-09T00:00:00Z",
                "2026-12-09T01:00:00Z",
            ),
        ] {
            upsert_event(&mut conn, ACCOUNT, &e).await.unwrap();
        }
        drop(conn);

        let found = events_between(&db, ACCOUNT, "2026-12-08T00:00:00Z", "2026-12-09T00:00:00Z")
            .await
            .unwrap();
        let ids: Vec<_> = found.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids, ["overlaps-start", "inside", "zero-length"]);
    }

    #[tokio::test]
    async fn partial_update_keeps_other_fields_and_body() {
        let db = setup().await;
        let mut conn = db.acquire().await.unwrap();
        let mut full = event("e-1", "2026-12-08T10:00:00Z", "2026-12-08T11:00:00Z");
        full.location = Some("Raum 3".into());
        full.body = Some(MessageBody {
            content_type: BodyType::Html,
            content: "<p>Agenda</p>".into(),
        });
        upsert_event(&mut conn, ACCOUNT, &full).await.unwrap();
        let partial = Event {
            id: "e-1".into(),
            calendar_id: "cal-1".into(),
            subject: Some("Neu".into()),
            ..Event::default()
        };
        upsert_event(&mut conn, ACCOUNT, &partial).await.unwrap();
        drop(conn);

        let stored = get_event(&db, ACCOUNT, "e-1").await.unwrap().unwrap();
        assert_eq!(stored.subject.as_deref(), Some("Neu"));
        assert_eq!(stored.location.as_deref(), Some("Raum 3"));
        assert_eq!(stored.body, full.body);
    }

    #[tokio::test]
    async fn deleting_a_calendar_removes_its_events_and_sync_states() {
        let db = setup().await;
        let mut conn = db.acquire().await.unwrap();
        for id in ["cal-1", "cal-10"] {
            let calendar = Calendar {
                id: id.into(),
                ..Calendar::default()
            };
            upsert_calendar(&mut conn, ACCOUNT, &calendar, 0)
                .await
                .unwrap();
            set_delta_link(&mut conn, ACCOUNT, &events_resource(id, "2026-09"), "link")
                .await
                .unwrap();
        }
        upsert_event(
            &mut conn,
            ACCOUNT,
            &event("e-1", "2026-12-08T10:00:00Z", "2026-12-08T11:00:00Z"),
        )
        .await
        .unwrap();
        delete_calendar(&mut conn, ACCOUNT, "cal-1").await.unwrap();
        drop(conn);

        assert!(get_event(&db, ACCOUNT, "e-1").await.unwrap().is_none());
        assert!(
            delta_link(&db, ACCOUNT, &events_resource("cal-1", "2026-09"))
                .await
                .unwrap()
                .is_none()
        );
        // Ein Kalender, dessen ID mit der des gelöschten beginnt, bleibt unberührt.
        assert!(
            delta_link(&db, ACCOUNT, &events_resource("cal-10", "2026-09"))
                .await
                .unwrap()
                .is_some()
        );
        let ids: Vec<_> = list_calendars(&db, ACCOUNT)
            .await
            .unwrap()
            .into_iter()
            .map(|c| c.id)
            .collect();
        assert_eq!(ids, ["cal-10"]);
    }

    #[tokio::test]
    async fn clears_sync_states_of_other_windows() {
        let db = setup().await;
        let mut conn = db.acquire().await.unwrap();
        for key in ["2026-08", "2026-09"] {
            set_delta_link(&mut conn, ACCOUNT, &events_resource("cal-1", key), key)
                .await
                .unwrap();
        }
        drop(conn);
        let keep = events_resource("cal-1", "2026-09");
        clear_event_sync_states_except(&db, ACCOUNT, "cal-1", &keep)
            .await
            .unwrap();
        assert!(
            delta_link(&db, ACCOUNT, &events_resource("cal-1", "2026-08"))
                .await
                .unwrap()
                .is_none()
        );
        assert_eq!(
            delta_link(&db, ACCOUNT, &keep).await.unwrap().as_deref(),
            Some("2026-09")
        );
    }
}
