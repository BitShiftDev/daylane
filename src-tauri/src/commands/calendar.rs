//! Kalender: Abgleich, Kalenderliste, Termine eines Zeitraums und Details.

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tauri::State;

use super::{AppState, CommandError, CommandResult, ErrorKind};
use crate::db;
use crate::graph::ProviderError;
use crate::model::{Attendee, Calendar, Event, MessageBody, Recipient};
use crate::sync::{self, SyncError};

/// Weitere Kalender (ohne Delta) und die Kalenderliste werden im Hintergrund
/// höchstens so oft abgefragt; der Standardkalender bei jedem Abruf.
pub const OTHER_CALENDARS_INTERVAL: Duration = Duration::from_secs(15 * 60);

/// Ereignis nach jedem Kalenderabgleich im Hintergrund, mit `CalendarSyncSummary`.
pub const CALENDAR_SYNCED_EVENT: &str = "calendar-synced";
/// Ereignis nach einem fehlgeschlagenen Kalenderabgleich im Hintergrund, mit `CommandError`.
pub const CALENDAR_SYNC_FAILED_EVENT: &str = "calendar-sync-failed";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarSyncSummary {
    calendars_changed: usize,
    events_changed: usize,
}

impl AppState {
    /// Gleicht den Standardkalender ab; mit `everything` oder wenn es fällig
    /// ist auch die Kalenderliste und die weiteren Kalender.
    pub(super) async fn sync_calendar_now(
        &self,
        everything: bool,
    ) -> CommandResult<CalendarSyncSummary> {
        let _sync = self.calendar_lock.lock().await;
        let session = self.session().await?;
        let account_id = session.account_id().to_owned();
        let graph = self.graph(&session);

        let due = everything
            || self
                .other_calendars_synced
                .lock()
                .expect("Sperre nicht vergiftet")
                .is_none_or(|at| at.elapsed() >= OTHER_CALENDARS_INTERVAL);
        let mut calendars = db::list_calendars(&self.db, &account_id).await?;
        let mut calendars_changed = 0;
        if due || calendars.is_empty() {
            let report = sync::sync_calendar_list(&self.db, &graph, &account_id).await?;
            calendars_changed = report.upserted + report.removed;
            calendars = db::list_calendars(&self.db, &account_id).await?;
        }

        let window = sync::window_around(unix_now());
        let mut events_changed = 0;
        for calendar in calendars.iter().filter(|c| c.is_default || due) {
            match sync::sync_events(&self.db, &graph, &account_id, calendar, &window).await {
                Ok(report) => events_changed += report.upserted + report.removed,
                // Ein freigegebener Kalender, auf den der Zugriff fehlt, soll
                // die übrigen nicht aufhalten.
                Err(SyncError::Provider(ProviderError::Http {
                    status: 403 | 404, ..
                })) if !calendar.is_default => {}
                Err(e) => return Err(e.into()),
            }
        }
        if due {
            *self
                .other_calendars_synced
                .lock()
                .expect("Sperre nicht vergiftet") = Some(Instant::now());
        }
        Ok(CalendarSyncSummary {
            calendars_changed,
            events_changed,
        })
    }
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or_default()
}

/// Gleicht alle Kalender und ihre Termine ab.
#[tauri::command]
pub async fn sync_calendar(state: State<'_, AppState>) -> CommandResult<CalendarSyncSummary> {
    state.sync_calendar_now(true).await
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarSummary {
    id: String,
    name: String,
    /// Farbname des Anbieters wie `lightBlue` oder `auto`.
    color: Option<String>,
    /// Vom Benutzer gewählte Farbe `#rrggbb`; `None`, wenn keine gewählt ist.
    hex_color: Option<String>,
    is_default: bool,
    can_edit: bool,
}

impl From<Calendar> for CalendarSummary {
    fn from(c: Calendar) -> Self {
        Self {
            name: c.name.unwrap_or_default(),
            hex_color: c.hex_color.filter(|h| is_hex_color(h)),
            id: c.id,
            color: c.color,
            is_default: c.is_default,
            can_edit: c.can_edit.unwrap_or(false),
        }
    }
}

fn is_hex_color(value: &str) -> bool {
    value.len() == 7 && value.starts_with('#') && value[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

/// Kalender aus der lokalen Datenbank, der Standardkalender zuerst.
#[tauri::command]
pub async fn calendars(state: State<'_, AppState>) -> CommandResult<Vec<CalendarSummary>> {
    let session = state.session().await?;
    let calendars = db::list_calendars(&state.db, session.account_id()).await?;
    Ok(calendars.into_iter().map(CalendarSummary::from).collect())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EventSummary {
    id: String,
    calendar_id: String,
    subject: Option<String>,
    /// UTC, `YYYY-MM-DDTHH:MM:SSZ`; bei ganztägigen Terminen Mitternacht.
    start: String,
    /// Ende, ausschließlich; bei ganztägigen Terminen Mitternacht danach.
    end: String,
    is_all_day: bool,
    location: Option<String>,
    show_as: Option<String>,
    response_status: Option<String>,
    is_cancelled: bool,
    /// Vorkommen oder Ausnahme einer Serie.
    is_recurring: bool,
    is_online_meeting: bool,
    is_organizer: bool,
    is_private: bool,
}

impl EventSummary {
    fn from_event(e: Event) -> Option<Self> {
        let start = e.start?;
        let end = e.end.unwrap_or_else(|| start.clone());
        Some(Self {
            id: e.id,
            calendar_id: e.calendar_id,
            subject: e.subject,
            start,
            end,
            is_all_day: e.is_all_day.unwrap_or(false),
            location: e.location,
            show_as: e.show_as,
            response_status: e.response_status,
            is_cancelled: e.is_cancelled.unwrap_or(false),
            is_recurring: matches!(e.event_type.as_deref(), Some("occurrence" | "exception")),
            is_online_meeting: e.is_online_meeting.unwrap_or(false) || e.join_url.is_some(),
            is_organizer: e.is_organizer.unwrap_or(false),
            is_private: matches!(e.sensitivity.as_deref(), Some("private" | "confidential")),
        })
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarEvents {
    events: Vec<EventSummary>,
    /// Zeitraum, für den Termine abgeglichen werden; außerhalb gibt es keine.
    synced_from: String,
    synced_until: String,
}

/// Termine aller Kalender, die `[start, end)` berühren. `start` und `end` sind
/// UTC-Zeiten nach ISO 8601, etwa aus `Date.toISOString()`.
#[tauri::command]
pub async fn calendar_events(
    state: State<'_, AppState>,
    start: String,
    end: String,
) -> CommandResult<CalendarEvents> {
    let session = state.session().await?;
    let (Some(start), Some(end)) = (utc_seconds(&start), utc_seconds(&end)) else {
        return Err(CommandError::new(
            ErrorKind::Invalid,
            "Zeitraum muss in UTC angegeben sein",
        ));
    };
    let events = db::events_between(&state.db, session.account_id(), &start, &end).await?;
    let window = sync::window_around(unix_now());
    Ok(CalendarEvents {
        events: events
            .into_iter()
            .filter_map(EventSummary::from_event)
            .collect(),
        synced_from: window.start,
        synced_until: window.end,
    })
}

/// `2026-12-07T00:00:00.000Z` → `2026-12-07T00:00:00Z`; `None` für alles,
/// was keine UTC-Zeit in diesem Format ist.
fn utc_seconds(value: &str) -> Option<String> {
    let raw = value.strip_suffix('Z')?;
    let seconds = raw.get(..19)?;
    let fraction = &raw[19..];
    let digits_ok = seconds.bytes().enumerate().all(|(i, c)| match i {
        4 | 7 => c == b'-',
        10 => c == b'T',
        13 | 16 => c == b':',
        _ => c.is_ascii_digit(),
    });
    let fraction_ok = fraction.is_empty()
        || (fraction.len() > 1
            && fraction.starts_with('.')
            && fraction[1..].bytes().all(|c| c.is_ascii_digit()));
    (digits_ok && fraction_ok).then(|| format!("{seconds}Z"))
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EventDetail {
    organizer: Option<Recipient>,
    attendees: Vec<Attendee>,
    /// Text unverändert vom Anbieter; HTML ist nicht bereinigt.
    body: Option<MessageBody>,
    join_url: Option<String>,
    categories: Vec<String>,
    response_requested: bool,
    /// Minuten vor Beginn; `None`, wenn keine Erinnerung eingestellt ist.
    reminder_minutes: Option<i64>,
}

/// Teilnehmende, Text und Besprechungslink eines Termins, aus der Datenbank.
#[tauri::command]
pub async fn event_detail(
    state: State<'_, AppState>,
    event_id: String,
) -> CommandResult<EventDetail> {
    let session = state.session().await?;
    let event = db::get_event(&state.db, session.account_id(), &event_id)
        .await?
        .ok_or_else(|| CommandError::new(ErrorKind::NotFound, "Termin nicht gefunden"))?;
    Ok(EventDetail {
        organizer: event.organizer,
        attendees: event.attendees.unwrap_or_default(),
        body: event.body.filter(|b| !b.content.trim().is_empty()),
        join_url: event.join_url,
        categories: event.categories.unwrap_or_default(),
        response_requested: event.response_requested.unwrap_or(true),
        reminder_minutes: event
            .reminder_minutes
            .filter(|_| event.is_reminder_on == Some(true)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_utc_times() {
        assert_eq!(
            utc_seconds("2026-12-07T00:00:00.000Z").as_deref(),
            Some("2026-12-07T00:00:00Z")
        );
        assert_eq!(
            utc_seconds("2026-12-07T23:59:59Z").as_deref(),
            Some("2026-12-07T23:59:59Z")
        );
        for bad in [
            "2026-12-07T00:00:00",
            "2026-12-07T00:00:00+01:00",
            "2026-12-07",
            "2026-12-07T00:00:00.Z",
            "x026-12-07T00:00:00Z",
            "2026-12-07 00:00:00Z",
        ] {
            assert_eq!(utc_seconds(bad), None, "{bad}");
        }
    }

    #[test]
    fn keeps_only_valid_hex_colors() {
        let summary = |hex: &str| {
            CalendarSummary::from(Calendar {
                id: "c".into(),
                hex_color: Some(hex.into()),
                ..Calendar::default()
            })
            .hex_color
        };
        assert_eq!(summary("#e07a1f").as_deref(), Some("#e07a1f"));
        assert_eq!(summary(""), None);
        assert_eq!(summary("red"), None);
        assert_eq!(summary("#e07a1f;background:url(x)"), None);
    }

    #[test]
    fn event_without_start_is_skipped_and_series_are_marked() {
        assert!(EventSummary::from_event(Event::default()).is_none());
        let occurrence = EventSummary::from_event(Event {
            id: "e".into(),
            start: Some("2026-12-07T08:00:00Z".into()),
            event_type: Some("occurrence".into()),
            sensitivity: Some("private".into()),
            ..Event::default()
        })
        .unwrap();
        assert!(occurrence.is_recurring);
        assert!(occurrence.is_private);
        assert_eq!(occurrence.end, "2026-12-07T08:00:00Z");
    }
}
