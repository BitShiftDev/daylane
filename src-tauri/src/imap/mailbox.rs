//! Ein Postfach über IMAP als [`MailProvider`]. Bisher liest er nur; ändern, suchen
//! und senden kommen noch.

use super::content::Mail;
use super::folders::{self, stored};
use super::line::{Access, Line, Talk};
use super::messages;
use crate::db::{self, Db, ImapFolder};
use crate::model::{
    ComposeKind, DraftContent, FileInfo, MailFolder, Message, MessageBody, MessageFlags, Page,
    RemoteAttachment, RemoteDraft, RemoteDraftContent, UploadProgress,
};
use crate::provider::{MailProvider, ProviderError};
use crate::texts;

/// Kopien teilen sich die Verbindung zum Server.
#[derive(Clone)]
pub struct ImapMailbox {
    db: Db,
    account_id: String,
    line: Line,
}

impl ImapMailbox {
    /// Verbunden wird erst beim ersten Abruf.
    pub fn new(db: Db, account_id: &str, access: Access) -> Self {
        Self {
            db,
            account_id: account_id.to_owned(),
            line: Line::new(access),
        }
    }

    /// Öffnet den Ordner, in dem die Mail liegt, und nennt ihre Nummer darin. `None`,
    /// wenn es die Mail nicht mehr gibt.
    async fn locate(
        &self,
        talk: &mut Talk<'_>,
        message_id: &str,
    ) -> Result<Option<(ImapFolder, u32)>, ProviderError> {
        let location = db::imap_location(&self.db, &self.account_id, message_id)
            .await
            .map_err(stored)?;
        let Some(location) = location else {
            return Ok(None);
        };
        let opened = messages::open(talk, &location.folder.name).await?;
        match location.uid {
            Some(uid) if location.folder.uid_validity == Some(opened.validity) => {
                Ok(Some((location.folder, uid)))
            }
            // Die Mail kann es noch geben; wo, zeigt erst der nächste Abgleich.
            _ => Err(ProviderError::Reset),
        }
    }

    async fn mail(
        &self,
        talk: &mut Talk<'_>,
        message_id: &str,
    ) -> Result<Option<Mail>, ProviderError> {
        match self.locate(talk, message_id).await? {
            Some((_, uid)) => Ok(Mail::find(talk, uid).await?),
            None => Ok(None),
        }
    }
}

impl MailProvider for ImapMailbox {
    async fn check_access(&self) -> Result<(), ProviderError> {
        let mut talk = self.line.talk().await;
        messages::open(&mut talk, folders::INBOX_NAME).await?;
        Ok(())
    }

    async fn mail_folders_delta(
        &self,
        cursor: Option<&str>,
    ) -> Result<Page<MailFolder>, ProviderError> {
        let mut talk = self.line.talk().await;
        folders::delta(&self.db, &self.account_id, &mut talk, cursor).await
    }

    async fn messages_delta(
        &self,
        folder_id: &str,
        cursor: Option<&str>,
    ) -> Result<Page<Message>, ProviderError> {
        let mut talk = self.line.talk().await;
        let folder = db::imap_folder(&self.db, &self.account_id, folder_id)
            .await
            .map_err(stored)?
            .ok_or_else(|| ProviderError::NotFound(texts::folders::gone().to_owned()))?;
        messages::delta(&self.db, &self.account_id, &folder, &mut talk, cursor).await
    }

    async fn well_known_folder_id(&self, name: &str) -> Result<Option<String>, ProviderError> {
        db::imap_folder_with_role(&self.db, &self.account_id, name)
            .await
            .map_err(stored)
    }

    async fn message_body(&self, message_id: &str) -> Result<Option<MessageBody>, ProviderError> {
        let mut talk = self.line.talk().await;
        match self.mail(&mut talk, message_id).await? {
            Some(mail) => Ok(Some(mail.body(&mut talk).await?)),
            None => Ok(None),
        }
    }

    async fn get_message(&self, message_id: &str) -> Result<Option<Message>, ProviderError> {
        let mut talk = self.line.talk().await;
        match self.locate(&mut talk, message_id).await? {
            Some((folder, uid)) => {
                messages::get(&self.db, &self.account_id, &folder, &mut talk, uid).await
            }
            None => Ok(None),
        }
    }

    async fn list_attachments(
        &self,
        message_id: &str,
    ) -> Result<Option<Vec<RemoteAttachment>>, ProviderError> {
        let mut talk = self.line.talk().await;
        let mail = self.mail(&mut talk, message_id).await?;
        Ok(mail.map(|mail| mail.attachments()))
    }

    async fn attachment_content(
        &self,
        message_id: &str,
        attachment_id: &str,
    ) -> Result<Option<Vec<u8>>, ProviderError> {
        let mut talk = self.line.talk().await;
        match self.mail(&mut talk, message_id).await? {
            Some(mail) => Ok(mail.attachment(&mut talk, attachment_id).await?),
            None => Ok(None),
        }
    }

    // ---------- Noch nicht möglich ----------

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

    async fn delete_message(&self, _message_id: &str) -> Result<(), ProviderError> {
        Err(ProviderError::Unsupported)
    }

    async fn search_messages(&self, _query: &str) -> Result<Vec<Message>, ProviderError> {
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

    async fn create_draft(
        &self,
        _kind: ComposeKind,
        _source_id: Option<&str>,
        _marker: &str,
    ) -> Result<String, ProviderError> {
        Err(ProviderError::Unsupported)
    }

    async fn find_by_marker(&self, _marker: &str) -> Result<Vec<RemoteDraft>, ProviderError> {
        Err(ProviderError::Unsupported)
    }

    async fn update_draft(
        &self,
        _draft_id: &str,
        _content: &DraftContent,
        _marker: &str,
    ) -> Result<bool, ProviderError> {
        Err(ProviderError::Unsupported)
    }

    async fn send_draft(&self, _draft_id: &str) -> Result<bool, ProviderError> {
        Err(ProviderError::Unsupported)
    }

    async fn draft_content(
        &self,
        _message_id: &str,
    ) -> Result<Option<RemoteDraftContent>, ProviderError> {
        Err(ProviderError::Unsupported)
    }

    async fn add_attachment(
        &self,
        _draft_id: &str,
        _file: FileInfo<'_>,
        _content: &[u8],
    ) -> Result<Option<String>, ProviderError> {
        Err(ProviderError::Unsupported)
    }

    async fn create_upload_session(
        &self,
        _draft_id: &str,
        _file: FileInfo<'_>,
        _size: u64,
    ) -> Result<Option<String>, ProviderError> {
        Err(ProviderError::Unsupported)
    }

    async fn upload_chunk(
        &self,
        _upload_url: &str,
        _offset: u64,
        _total: u64,
        _chunk: &[u8],
    ) -> Result<UploadProgress, ProviderError> {
        Err(ProviderError::Unsupported)
    }

    async fn delete_attachment(
        &self,
        _draft_id: &str,
        _attachment_id: &str,
    ) -> Result<(), ProviderError> {
        Err(ProviderError::Unsupported)
    }
}
