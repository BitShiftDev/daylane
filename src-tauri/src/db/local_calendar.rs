//! Termine des lokalen Kalenders eines IMAP-Kontos, siehe `crate::local_calendar`.

use std::collections::BTreeMap;

use serde::Serialize;
use serde::de::DeserializeOwned;
use sqlx::{Row, SqliteConnection};

use super::Db;
use crate::model::{EventFields, Recurrence};

/// Ein Termin oder die Vorlage einer Serie, wie er gespeichert ist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalEvent {
    pub id: String,
    pub fields: EventFields,
    /// Nur bei einer Serie.
    pub recurrence: Option<Recurrence>,
    /// Abweichende Vorkommen nach ihrem Tag `YYYY-MM-DD`: die geänderten Felder,
    /// `None`, wenn es gelöscht ist.
    pub exceptions: BTreeMap<String, Option<EventFields>>,
}

fn json<T: Serialize>(value: &T) -> sqlx::Result<String> {
    serde_json::to_string(value).map_err(|e| sqlx::Error::Encode(e.into()))
}

fn parsed<T: DeserializeOwned>(value: &str) -> sqlx::Result<T> {
    serde_json::from_str(value).map_err(|e| sqlx::Error::Decode(e.into()))
}

/// Schaltet den lokalen Kalender ein oder aus; die Termine bleiben.
pub async fn set_local_calendar(
    conn: &mut SqliteConnection,
    account_id: &str,
    on: bool,
) -> sqlx::Result<()> {
    sqlx::query("UPDATE imap_account SET local_calendar = ? WHERE account_id = ?")
        .bind(on)
        .bind(account_id)
        .execute(conn)
        .await?;
    Ok(())
}

pub async fn has_local_events(db: &Db, account_id: &str) -> sqlx::Result<bool> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM local_event WHERE account_id = ?)")
        .bind(account_id)
        .fetch_one(db)
        .await
}

/// Alle Termine des Kontos; mit `id` nur dieser.
pub async fn local_events(
    conn: &mut SqliteConnection,
    account_id: &str,
    id: Option<&str>,
) -> sqlx::Result<Vec<LocalEvent>> {
    let rows = sqlx::query(
        "SELECT id, fields, recurrence FROM local_event
         WHERE account_id = ?1 AND (?2 IS NULL OR id = ?2)",
    )
    .bind(account_id)
    .bind(id)
    .fetch_all(&mut *conn)
    .await?;
    let exceptions = sqlx::query(
        "SELECT event_id, day, fields FROM local_event_exception
         WHERE account_id = ?1 AND (?2 IS NULL OR event_id = ?2)",
    )
    .bind(account_id)
    .bind(id)
    .fetch_all(&mut *conn)
    .await?;
    let mut by_event: BTreeMap<String, BTreeMap<String, Option<EventFields>>> = BTreeMap::new();
    for r in &exceptions {
        let fields: Option<String> = r.try_get("fields")?;
        by_event.entry(r.try_get("event_id")?).or_default().insert(
            r.try_get("day")?,
            fields.as_deref().map(parsed).transpose()?,
        );
    }
    rows.iter()
        .map(|r| {
            let id: String = r.try_get("id")?;
            let recurrence: Option<String> = r.try_get("recurrence")?;
            Ok(LocalEvent {
                fields: parsed(r.try_get("fields")?)?,
                recurrence: recurrence.as_deref().map(parsed).transpose()?,
                exceptions: by_event.remove(&id).unwrap_or_default(),
                id,
            })
        })
        .collect()
}

/// Speichert einen Termin samt seinen abweichenden Vorkommen.
pub async fn save_local_event(
    conn: &mut SqliteConnection,
    account_id: &str,
    event: &LocalEvent,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO local_event (account_id, id, fields, recurrence) VALUES (?, ?, ?, ?)
         ON CONFLICT (account_id, id) DO UPDATE SET
             fields = excluded.fields, recurrence = excluded.recurrence",
    )
    .bind(account_id)
    .bind(&event.id)
    .bind(json(&event.fields)?)
    .bind(event.recurrence.as_ref().map(json).transpose()?)
    .execute(&mut *conn)
    .await?;
    for (day, fields) in &event.exceptions {
        sqlx::query(
            "INSERT INTO local_event_exception (account_id, event_id, day, fields)
             VALUES (?, ?, ?, ?)
             ON CONFLICT (account_id, event_id, day) DO UPDATE SET fields = excluded.fields",
        )
        .bind(account_id)
        .bind(&event.id)
        .bind(day)
        .bind(fields.as_ref().map(json).transpose()?)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

pub async fn delete_local_event(
    conn: &mut SqliteConnection,
    account_id: &str,
    id: &str,
) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM local_event WHERE account_id = ? AND id = ?")
        .bind(account_id)
        .bind(id)
        .execute(conn)
        .await?;
    Ok(())
}
