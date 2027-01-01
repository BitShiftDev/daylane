//! Ein Gmail-Postfach als [`MailProvider`]. Es lässt sich bisher nur lesen.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard};

use super::account::Login;
use super::budget::Budget;
use super::changes;
use super::comparison::{self, Comparison};
use super::content::{self, Recent};
use super::http::cost;
use super::messages::{self, MailList};
use super::places::{self, Place};
use super::search;
use crate::db::Db;
use crate::model::{
    MailFolder, MailboxChanges, Message, MessageBody, MessageFlags, Page, RemoteAttachment,
    RemoteDraftContent,
};
use crate::provider::{DeliveryError, MailProvider, OutgoingMail, ProviderError, SearchHits};

/// Was zwischen zwei Abschnitten nur im Speicher steht. Geht es verloren, beginnt es von vorn.
#[derive(Default)]
pub(super) struct Progress {
    /// Listen, die noch nicht zu Ende gelesen sind, nach der ID ihres Platzes oder Labels.
    pub lists: HashMap<String, MailList>,
    pub comparison: Option<Comparison>,
    /// Labels, deren Liste schon einmal leer war, obwohl Mails sie tragen.
    pub empty_lists: HashSet<String>,
}

/// Kopien teilen sich, was das Konto Google noch fragen darf, wie weit es ist und welche Mails
/// zuletzt offen waren.
#[derive(Clone)]
pub struct GoogleClient {
    pub(super) db: Db,
    pub(super) account_id: String,
    pub(super) login: Login,
    pub(super) budget: Arc<Budget>,
    pub(super) progress: Arc<Mutex<Progress>>,
    pub(super) recent: Arc<Recent>,
}

impl GoogleClient {
    pub(super) fn progress(&self) -> MutexGuard<'_, Progress> {
        self.progress.lock().expect("Sperre nicht vergiftet")
    }
}

impl MailProvider for GoogleClient {
    async fn check_access(&self) -> Result<(), ProviderError> {
        self.login.access_token().await?;
        Ok(())
    }

    async fn mail_folders_delta(
        &self,
        cursor: Option<&str>,
    ) -> Result<Page<MailFolder>, ProviderError> {
        places::delta(self, cursor).await
    }

    async fn follow_changes(&self) -> Result<MailboxChanges, ProviderError> {
        changes::follow(self).await
    }

    async fn compare_mailbox(&self) -> Result<Option<MailboxChanges>, ProviderError> {
        comparison::compare(self).await
    }

    async fn messages_delta(
        &self,
        folder_id: &str,
        cursor: Option<&str>,
    ) -> Result<Page<Message>, ProviderError> {
        messages::delta(self, folder_id, cursor).await
    }

    /// Ein Abschnitt liefert nur, was noch fehlte.
    fn lists_every_message(&self) -> bool {
        false
    }

    async fn ready_for_older_messages(&self) {
        self.budget.spare(messages::SECTION_COST).await;
    }

    async fn well_known_folder_id(&self, name: &str) -> Result<Option<String>, ProviderError> {
        Ok(Place::with_role(name).map(|place| place.id().to_owned()))
    }

    async fn ready_to_prefetch(&self) {
        self.budget.spare(cost::FULL).await;
    }

    async fn message_body(&self, message_id: &str) -> Result<Option<MessageBody>, ProviderError> {
        content::body(self, message_id).await
    }

    async fn send_mail(&self, _mail: &OutgoingMail<'_>) -> Result<(), DeliveryError> {
        Err(ProviderError::Unsupported.into())
    }

    async fn save_draft(&self, _mail: &OutgoingMail<'_>) -> Result<(), DeliveryError> {
        Err(ProviderError::Unsupported.into())
    }

    async fn delete_message(&self, _message_id: &str) -> Result<(), ProviderError> {
        Err(ProviderError::Unsupported)
    }

    async fn get_message(&self, _message_id: &str) -> Result<Option<Message>, ProviderError> {
        Err(ProviderError::Unsupported)
    }

    async fn update_message(
        &self,
        _message_id: &str,
        _flags: &MessageFlags,
    ) -> Result<Option<Message>, ProviderError> {
        Err(ProviderError::Unsupported)
    }

    async fn move_message(
        &self,
        _message_id: &str,
        _destination_id: &str,
    ) -> Result<Option<Message>, ProviderError> {
        Err(ProviderError::Unsupported)
    }

    async fn create_mail_folder(
        &self,
        _parent_id: Option<&str>,
        _name: &str,
    ) -> Result<Option<MailFolder>, ProviderError> {
        Err(ProviderError::Unsupported)
    }

    async fn rename_mail_folder(
        &self,
        _folder_id: &str,
        _name: &str,
    ) -> Result<Option<MailFolder>, ProviderError> {
        Err(ProviderError::Unsupported)
    }

    async fn move_mail_folder(
        &self,
        _folder_id: &str,
        _destination_id: &str,
    ) -> Result<Option<MailFolder>, ProviderError> {
        Err(ProviderError::Unsupported)
    }

    async fn delete_mail_folder(&self, _folder_id: &str) -> Result<(), ProviderError> {
        Err(ProviderError::Unsupported)
    }

    async fn draft_content(
        &self,
        _message_id: &str,
    ) -> Result<Option<RemoteDraftContent>, ProviderError> {
        Err(ProviderError::Unsupported)
    }

    async fn list_attachments(
        &self,
        message_id: &str,
    ) -> Result<Option<Vec<RemoteAttachment>>, ProviderError> {
        content::attachments(self, message_id).await
    }

    async fn attachment_content(
        &self,
        message_id: &str,
        attachment_id: &str,
    ) -> Result<Option<Vec<u8>>, ProviderError> {
        content::part_content(self, message_id, attachment_id).await
    }

    async fn search_messages(&self, query: &str) -> Result<SearchHits, ProviderError> {
        search::search(self, query).await
    }

    fn search_ends_previous(&self) -> bool {
        true
    }

    async fn catch_up(&self, hits: SearchHits) -> Result<SearchHits, ProviderError> {
        search::catch_up(self, hits).await
    }
}
