//! Mail-Aktionen: Gelesen und Ungelesen, Kennzeichnen, Verschieben,
//! Archivieren und Löschen. Sie wirken sofort lokal und warten in der
//! allgemeinen Outbox (`pending_op`), bis der Anbieter sie angenommen hat.

use tauri::{AppHandle, State};

use super::accounts::AccountState;
use super::pending_changes::spawn_pending_changes;
use super::{AppState, CommandError, CommandResult, ErrorKind};
use crate::auth;
use crate::db;
use crate::model::{MailAction, Message};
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
