//! Eigene Labels: die Liste eines Kontos, welche an einer Mail oder Konversation stehen und
//! welche Mails ein Label tragen.
//!
//! Mails nennen nur IDs. Name und Farbe holt die Oberfläche aus der Liste; so gilt ein neuer
//! Name überall, ohne dass sie die Mails noch einmal liest.

use serde::Serialize;
use tauri::State;

use super::{
    AccountState, AppState, CommandResult, ConversationSummary, MAX_FOLDER_MESSAGES, MessageSummary,
};
use crate::db::{self, ConversationEntry, OwnLabel};
use crate::model::Message;

/// Wann ein Label in der Ordnerleiste steht.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LabelVisibility {
    Show,
    /// Nur mit ungelesenen Mails.
    ShowIfUnread,
    Hide,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LabelSummary {
    id: String,
    /// Ganzer Name; `Verein/Chor` liegt unter `Verein`.
    name: String,
    /// `#rrggbb`, unverändert vom Anbieter; `None` ohne eigene Farbe.
    text_color: Option<String>,
    background_color: Option<String>,
    sidebar: LabelVisibility,
    /// Steht auch in Listen an den Mails, nicht nur an der offenen.
    in_lists: bool,
    /// Ungelesene Mails, soweit sie hier schon da sind, ohne Gelöschte und Junk.
    unread_count: i64,
    /// Vielleicht fehlen noch Mails; auch, solange niemand das Label geöffnet hat.
    older_missing: bool,
}

impl From<OwnLabel> for LabelSummary {
    fn from(own: OwnLabel) -> Self {
        let label = own.label;
        Self {
            id: label.id,
            name: label.name,
            text_color: label.text_color,
            background_color: label.background_color,
            // Gmail lässt beides weg, solange niemand etwas eingestellt hat.
            sidebar: match label.list_visibility.as_deref() {
                Some("labelHide") => LabelVisibility::Hide,
                Some("labelShowIfUnread") => LabelVisibility::ShowIfUnread,
                _ => LabelVisibility::Show,
            },
            in_lists: label.message_visibility.as_deref() != Some("hide"),
            unread_count: own.unread_count,
            older_missing: own.older_missing,
        }
    }
}

/// Eigene Labels eines Kontos aus der lokalen Datenbank, nach Name; leer, wenn es keine hat.
#[tauri::command]
pub async fn mail_labels(
    state: State<'_, AppState>,
    account_id: String,
) -> CommandResult<Vec<LabelSummary>> {
    state.account(&account_id)?.own_labels().await
}

/// Neueste Mails mit einem eigenen Label, gleich in welchem Ordner, ohne Gelöschte und Junk. Was
/// noch fehlt, holt `sync_folder` mit der ID des Labels.
#[tauri::command]
pub async fn label_messages(
    state: State<'_, AppState>,
    account_id: String,
    label_id: String,
    limit: u32,
) -> CommandResult<Vec<MessageSummary>> {
    let account = state.account(&account_id)?;
    account.labeled_messages(&label_id, limit).await
}

/// Konversationen, in denen eine Mail das Label trägt, nach der neuesten davon sortiert.
#[tauri::command]
pub async fn label_conversations(
    state: State<'_, AppState>,
    account_id: String,
    label_id: String,
    limit: u32,
) -> CommandResult<Vec<ConversationSummary>> {
    let account = state.account(&account_id)?;
    account.labeled_conversations(&label_id, limit).await
}

impl AccountState {
    pub(super) async fn labeled_messages(
        &self,
        label_id: &str,
        limit: u32,
    ) -> CommandResult<Vec<MessageSummary>> {
        // Gelöscht, während es offen war, oder keines der eigenen.
        if !db::own_label_exists(&self.db, self.id(), label_id).await? {
            return Ok(Vec::new());
        }
        let limit = limit.min(MAX_FOLDER_MESSAGES).into();
        let messages = db::list_label_messages(&self.db, self.id(), label_id, limit).await?;
        self.summaries(messages).await
    }

    pub(super) async fn labeled_conversations(
        &self,
        label_id: &str,
        limit: u32,
    ) -> CommandResult<Vec<ConversationSummary>> {
        if !db::own_label_exists(&self.db, self.id(), label_id).await? {
            return Ok(Vec::new());
        }
        let limit = limit.min(MAX_FOLDER_MESSAGES).into();
        let entries = db::list_label_conversations(&self.db, self.id(), label_id, limit).await?;
        self.conversation_rows(entries, label_id).await
    }

    pub(super) async fn own_labels(&self) -> CommandResult<Vec<LabelSummary>> {
        let labels = db::own_labels(&self.db, self.id()).await?;
        Ok(labels.into_iter().map(LabelSummary::from).collect())
    }

    /// Mails dieses Kontos für die Oberfläche, samt ihren eigenen Labels.
    pub(super) async fn summaries(
        &self,
        messages: Vec<Message>,
    ) -> CommandResult<Vec<MessageSummary>> {
        let mut rows: Vec<_> = messages
            .into_iter()
            .map(|m| MessageSummary::of(self.id(), m))
            .collect();
        self.add_labels(rows.iter_mut()).await?;
        Ok(rows)
    }

    /// Konversationen eines Ordners für die Oberfläche, samt den eigenen Labels aller ihrer
    /// Mails.
    pub(super) async fn conversations(
        &self,
        folder_id: &str,
        limit: u32,
    ) -> CommandResult<Vec<ConversationSummary>> {
        let entries = db::list_conversations(&self.db, self.id(), folder_id, limit.into()).await?;
        self.conversation_rows(entries, folder_id).await
    }

    /// `list_id` ist der Ordner oder das Label, aus dessen Sicht die Mails zählen.
    async fn conversation_rows(
        &self,
        entries: Vec<ConversationEntry>,
        list_id: &str,
    ) -> CommandResult<Vec<ConversationSummary>> {
        let mut rows: Vec<_> = entries
            .into_iter()
            .map(|e| ConversationSummary::of(self.id(), e))
            .collect();
        if !self.capabilities().labels {
            return Ok(rows);
        }
        self.add_labels(rows.iter_mut().map(|row| &mut row.latest))
            .await?;
        let ids: Vec<&str> = rows
            .iter()
            .filter_map(|row| row.latest.conversation_id.as_deref())
            .collect();
        let mut labels =
            db::own_labels_of_conversations(&self.db, self.id(), list_id, &ids).await?;
        for row in &mut rows {
            row.labels = match &row.latest.conversation_id {
                Some(id) => labels.remove(id).into_iter().flatten().collect(),
                None => row.latest.labels.clone(),
            };
        }
        Ok(rows)
    }

    /// Eine Abfrage für alle Zeilen, und keine bei Konten ohne Labels.
    async fn add_labels(
        &self,
        rows: impl Iterator<Item = &mut MessageSummary>,
    ) -> CommandResult<()> {
        if !self.capabilities().labels {
            return Ok(());
        }
        let rows: Vec<_> = rows.collect();
        let ids: Vec<&str> = rows.iter().map(|row| row.id.as_str()).collect();
        let mut labels = db::own_labels_of_messages(&self.db, self.id(), &ids).await?;
        for row in rows {
            row.labels = labels.remove(&row.id).into_iter().flatten().collect();
        }
        Ok(())
    }
}
