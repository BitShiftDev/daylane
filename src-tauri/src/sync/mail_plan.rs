//! Mails einplanen. Der Platz im Tag bleibt lokal (`mail_plan`), beim Anbieter
//! kommt nur die Kennzeichnung an, über dieselbe Outbox wie von Hand gesetzt.
//!
//! - In einem geteilten Postfach bleibt auch die Kennzeichnung weg: Alle sähen
//!   sie, der Platz im Tag gehört aber nur einem.
//! - War die Mail schon gekennzeichnet, bleibt sie es auch ohne Platz.
//! - Wird sie archiviert, gelöscht oder verschoben, verliert sie Platz und
//!   Kennzeichnung, auch wenn sie schon am Ziel liegt (`mail_ops::queue_action`
//!   ruft dafür `clear` auf).

use sqlx::SqliteConnection;

use super::mail_ops::{ActionError, queue_one};
use crate::db::{self, Db};
use crate::model::{MailOp, Message};
use crate::texts;

/// Legt eine Mail des Posteingangs auf `start_at` (UTC) und kennzeichnet sie
/// mit `flag`; `op_id` wird die ID der Änderung. `true`, wenn etwas zum Anbieter muss.
pub async fn plan(
    db: &Db,
    account_id: &str,
    message_id: &str,
    start_at: &str,
    flag: bool,
    op_id: &str,
) -> Result<bool, ActionError> {
    let inbox = db::well_known_folder(db, account_id, "inbox").await?;
    let message = db::get_message(db, account_id, message_id)
        .await?
        .filter(|m| Some(&m.folder_id) == inbox.as_ref())
        .ok_or_else(|| ActionError::Invalid(texts::mail::only_inbox_planned().into()))?;
    let mut tx = db::begin_write(db).await?;
    let set_flag = MailOp::SetFlag { flagged: true };
    let changed = flag && queue_one(&mut tx, account_id, op_id, &message, set_flag).await?;
    db::set_mail_plan(&mut tx, account_id, message_id, start_at, changed).await?;
    tx.commit().await?;
    Ok(changed)
}

/// Nimmt einer Mail ihren Platz und die Kennzeichnung, die sie dafür bekam.
/// `true`, wenn etwas zum Anbieter muss.
pub async fn unplan(
    db: &Db,
    account_id: &str,
    message_id: &str,
    op_id: &str,
) -> Result<bool, ActionError> {
    let Some(message) = db::get_message(db, account_id, message_id).await? else {
        return Ok(false);
    };
    let mut tx = db::begin_write(db).await?;
    let changed = clear(&mut tx, account_id, &message, || op_id.to_owned()).await?;
    tx.commit().await?;
    Ok(changed)
}

/// Wie `unplan`, innerhalb einer laufenden Transaktion.
pub(super) async fn clear(
    conn: &mut SqliteConnection,
    account_id: &str,
    message: &Message,
    next_id: impl FnOnce() -> String,
) -> sqlx::Result<bool> {
    if db::take_mail_plan(conn, account_id, &message.id).await? != Some(true) {
        return Ok(false);
    }
    let unflag = MailOp::SetFlag { flagged: false };
    queue_one(conn, account_id, &next_id(), message, unflag).await
}
