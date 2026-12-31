//! Das Postfach eines Google-Kontos, solange Daylane Gmail noch nicht kann: leer,
//! und ändern oder senden lässt sich nichts.

use super::account::Login;
use crate::model::{
    MailFolder, Message, MessageBody, MessageFlags, Next, Page, RemoteAttachment,
    RemoteDraftContent,
};
use crate::provider::{DeliveryError, MailProvider, OutgoingMail, ProviderError};

pub struct GoogleClient(Login);

impl GoogleClient {
    pub(super) fn new(login: Login) -> Self {
        Self(login)
    }
}

/// Eine Seite ohne Inhalt. Der leere Abgleichstand heißt: Hier war noch nie
/// etwas abgeglichen.
fn nothing<T>() -> Page<T> {
    Page {
        changes: Vec::new(),
        next: Next::Done(String::new()),
    }
}

impl MailProvider for GoogleClient {
    async fn check_access(&self) -> Result<(), ProviderError> {
        self.0.access_token().await?;
        Ok(())
    }

    /// Holt ein Access-Token, obwohl es nichts abzufragen gibt: So fällt auf,
    /// wenn die Anmeldung abgelaufen ist.
    async fn mail_folders_delta(
        &self,
        _cursor: Option<&str>,
    ) -> Result<Page<MailFolder>, ProviderError> {
        self.0.access_token().await?;
        Ok(nothing())
    }

    async fn messages_delta(
        &self,
        _folder_id: &str,
        _cursor: Option<&str>,
    ) -> Result<Page<Message>, ProviderError> {
        Ok(nothing())
    }

    async fn well_known_folder_id(&self, _name: &str) -> Result<Option<String>, ProviderError> {
        Ok(None)
    }

    async fn message_body(&self, _message_id: &str) -> Result<Option<MessageBody>, ProviderError> {
        Ok(None)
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
        Ok(None)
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
        Ok(None)
    }

    async fn list_attachments(
        &self,
        _message_id: &str,
    ) -> Result<Option<Vec<RemoteAttachment>>, ProviderError> {
        Ok(None)
    }

    async fn attachment_content(
        &self,
        _message_id: &str,
        _attachment_id: &str,
    ) -> Result<Option<Vec<u8>>, ProviderError> {
        Ok(None)
    }

    async fn search_messages(&self, _query: &str) -> Result<Vec<Message>, ProviderError> {
        Ok(Vec::new())
    }
}
