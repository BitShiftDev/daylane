//! Zugang eines Kontos zu seinem Anbieter, gleich welchem.

use tokio::sync::OwnedMutexGuard;

use crate::db::OutboxEntry;
use crate::google::GoogleClient;
use crate::graph::account::MicrosoftClient;
use crate::imap::ImapMailbox;
use crate::model::{
    LabelOp, MailFolder, MailboxChanges, Message, MessageBody, MessageFlags, Page,
    RemoteAttachment, RemoteDraftContent,
};
use crate::provider::{
    DeliveryError, Halt, MailProvider, OutgoingMail, Provider, ProviderError, SearchHits,
};

/// Ein Enum, denn als `dyn` gehen die Traits mit ihren `async`-Methoden nicht.
pub(crate) enum AccountClient {
    Microsoft(MicrosoftClient),
    Google(GoogleClient),
    Imap(ImapMailbox),
}

macro_rules! either {
    ($self:expr, $client:ident => $call:expr) => {
        match $self {
            Self::Microsoft($client) => $call,
            Self::Google($client) => $call,
            Self::Imap($client) => $call,
        }
    };
}

impl Provider for AccountClient {
    // Bisher hat nur Microsoft beides.
    type Calendar = MicrosoftClient;
    type Contacts = MicrosoftClient;

    fn calendar(&self) -> Option<&MicrosoftClient> {
        match self {
            Self::Microsoft(client) => client.calendar(),
            Self::Google(_) | Self::Imap(_) => None,
        }
    }

    fn contacts(&self) -> Option<&MicrosoftClient> {
        match self {
            Self::Microsoft(client) => client.contacts(),
            Self::Google(_) | Self::Imap(_) => None,
        }
    }
}

impl MailProvider for AccountClient {
    async fn check_access(&self) -> Result<(), ProviderError> {
        either!(self, client => client.check_access().await)
    }

    async fn mail_folders_delta(
        &self,
        cursor: Option<&str>,
    ) -> Result<Page<MailFolder>, ProviderError> {
        either!(self, client => client.mail_folders_delta(cursor).await)
    }

    async fn follow_changes(&self) -> Result<MailboxChanges, ProviderError> {
        either!(self, client => client.follow_changes().await)
    }

    async fn compare_mailbox(&self) -> Result<Option<MailboxChanges>, ProviderError> {
        either!(self, client => client.compare_mailbox().await)
    }

    async fn messages_delta(
        &self,
        folder_id: &str,
        cursor: Option<&str>,
    ) -> Result<Page<Message>, ProviderError> {
        either!(self, client => client.messages_delta(folder_id, cursor).await)
    }

    fn lists_every_message(&self) -> bool {
        either!(self, client => client.lists_every_message())
    }

    async fn ready_for_older_messages(&self) {
        either!(self, client => client.ready_for_older_messages().await);
    }

    async fn ready_to_prefetch(&self) {
        either!(self, client => client.ready_to_prefetch().await);
    }

    async fn has_room_for_older_texts(&self) -> bool {
        either!(self, client => client.has_room_for_older_texts().await)
    }

    async fn well_known_folder_id(&self, name: &str) -> Result<Option<String>, ProviderError> {
        either!(self, client => client.well_known_folder_id(name).await)
    }

    async fn message_body(&self, message_id: &str) -> Result<Option<MessageBody>, ProviderError> {
        either!(self, client => client.message_body(message_id).await)
    }

    async fn send_mail(&self, mail: &OutgoingMail<'_>) -> Result<(), DeliveryError> {
        either!(self, client => client.send_mail(mail).await)
    }

    async fn save_draft(&self, mail: &OutgoingMail<'_>, halt: &Halt) -> Result<(), DeliveryError> {
        either!(self, client => client.save_draft(mail, halt).await)
    }

    async fn delete_message(&self, message_id: &str) -> Result<(), ProviderError> {
        either!(self, client => client.delete_message(message_id).await)
    }

    async fn lock_mail_state(&self) -> Option<OwnedMutexGuard<()>> {
        either!(self, client => client.lock_mail_state().await)
    }

    async fn get_message(&self, message_id: &str) -> Result<Option<Message>, ProviderError> {
        either!(self, client => client.get_message(message_id).await)
    }

    async fn update_message(
        &self,
        message_id: &str,
        flags: &MessageFlags,
    ) -> Result<Option<Message>, ProviderError> {
        either!(self, client => client.update_message(message_id, flags).await)
    }

    async fn move_message(
        &self,
        message_id: &str,
        destination_id: &str,
    ) -> Result<Option<Message>, ProviderError> {
        either!(self, client => client.move_message(message_id, destination_id).await)
    }

    async fn label_message(
        &self,
        message_id: &str,
        change: &LabelOp,
    ) -> Result<Option<Message>, ProviderError> {
        either!(self, client => client.label_message(message_id, change).await)
    }

    async fn create_mail_folder(
        &self,
        parent_id: Option<&str>,
        name: &str,
    ) -> Result<Option<MailFolder>, ProviderError> {
        either!(self, client => client.create_mail_folder(parent_id, name).await)
    }

    async fn rename_mail_folder(
        &self,
        folder_id: &str,
        name: &str,
    ) -> Result<Option<MailFolder>, ProviderError> {
        either!(self, client => client.rename_mail_folder(folder_id, name).await)
    }

    async fn move_mail_folder(
        &self,
        folder_id: &str,
        destination_id: &str,
    ) -> Result<Option<MailFolder>, ProviderError> {
        either!(self, client => client.move_mail_folder(folder_id, destination_id).await)
    }

    async fn delete_mail_folder(&self, folder_id: &str) -> Result<(), ProviderError> {
        either!(self, client => client.delete_mail_folder(folder_id).await)
    }

    async fn discard_draft(&self, mail: &OutgoingMail<'_>) -> Result<(), DeliveryError> {
        either!(self, client => client.discard_draft(mail).await)
    }

    fn draft_to_discard<'a>(&self, entry: &'a OutboxEntry) -> Option<&'a str> {
        either!(self, client => client.draft_to_discard(entry))
    }

    fn uploads_drafts_aside(&self) -> bool {
        either!(self, client => client.uploads_drafts_aside())
    }

    fn sent_mail_needs_sync(&self) -> bool {
        either!(self, client => client.sent_mail_needs_sync())
    }

    fn keeps_draft_files(&self) -> bool {
        either!(self, client => client.keeps_draft_files())
    }

    async fn draft_content(
        &self,
        message_id: &str,
    ) -> Result<Option<RemoteDraftContent>, ProviderError> {
        either!(self, client => client.draft_content(message_id).await)
    }

    async fn list_attachments(
        &self,
        message_id: &str,
    ) -> Result<Option<Vec<RemoteAttachment>>, ProviderError> {
        either!(self, client => client.list_attachments(message_id).await)
    }

    async fn attachment_content(
        &self,
        message_id: &str,
        attachment_id: &str,
    ) -> Result<Option<Vec<u8>>, ProviderError> {
        either!(self, client => client.attachment_content(message_id, attachment_id).await)
    }

    async fn search_messages(&self, query: &str) -> Result<SearchHits, ProviderError> {
        either!(self, client => client.search_messages(query).await)
    }

    fn search_ends_previous(&self) -> bool {
        either!(self, client => client.search_ends_previous())
    }

    async fn catch_up(&self, hits: SearchHits) -> Result<SearchHits, ProviderError> {
        either!(self, client => client.catch_up(hits).await)
    }
}
