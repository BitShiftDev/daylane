//! „Alle Konten“: der gemeinsame Posteingang.
//!
//! Nur Lesen geht über mehrere Konten zugleich. Jede Mail nennt ihr Konto
//! (`MessageSummary::account_id`), und jede Aktion nennt es wieder.

use std::cmp::Reverse;
use std::sync::Arc;

use tauri::State;

use super::accounts::AccountState;
use super::{
    AppState, CommandResult, ConversationSummary, INBOX, MAX_FOLDER_MESSAGES, MessageSummary,
};
use crate::db;

impl AppState {
    /// Was unter „Alle Konten“ steht: jedes Konto, von den geteilten
    /// Postfächern nur die eingeschalteten.
    pub(super) fn joint_accounts(&self) -> Vec<Arc<AccountState>> {
        let mut accounts = self.accounts.all();
        accounts.retain(|a| a.joins());
        accounts
    }

    /// Die neuesten `limit` Mails aus allen Posteingängen. Sortiert und
    /// begrenzt wird je Konto in der Datenbank; was dort hinter `limit` steht,
    /// stünde auch zusammen dahinter.
    pub(super) async fn joint_messages(&self, limit: u32) -> CommandResult<Vec<MessageSummary>> {
        let limit = limit.min(MAX_FOLDER_MESSAGES);
        let mut all = Vec::new();
        for account in self.joint_accounts() {
            let id = account.id();
            if let Some(inbox) = db::well_known_folder(&self.db, id, INBOX).await? {
                let messages = db::list_messages(&self.db, id, &inbox, limit.into()).await?;
                all.extend(messages.into_iter().map(|m| MessageSummary::of(id, m)));
            }
        }
        Ok(newest(all, limit, |m| m))
    }

    /// Wie `joint_messages`, nach Konversationen gruppiert. Dieselbe
    /// Konversation in zwei Konten bleibt getrennt: Eine Antwort geht von
    /// genau einem aus.
    pub(super) async fn joint_conversations(
        &self,
        limit: u32,
    ) -> CommandResult<Vec<ConversationSummary>> {
        let limit = limit.min(MAX_FOLDER_MESSAGES);
        let mut all = Vec::new();
        for account in self.joint_accounts() {
            let id = account.id();
            if let Some(inbox) = db::well_known_folder(&self.db, id, INBOX).await? {
                let entries = db::list_conversations(&self.db, id, &inbox, limit.into()).await?;
                all.extend(entries.into_iter().map(|e| ConversationSummary::of(id, e)));
            }
        }
        Ok(newest(all, limit, |c| &c.latest))
    }
}

/// Die neuesten `limit` Zeilen; bei gleicher Zeit bleibt die Reihenfolge der Konten.
fn newest<T>(mut rows: Vec<T>, limit: u32, mail: impl Fn(&T) -> &MessageSummary) -> Vec<T> {
    rows.sort_by(|a, b| Reverse(&mail(a).received_at).cmp(&Reverse(&mail(b).received_at)));
    rows.truncate(limit as usize);
    rows
}

/// Neueste Mails aus den Posteingängen aller Konten.
#[tauri::command]
pub async fn joint_messages(
    state: State<'_, AppState>,
    limit: u32,
) -> CommandResult<Vec<MessageSummary>> {
    state.joint_messages(limit).await
}

/// Konversationen aus den Posteingängen aller Konten.
#[tauri::command]
pub async fn joint_conversations(
    state: State<'_, AppState>,
    limit: u32,
) -> CommandResult<Vec<ConversationSummary>> {
    state.joint_conversations(limit).await
}
