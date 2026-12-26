//! Zugang eines Kontos zu seinem Anbieter, gleich welchem.

use crate::graph::account::MicrosoftClient;
use crate::imap::ImapMailbox;
use crate::model::{
    ComposeKind, DraftContent, FileInfo, MailFolder, Message, MessageBody, MessageFlags, Page,
    RemoteAttachment, RemoteDraft, RemoteDraftContent, UploadProgress,
};
use crate::provider::{MailProvider, Provider, ProviderError};

/// Ein Enum, denn als `dyn` gehen die Traits mit ihren `async`-Methoden nicht.
pub(crate) enum AccountClient {
    Microsoft(MicrosoftClient),
    Imap(ImapMailbox),
}

macro_rules! either {
    ($self:expr, $client:ident => $call:expr) => {
        match $self {
            Self::Microsoft($client) => $call,
            Self::Imap($client) => $call,
        }
    };
}

impl Provider for AccountClient {
    // Nur Microsoft hat beides.
    type Calendar = MicrosoftClient;
    type Contacts = MicrosoftClient;

    fn calendar(&self) -> Option<&MicrosoftClient> {
        match self {
            Self::Microsoft(client) => client.calendar(),
            Self::Imap(_) => None,
        }
    }

    fn contacts(&self) -> Option<&MicrosoftClient> {
        match self {
            Self::Microsoft(client) => client.contacts(),
            Self::Imap(_) => None,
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

    async fn messages_delta(
        &self,
        folder_id: &str,
        cursor: Option<&str>,
    ) -> Result<Page<Message>, ProviderError> {
        either!(self, client => client.messages_delta(folder_id, cursor).await)
    }

    async fn well_known_folder_id(&self, name: &str) -> Result<Option<String>, ProviderError> {
        either!(self, client => client.well_known_folder_id(name).await)
    }

    async fn message_body(&self, message_id: &str) -> Result<Option<MessageBody>, ProviderError> {
        either!(self, client => client.message_body(message_id).await)
    }

    async fn create_draft(
        &self,
        kind: ComposeKind,
        source_id: Option<&str>,
        marker: &str,
    ) -> Result<String, ProviderError> {
        either!(self, client => client.create_draft(kind, source_id, marker).await)
    }

    async fn find_by_marker(&self, marker: &str) -> Result<Vec<RemoteDraft>, ProviderError> {
        either!(self, client => client.find_by_marker(marker).await)
    }

    async fn update_draft(
        &self,
        draft_id: &str,
        content: &DraftContent,
        marker: &str,
    ) -> Result<bool, ProviderError> {
        either!(self, client => client.update_draft(draft_id, content, marker).await)
    }

    async fn send_draft(&self, draft_id: &str) -> Result<bool, ProviderError> {
        either!(self, client => client.send_draft(draft_id).await)
    }

    async fn delete_message(&self, message_id: &str) -> Result<(), ProviderError> {
        either!(self, client => client.delete_message(message_id).await)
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

    async fn add_attachment(
        &self,
        draft_id: &str,
        file: FileInfo<'_>,
        content: &[u8],
    ) -> Result<Option<String>, ProviderError> {
        either!(self, client => client.add_attachment(draft_id, file, content).await)
    }

    async fn create_upload_session(
        &self,
        draft_id: &str,
        file: FileInfo<'_>,
        size: u64,
    ) -> Result<Option<String>, ProviderError> {
        either!(self, client => client.create_upload_session(draft_id, file, size).await)
    }

    async fn upload_chunk(
        &self,
        upload_url: &str,
        offset: u64,
        total: u64,
        chunk: &[u8],
    ) -> Result<UploadProgress, ProviderError> {
        either!(self, client => client.upload_chunk(upload_url, offset, total, chunk).await)
    }

    async fn delete_attachment(
        &self,
        draft_id: &str,
        attachment_id: &str,
    ) -> Result<(), ProviderError> {
        either!(self, client => client.delete_attachment(draft_id, attachment_id).await)
    }

    async fn search_messages(&self, query: &str) -> Result<Vec<Message>, ProviderError> {
        either!(self, client => client.search_messages(query).await)
    }
}
