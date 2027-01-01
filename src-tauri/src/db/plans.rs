//! Eingeplante Mails (`mail_plan`): welche Mail wann im Tag liegt.

use std::collections::HashSet;

use sqlx::{Row, SqliteConnection};

use super::Db;
use crate::provider::ProviderKind;

/// Eine eingeplante Mail mit dem, was die Zeitspur von ihr zeigt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailPlan {
    pub message_id: String,
    pub folder_id: String,
    pub conversation_id: Option<String>,
    pub subject: Option<String>,
    pub from_name: Option<String>,
    pub from_address: Option<String>,
    /// UTC, `YYYY-MM-DDTHH:MM:SSZ`.
    pub start_at: String,
}

/// Eingeplante Mails im Posteingang, früheste zuerst, auch vergangene. Kam in
/// der Konversation danach etwas Neues an, fehlt sie hier: Sie steht dann
/// wieder unter „Angekommen“.
pub async fn mail_plans(db: &Db, account_id: &str) -> sqlx::Result<Vec<MailPlan>> {
    let rows = sqlx::query(
        "SELECT m.id, m.folder_id, m.conversation_id, m.subject, m.from_name, m.from_address,
                p.start_at
         FROM mail_plan p
         JOIN message m ON m.account_id = p.account_id AND m.id = p.message_id
         JOIN mail_folder f ON f.account_id = m.account_id AND f.id = m.folder_id
         WHERE p.account_id = ? AND f.well_known_name = 'inbox'
           AND NOT EXISTS (SELECT 1 FROM message n
                           WHERE n.account_id = m.account_id AND n.folder_id = m.folder_id
                             AND n.conversation_id = m.conversation_id
                             AND (n.received_at, n.id) > (m.received_at, m.id))
         ORDER BY p.start_at, m.id",
    )
    .bind(account_id)
    .fetch_all(db)
    .await?;
    rows.iter()
        .map(|r| {
            Ok(MailPlan {
                message_id: r.try_get("id")?,
                folder_id: r.try_get("folder_id")?,
                conversation_id: r.try_get("conversation_id")?,
                subject: r.try_get("subject")?,
                from_name: r.try_get("from_name")?,
                from_address: r.try_get("from_address")?,
                start_at: r.try_get("start_at")?,
            })
        })
        .collect()
}

/// Gibt einer Mail ihren Platz oder verlegt ihn. `flagged`: Das Einplanen hat
/// sie gekennzeichnet; das bleibt beim Verlegen vermerkt.
pub async fn set_mail_plan(
    conn: &mut SqliteConnection,
    account_id: &str,
    message_id: &str,
    start_at: &str,
    flagged: bool,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO mail_plan (account_id, message_id, start_at, flagged) VALUES (?, ?, ?, ?)
         ON CONFLICT (account_id, message_id) DO UPDATE SET
             start_at = excluded.start_at,
             flagged  = MAX(mail_plan.flagged, excluded.flagged)",
    )
    .bind(account_id)
    .bind(message_id)
    .bind(start_at)
    .bind(flagged)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Nimmt einer Mail ihren Platz. `Some(true)`, wenn die Kennzeichnung mit dem
/// Einplanen kam und nun wegfallen soll; `None` ohne Platz.
pub async fn take_mail_plan(
    conn: &mut SqliteConnection,
    account_id: &str,
    message_id: &str,
) -> sqlx::Result<Option<bool>> {
    sqlx::query_scalar(
        "DELETE FROM mail_plan WHERE account_id = ? AND message_id = ? RETURNING flagged",
    )
    .bind(account_id)
    .bind(message_id)
    .fetch_optional(&mut *conn)
    .await
}

/// Alle Mails mit einem Platz.
pub async fn planned_messages(
    db: impl sqlx::SqliteExecutor<'_>,
    account_id: &str,
) -> sqlx::Result<HashSet<String>> {
    let ids: Vec<String> =
        sqlx::query_scalar("SELECT message_id FROM mail_plan WHERE account_id = ?")
            .bind(account_id)
            .fetch_all(db)
            .await?;
    Ok(ids.into_iter().collect())
}

/// Eingeplante Mails, die schon dort liegen, wohin „Archivieren“ sie legt: im Archiv, bei Gmail
/// auch in „Gesendet“.
pub async fn archived_plans(db: &Db, account_id: &str) -> sqlx::Result<HashSet<String>> {
    let ids: Vec<String> = sqlx::query_scalar(
        "SELECT p.message_id FROM mail_plan p
         JOIN account a ON a.id = p.account_id
         JOIN message m ON m.account_id = p.account_id AND m.id = p.message_id
         JOIN mail_folder f ON f.account_id = m.account_id AND f.id = m.folder_id
         WHERE p.account_id = ?
           AND (f.well_known_name = 'archive'
                OR (a.provider = ? AND f.well_known_name = 'sentitems'))",
    )
    .bind(account_id)
    .bind(ProviderKind::Google.name())
    .fetch_all(db)
    .await?;
    Ok(ids.into_iter().collect())
}
