//! Outbox: ausgehende Mails, bis der Anbieter sie angenommen hat.

use sqlx::Row;

use super::{Db, from_json, to_json};
use crate::model::{ComposeKind, DraftContent, Recipient};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutboxStatus {
    /// Wartet auf den nächsten Versuch.
    Queued,
    /// Der Anbieter hat die Mail abgelehnt; erst ein erneuter Versuch von Hand schickt sie wieder.
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutboxEntry {
    pub id: String,
    pub kind: ComposeKind,
    pub source_message_id: Option<String>,
    /// Eigener Inhalt; `body_html` ohne Zitat.
    pub content: DraftContent,
    pub quoted_html: Option<String>,
    pub remote_draft_id: Option<String>,
    pub send_attempted: bool,
    pub status: OutboxStatus,
    pub attempts: i64,
    pub last_error: Option<String>,
    pub created_at: String,
    pub next_attempt_at: String,
}

macro_rules! outbox_columns {
    () => {
        "id, kind, source_message_id, subject, to_recipients, cc_recipients, bcc_recipients, \
         body_html, quoted_html, remote_draft_id, send_attempted, status, attempts, last_error, \
         created_at, next_attempt_at"
    };
}

pub async fn insert_outbox(
    db: &Db,
    account_id: &str,
    id: &str,
    kind: ComposeKind,
    source_message_id: Option<&str>,
    content: &DraftContent,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO outbox (account_id, id, kind, source_message_id, subject,
             to_recipients, cc_recipients, bcc_recipients, body_html)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(account_id)
    .bind(id)
    .bind(kind.as_str())
    .bind(source_message_id)
    .bind(&content.subject)
    .bind(to_json(&Some(&content.to)))
    .bind(to_json(&Some(&content.cc)))
    .bind(to_json(&Some(&content.bcc)))
    .bind(&content.body_html)
    .execute(db)
    .await?;
    Ok(())
}

/// Alle ausgehenden Mails, älteste zuerst.
pub async fn list_outbox(db: &Db, account_id: &str) -> sqlx::Result<Vec<OutboxEntry>> {
    let rows = sqlx::query(concat!(
        "SELECT ",
        outbox_columns!(),
        " FROM outbox WHERE account_id = ? ORDER BY created_at, id"
    ))
    .bind(account_id)
    .fetch_all(db)
    .await?;
    rows.iter().map(entry_from_row).collect()
}

/// Wartende Mails, deren nächster Versuch fällig ist, älteste zuerst.
pub async fn due_outbox(db: &Db, account_id: &str) -> sqlx::Result<Vec<OutboxEntry>> {
    let rows = sqlx::query(concat!(
        "SELECT ",
        outbox_columns!(),
        " FROM outbox
         WHERE account_id = ? AND status = 'queued'
           AND next_attempt_at <= strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
         ORDER BY created_at, id"
    ))
    .bind(account_id)
    .fetch_all(db)
    .await?;
    rows.iter().map(entry_from_row).collect()
}

pub async fn get_outbox(db: &Db, account_id: &str, id: &str) -> sqlx::Result<Option<OutboxEntry>> {
    let row = sqlx::query(concat!(
        "SELECT ",
        outbox_columns!(),
        " FROM outbox WHERE account_id = ? AND id = ?"
    ))
    .bind(account_id)
    .bind(id)
    .fetch_optional(db)
    .await?;
    row.as_ref().map(entry_from_row).transpose()
}

/// Merkt sich den Entwurf beim Anbieter. Ohne Entwurf gilt auch das Zitat
/// nicht mehr, und es wurde nichts gesendet.
pub async fn set_outbox_draft(
    db: &Db,
    account_id: &str,
    id: &str,
    remote_draft_id: Option<&str>,
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE outbox SET remote_draft_id = ?3,
             quoted_html    = CASE WHEN ?3 IS NULL THEN NULL ELSE quoted_html END,
             send_attempted = CASE WHEN ?3 IS NULL THEN 0 ELSE send_attempted END
         WHERE account_id = ?1 AND id = ?2",
    )
    .bind(account_id)
    .bind(id)
    .bind(remote_draft_id)
    .execute(db)
    .await?;
    Ok(())
}

pub async fn set_outbox_quoted(
    db: &Db,
    account_id: &str,
    id: &str,
    quoted_html: &str,
) -> sqlx::Result<()> {
    sqlx::query("UPDATE outbox SET quoted_html = ? WHERE account_id = ? AND id = ?")
        .bind(quoted_html)
        .bind(account_id)
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn set_outbox_send_attempted(
    db: &Db,
    account_id: &str,
    id: &str,
    attempted: bool,
) -> sqlx::Result<()> {
    sqlx::query("UPDATE outbox SET send_attempted = ? WHERE account_id = ? AND id = ?")
        .bind(attempted)
        .bind(account_id)
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

/// Plant den nächsten Versuch in `delay_secs` Sekunden.
pub async fn retry_outbox_later(
    db: &Db,
    account_id: &str,
    id: &str,
    delay_secs: u64,
    error: &str,
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE outbox SET attempts = attempts + 1, last_error = ?,
             next_attempt_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now', ?)
         WHERE account_id = ? AND id = ?",
    )
    .bind(error)
    .bind(format!("+{delay_secs} seconds"))
    .bind(account_id)
    .bind(id)
    .execute(db)
    .await?;
    Ok(())
}

/// Hält die Mail an, bis jemand sie erneut versucht oder verwirft.
pub async fn fail_outbox(db: &Db, account_id: &str, id: &str, error: &str) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE outbox SET status = 'failed', attempts = attempts + 1, last_error = ?
         WHERE account_id = ? AND id = ?",
    )
    .bind(error)
    .bind(account_id)
    .bind(id)
    .execute(db)
    .await?;
    Ok(())
}

/// Macht eine Mail sofort wieder fällig. Gibt `false` zurück, wenn es sie nicht gibt.
pub async fn requeue_outbox(db: &Db, account_id: &str, id: &str) -> sqlx::Result<bool> {
    let result = sqlx::query(
        "UPDATE outbox SET status = 'queued',
             next_attempt_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
         WHERE account_id = ? AND id = ?",
    )
    .bind(account_id)
    .bind(id)
    .execute(db)
    .await?;
    Ok(result.rows_affected() > 0)
}

pub async fn delete_outbox(db: &Db, account_id: &str, id: &str) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM outbox WHERE account_id = ? AND id = ?")
        .bind(account_id)
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

fn entry_from_row(r: &sqlx::sqlite::SqliteRow) -> sqlx::Result<OutboxEntry> {
    let kind: String = r.try_get("kind")?;
    let status: String = r.try_get("status")?;
    let recipients = |column: &str| -> sqlx::Result<Vec<Recipient>> {
        Ok(from_json(r.try_get(column)?)?.unwrap_or_default())
    };
    Ok(OutboxEntry {
        id: r.try_get("id")?,
        kind: ComposeKind::parse(&kind).ok_or_else(|| {
            sqlx::Error::Decode(format!("Unbekannte Art in der Outbox: {kind}").into())
        })?,
        source_message_id: r.try_get("source_message_id")?,
        content: DraftContent {
            subject: r.try_get("subject")?,
            to: recipients("to_recipients")?,
            cc: recipients("cc_recipients")?,
            bcc: recipients("bcc_recipients")?,
            body_html: r.try_get("body_html")?,
        },
        quoted_html: r.try_get("quoted_html")?,
        remote_draft_id: r.try_get("remote_draft_id")?,
        send_attempted: r.try_get("send_attempted")?,
        status: if status == "failed" {
            OutboxStatus::Failed
        } else {
            OutboxStatus::Queued
        },
        attempts: r.try_get("attempts")?,
        last_error: r.try_get("last_error")?,
        created_at: r.try_get("created_at")?,
        next_attempt_at: r.try_get("next_attempt_at")?,
    })
}
