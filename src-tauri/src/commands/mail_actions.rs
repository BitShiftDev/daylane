//! Mail-Aktionen: Gelesen und Ungelesen, Kennzeichnen, Verschieben,
//! Archivieren, Löschen und Labels. Sie wirken sofort lokal und warten in der
//! allgemeinen Outbox (`pending_op`), bis der Anbieter sie angenommen hat.

use tauri::{AppHandle, State};

use super::folders::prepare_trash;
use super::{AppState, CommandError, CommandResult, ErrorKind};
use crate::accounts::AccountState;
use crate::auth;
use crate::background::pending::spawn_pending_changes;
use crate::db;
use crate::model::{MailAction, Message};
use crate::sync::folder_ops::TRASH;
use crate::sync::mail_ops::{self, ActionError, Listed};
use crate::sync::rule_habits;
use crate::texts;

impl From<ActionError> for CommandError {
    fn from(e: ActionError) -> Self {
        match e {
            ActionError::Invalid(message) => CommandError::new(ErrorKind::Invalid, message),
            ActionError::Db(e) => e.into(),
        }
    }
}

/// Wendet eine Aktion auf Mails an. Mit `whole_conversations` steht jede ID
/// für ihre Konversation, gesehen aus dem Ordner `folder_id` oder der Ansicht des Labels
/// `label_id` (siehe `mail_ops::affected_messages`). Gibt die Zahl der geänderten Mails zurück.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn apply_mail_action(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
    folder_id: String,
    label_id: Option<String>,
    message_ids: Vec<String>,
    whole_conversations: bool,
    action: MailAction,
) -> CommandResult<usize> {
    let account = state.account(&account_id)?;
    let list = Listed {
        folder_id: &folder_id,
        label_id: label_id.as_deref(),
    };
    let messages = account
        .mail_to_change(list, &message_ids, whole_conversations, &action)
        .await?;
    if action == MailAction::Delete {
        prepare_trash(&app, &account).await?;
    }
    let changed = account
        .queue_mail_action(list, &message_ids, &messages, &action)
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

impl AccountState {
    /// Die Mails, die eine Aktion ändert; siehe [`apply_mail_action`].
    pub(super) async fn mail_to_change(
        &self,
        list: Listed<'_>,
        ids: &[String],
        whole_conversations: bool,
        action: &MailAction,
    ) -> CommandResult<Vec<Message>> {
        self.require(|c| c.changes_mail)?;
        if matches!(action, MailAction::Label { .. }) {
            self.require(|c| c.labels)?;
        }
        let messages = mail_ops::affected_messages(
            &self.db,
            self.id(),
            list,
            ids,
            whole_conversations,
            action,
        )
        .await?;
        if messages.is_empty() && !ids.is_empty() {
            return Err(CommandError::new(ErrorKind::NotFound, texts::mail::gone()));
        }
        if *action == MailAction::Delete && self.capabilities().labels {
            for draft in messages.iter().filter(|m| mail_ops::is_gmail_draft(m)) {
                // Die Mail dazu ginge trotzdem hinaus.
                if db::is_queued_draft(&self.db, self.id(), &draft.id).await? {
                    return Err(CommandError::new(
                        ErrorKind::Invalid,
                        texts::mail::draft_queued(),
                    ));
                }
            }
        }
        if *action == MailAction::Delete && !self.capabilities().deletes_forever {
            let trash = db::well_known_folder(&self.db, self.id(), TRASH).await?;
            let is_in_trash = |m: &Message| Some(&m.folder_id) == trash.as_ref();
            if messages.iter().any(is_in_trash) {
                return Err(CommandError::new(
                    ErrorKind::Invalid,
                    texts::mail::trash_empties_itself(),
                ));
            }
        }
        Ok(messages)
    }

    /// Reiht eine Aktion für die Mails aus [`AccountState::mail_to_change`] ein und gibt die
    /// Zahl der geänderten zurück.
    pub(super) async fn queue_mail_action(
        &self,
        list: Listed<'_>,
        ids: &[String],
        messages: &[Message],
        action: &MailAction,
    ) -> CommandResult<usize> {
        let (db, next_id) = (&self.db, auth::pkce::random_token);
        let changed = if matches!(action, MailAction::Label { .. }) {
            mail_ops::queue_labels(db, self.id(), list, ids, messages, action, next_id).await
        } else {
            mail_ops::queue_action(db, self.id(), messages, action, next_id).await
        };
        Ok(changed?)
    }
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
