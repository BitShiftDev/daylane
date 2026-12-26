//! Fertige Mails in einen der Standardordner legen (`APPEND`).

use jiff::Timestamp;

use super::line::Talk;
use super::{Command, ImapError, ImapMailbox, Reply, folder_changes};
use crate::db::{self, ImapFolder};
use crate::provider::{DeliveryError, OutgoingMail, ProviderError};

impl ImapMailbox {
    /// Der Ordner mit dieser Rolle; `None`, wenn das Postfach keinen hat.
    pub(super) async fn role_folder(
        &self,
        mail: &OutgoingMail<'_>,
        role: &str,
    ) -> Result<Option<ImapFolder>, DeliveryError> {
        let folders = db::imap_folders(mail.db, mail.account_id).await?;
        if folders.is_empty() {
            // Vor dem ersten Abgleich ist noch keiner bekannt.
            return Err(ProviderError::Reset.into());
        }
        let has_role = |folder: &ImapFolder| folder.role.as_deref() == Some(role);
        Ok(folders.into_iter().find(has_role))
    }

    /// Wie [`Self::role_folder`]; fehlt er, entsteht er unter dem Namen `name`.
    pub(super) async fn role_folder_or_new(
        &self,
        mail: &OutgoingMail<'_>,
        talk: &mut Talk<'_>,
        role: &str,
        name: &str,
    ) -> Result<ImapFolder, DeliveryError> {
        if let Some(folder) = self.role_folder(mail, role).await? {
            return Ok(folder);
        }
        folder_changes::create(mail.db, mail.account_id, talk, None, name).await?;
        let created = self.role_folder(mail, role).await?;
        // Unter diesem Namen hat ihn der Abgleich erkannt; sonst weiß es der nächste.
        Ok(created.ok_or(ProviderError::Reset)?)
    }
}

/// Legt eine Mail in den Ordner, mit `received_at` (Sekunden seit 1970) als Zeit des Eingangs.
/// Vorher muss auf der Verbindung schon ein Ordner geöffnet sein.
pub(super) async fn append(
    talk: &mut Talk<'_>,
    folder: &ImapFolder,
    flags: &str,
    received_at: i64,
    content: Vec<u8>,
) -> Result<Reply, ProviderError> {
    let received = Timestamp::from_second(received_at)
        .unwrap_or_default()
        .strftime("\"%d-%b-%Y %H:%M:%S +0000\"");
    let append = Command::new("APPEND")
        .string(&folder.name)
        .raw(flags)
        .raw(&received.to_string())
        .literal(content);
    talk.ask(append).await.map_err(|e| match e {
        // Sonst ginge die ganze Mail immer wieder umsonst zum Server.
        ImapError::NotUnderstood(_) => ProviderError::Rejected(e.to_string()),
        e => moved_away(e),
    })
}

/// Gibt es den Ordner nicht mehr, hat ihn vielleicht ein anderes Programm umbenannt. Das
/// zeigt der nächste Abgleich der Ordner; bis dahin wartet die Mail.
pub(super) fn moved_away(error: ImapError) -> ProviderError {
    match error.into() {
        ProviderError::NotFound(_) => ProviderError::Reset,
        other => other,
    }
}
