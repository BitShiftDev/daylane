//! Mail-Aktionen: Gelesen und Ungelesen, Kennzeichnen, Verschieben,
//! Archivieren und Löschen. Sie wirken sofort lokal und warten in der
//! allgemeinen Outbox (`pending_op`), bis der Anbieter sie angenommen hat.

use serde::Serialize;
use tauri::{AppHandle, State};

use super::accounts::AccountState;
use super::calendar::spawn_pending_changes;
use super::{AppState, CommandError, CommandResult, ErrorKind};
use crate::auth;
use crate::db;
use crate::model::{MailAction, MailOp, Message, PendingChange};
use crate::sync::SyncError;
use crate::sync::mail_ops::{self, ActionError};
use crate::sync::rule_habits;

/// Ereignis, wenn sich eigene Änderungen an Mails verändert haben
/// (angenommen, verschoben, abgelehnt).
pub const MAIL_CHANGES_EVENT: &str = "mail-changes";

impl From<ActionError> for CommandError {
    fn from(e: ActionError) -> Self {
        match e {
            ActionError::Invalid(message) => CommandError::new(ErrorKind::Invalid, message),
            ActionError::Db(e) => e.into(),
        }
    }
}

/// Wendet eine Aktion auf Mails an. Mit `whole_conversations` steht jede ID
/// für ihre Konversation, gesehen aus dem Ordner `folder_id` (siehe
/// `mail_ops::affected_messages`). Gibt die Zahl der geänderten Mails zurück.
#[tauri::command]
pub async fn apply_mail_action(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
    folder_id: String,
    message_ids: Vec<String>,
    whole_conversations: bool,
    action: MailAction,
) -> CommandResult<usize> {
    let account = state.account(&account_id)?;
    let account_id = account.id();
    let messages = mail_ops::affected_messages(
        &state.db,
        account_id,
        &folder_id,
        &message_ids,
        whole_conversations,
        &action,
    )
    .await?;
    if messages.is_empty() && !message_ids.is_empty() {
        return Err(CommandError::new(
            ErrorKind::NotFound,
            "Die Mail gibt es nicht mehr.",
        ));
    }
    let changed = mail_ops::queue_action(
        &state.db,
        account_id,
        &messages,
        &action,
        auth::pkce::random_token,
    )
    .await?;
    if changed > 0 {
        spawn_pending_changes(app, account.clone());
        if state.suggests_rules()
            && account.applies_rules()
            && let Err(e) = remember_filing(&account, &messages, &action).await
        {
            // Die Aktion selbst ist ausgeführt; nur der Vorschlag fehlt dann.
            eprintln!("Daylane: Weggeräumte Mail nicht gemerkt: {e}");
        }
    }
    Ok(changed)
}

async fn remember_filing(
    account: &AccountState,
    messages: &[Message],
    action: &MailAction,
) -> sqlx::Result<()> {
    let (db, account_id) = (&account.db, account.id());
    let own_address = db::own_address(db, account_id).await?;
    rule_habits::remember(db, account_id, &own_address, messages, action).await
}

/// Ohne Verbindung lässt sich eine Änderung nicht verwerfen; sagt, dass sie noch wartet.
pub(super) fn not_discarded(e: SyncError) -> CommandError {
    let mut error = CommandError::from(e);
    if error.kind == ErrorKind::Network {
        error.message = "Die Änderung ist noch nicht verworfen. Versuch es erneut, sobald die \
             Verbindung wieder steht."
            .into();
    }
    error
}

#[derive(Debug, Serialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum MailChangeStatus {
    /// Wartet auf den nächsten Versuch.
    Queued,
    /// Vom Anbieter abgelehnt; wartet auf „Erneut versuchen“ oder „Verwerfen“.
    Failed,
}

/// Eine eigene Änderung an einer Mail, die noch nicht beim Anbieter ist.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MailChange {
    id: String,
    /// `markRead`, `markUnread`, `flag`, `unflag`, `categorize`, `move` oder `delete`
    /// (endgültig).
    action: &'static str,
    /// Zielordner beim Verschieben.
    folder_name: Option<String>,
    /// Rolle des Zielordners, etwa `deleteditems` oder `archive`.
    folder_role: Option<String>,
    subject: String,
    status: MailChangeStatus,
    attempts: i64,
    last_error: Option<String>,
    created_at: String,
    next_attempt_at: String,
}

/// Eigene Änderungen an Mails, die noch nicht beim Anbieter angekommen
/// sind, älteste zuerst.
#[tauri::command]
pub async fn mail_changes(
    state: State<'_, AppState>,
    account_id: String,
) -> CommandResult<Vec<MailChange>> {
    let account = state.account(&account_id)?;
    let account_id = account.id();
    let folders = db::list_folder_entries(&state.db, account_id).await?;
    let ops = db::list_pending_ops(&state.db, account_id).await?;
    Ok(ops
        .into_iter()
        .filter_map(|op| {
            let PendingChange::Mail(mail_op) = op.op else {
                return None;
            };
            let (action, folder) = match &mail_op {
                MailOp::SetRead { is_read: true } => ("markRead", None),
                MailOp::SetRead { is_read: false } => ("markUnread", None),
                MailOp::SetFlag { flagged: true } => ("flag", None),
                MailOp::SetFlag { flagged: false } => ("unflag", None),
                MailOp::Categorize { .. } => ("categorize", None),
                MailOp::Move { destination_id } => (
                    "move",
                    folders.iter().find(|f| f.folder.id == *destination_id),
                ),
                MailOp::Delete => ("delete", None),
            };
            Some(MailChange {
                id: op.id,
                action,
                folder_name: folder.and_then(|f| f.folder.display_name.clone()),
                folder_role: folder.and_then(|f| f.well_known_name.clone()),
                subject: op.label,
                status: match op.status {
                    db::PendingStatus::Queued => MailChangeStatus::Queued,
                    db::PendingStatus::Failed => MailChangeStatus::Failed,
                },
                attempts: op.attempts,
                last_error: op.last_error,
                created_at: op.created_at,
                next_attempt_at: op.next_attempt_at,
            })
        })
        .collect())
}

/// Versucht eine wartende oder abgelehnte Änderung an einer Mail sofort erneut.
#[tauri::command]
pub async fn retry_mail_change(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
    id: String,
) -> CommandResult<()> {
    let account = state.account(&account_id)?;
    if !db::requeue_op(&state.db, account.id(), &id).await? {
        return Err(CommandError::new(
            ErrorKind::NotFound,
            "Die Änderung wartet nicht mehr.",
        ));
    }
    spawn_pending_changes(app, account);
    Ok(())
}

/// Verwirft eine Änderung an einer Mail. Die Mail wird beim Anbieter neu
/// geholt, damit lokal wieder sein Stand gilt; offline schlägt das mit
/// `network` fehl, und die Änderung bleibt stehen.
#[tauri::command]
pub async fn discard_mail_change(
    state: State<'_, AppState>,
    account_id: String,
    id: String,
) -> CommandResult<()> {
    let account = state.account(&account_id)?;
    let discard = async {
        let _pending = account.pending_lock.lock().await;
        mail_ops::discard(&state.db, &account.graph()?, account.id(), &id)
            .await
            .map_err(not_discarded)
    };
    account.sign_out_signal.run(discard).await?;
    Ok(())
}
