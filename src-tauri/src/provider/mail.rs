//! Mail: Ordner, Mails, Anhänge, Entwürfe und Senden.

use std::future::Future;

use super::ProviderError;
use crate::model::{
    ComposeKind, DraftContent, FileInfo, MailFolder, Message, MessageBody, MessageFlags, Page,
    RemoteAttachment, RemoteDraft, RemoteDraftContent, UploadProgress,
};

/// Zugang zu einem Postfach.
///
/// `cursor` der Delta-Abgleiche ist beim ersten Lauf `None`, danach unverändert
/// der `Next`-Wert der vorigen Seite bzw. des vorigen Laufs. Der Aufrufer
/// interpretiert ihn nicht.
pub trait MailProvider: Sync {
    /// Ob sich das Postfach lesen lässt; sonst `NoAccess`.
    fn check_access(&self) -> impl Future<Output = Result<(), ProviderError>> + Send;

    fn mail_folders_delta(
        &self,
        cursor: Option<&str>,
    ) -> impl Future<Output = Result<Page<MailFolder>, ProviderError>> + Send;

    fn messages_delta(
        &self,
        folder_id: &str,
        cursor: Option<&str>,
    ) -> impl Future<Output = Result<Page<Message>, ProviderError>> + Send;

    /// ID eines Standardordners wie `inbox` oder `sentitems`; `None`, wenn es
    /// ihn im Postfach nicht gibt (z. B. kein Archiv).
    fn well_known_folder_id(
        &self,
        name: &str,
    ) -> impl Future<Output = Result<Option<String>, ProviderError>> + Send;

    /// Text einer Mail; `None`, wenn es die Mail beim Anbieter nicht mehr gibt.
    fn message_body(
        &self,
        message_id: &str,
    ) -> impl Future<Output = Result<Option<MessageBody>, ProviderError>> + Send;

    /// Legt einen Entwurf an: neu oder als Antwort bzw. Weiterleitung zu
    /// `source_id`. Bei Antworten setzt der Anbieter Betreff, Empfänger und Zitat.
    /// `marker` kennzeichnet neue Entwürfe, damit `find_by_marker` sie nach
    /// einem Abbruch wiederfindet. Gibt die ID des Entwurfs zurück.
    fn create_draft(
        &self,
        kind: ComposeKind,
        source_id: Option<&str>,
        marker: &str,
    ) -> impl Future<Output = Result<String, ProviderError>> + Send;

    /// Entwürfe und verschickte Mails mit der Markierung `marker`.
    fn find_by_marker(
        &self,
        marker: &str,
    ) -> impl Future<Output = Result<Vec<RemoteDraft>, ProviderError>> + Send;

    /// Setzt Betreff, Empfänger, Text und Markierung eines Entwurfs. Dasselbe
    /// zweimal zu schicken ergibt denselben Entwurf. `false`, wenn es den
    /// Entwurf nicht mehr gibt.
    fn update_draft(
        &self,
        draft_id: &str,
        content: &DraftContent,
        marker: &str,
    ) -> impl Future<Output = Result<bool, ProviderError>> + Send;

    /// Verschickt einen Entwurf. `false`, wenn es den Entwurf nicht (mehr) gibt.
    fn send_draft(
        &self,
        draft_id: &str,
    ) -> impl Future<Output = Result<bool, ProviderError>> + Send;

    /// Löscht eine Mail oder einen Entwurf; fehlt sie schon, ist das kein Fehler.
    fn delete_message(
        &self,
        message_id: &str,
    ) -> impl Future<Output = Result<(), ProviderError>> + Send;

    /// Eine Mail samt dem Ordner, in dem sie liegt. `None`, wenn es sie nicht
    /// mehr gibt.
    fn get_message(
        &self,
        message_id: &str,
    ) -> impl Future<Output = Result<Option<Message>, ProviderError>> + Send;

    /// Setzt „gelesen“ bzw. die Kennzeichnung einer Mail und gibt sie danach
    /// samt Ordner zurück. `None`, wenn es die Mail nicht mehr gibt.
    fn update_message(
        &self,
        message_id: &str,
        flags: &MessageFlags,
    ) -> impl Future<Output = Result<Option<Message>, ProviderError>> + Send;

    /// Verschiebt eine Mail in den Ordner `destination_id` und gibt sie dort
    /// zurück; ihre ID kann sich dabei ändern. `None`, wenn der Anbieter die
    /// Mail oder den Zielordner nicht (mehr) kennt.
    fn move_message(
        &self,
        message_id: &str,
        destination_id: &str,
    ) -> impl Future<Output = Result<Option<Message>, ProviderError>> + Send;

    /// Legt einen Mailordner an, unter `parent_id` oder ohne auf oberster
    /// Ebene, und gibt ihn zurück. `None`, wenn es den Elternordner nicht
    /// mehr gibt. Gleichnamige Geschwister lehnt der Anbieter mit `Conflict` ab.
    fn create_mail_folder(
        &self,
        parent_id: Option<&str>,
        name: &str,
    ) -> impl Future<Output = Result<Option<MailFolder>, ProviderError>> + Send;

    /// Benennt einen Mailordner um und gibt ihn zurück. `None`, wenn es ihn
    /// nicht mehr gibt.
    fn rename_mail_folder(
        &self,
        folder_id: &str,
        name: &str,
    ) -> impl Future<Output = Result<Option<MailFolder>, ProviderError>> + Send;

    /// Verschiebt einen Mailordner samt Inhalt; seine ID bleibt. `destination_id`
    /// darf auch ein Standardname wie `msgfolderroot` sein. `None`, wenn es
    /// einen der beiden nicht mehr gibt.
    fn move_mail_folder(
        &self,
        folder_id: &str,
        destination_id: &str,
    ) -> impl Future<Output = Result<Option<MailFolder>, ProviderError>> + Send;

    /// Löscht einen Mailordner samt Inhalt; fehlt er schon, ist das kein Fehler.
    fn delete_mail_folder(
        &self,
        folder_id: &str,
    ) -> impl Future<Output = Result<(), ProviderError>> + Send;

    /// Betreff, Empfänger und Text eines Entwurfs, etwa um einen in Outlook
    /// angefangenen weiterzubearbeiten. `None`, wenn es ihn nicht mehr gibt.
    fn draft_content(
        &self,
        message_id: &str,
    ) -> impl Future<Output = Result<Option<RemoteDraftContent>, ProviderError>> + Send;

    /// Anhänge einer Mail ohne Inhalt. `None`, wenn es die Mail nicht mehr gibt.
    fn list_attachments(
        &self,
        message_id: &str,
    ) -> impl Future<Output = Result<Option<Vec<RemoteAttachment>>, ProviderError>> + Send;

    /// Inhalt eines Anhangs; bei angehängten Mails im MIME-Format.
    /// `None`, wenn es Mail oder Anhang nicht mehr gibt.
    fn attachment_content(
        &self,
        message_id: &str,
        attachment_id: &str,
    ) -> impl Future<Output = Result<Option<Vec<u8>>, ProviderError>> + Send;

    /// Hängt eine kleine Datei (unter `SMALL_ATTACHMENT_LIMIT`) in einem Aufruf
    /// an einen Entwurf. Gibt die ID des Anhangs zurück; `None`, wenn es den
    /// Entwurf nicht mehr gibt.
    fn add_attachment(
        &self,
        draft_id: &str,
        file: FileInfo<'_>,
        content: &[u8],
    ) -> impl Future<Output = Result<Option<String>, ProviderError>> + Send;

    /// Beginnt den Upload einer großen Datei in Teilen und gibt die Adresse
    /// für die Teile zurück; `None`, wenn es den Entwurf nicht mehr gibt.
    fn create_upload_session(
        &self,
        draft_id: &str,
        file: FileInfo<'_>,
        size: u64,
    ) -> impl Future<Output = Result<Option<String>, ProviderError>> + Send;

    /// Schickt den Teil ab `offset` an die Adresse aus `create_upload_session`.
    fn upload_chunk(
        &self,
        upload_url: &str,
        offset: u64,
        total: u64,
        chunk: &[u8],
    ) -> impl Future<Output = Result<UploadProgress, ProviderError>> + Send;

    /// Entfernt einen Anhang von einem Entwurf; fehlt er schon, ist das kein Fehler.
    fn delete_attachment(
        &self,
        draft_id: &str,
        attachment_id: &str,
    ) -> impl Future<Output = Result<(), ProviderError>> + Send;

    /// Sucht im ganzen Postfach. Die Mails tragen den Ordner, in dem sie liegen.
    fn search_messages(
        &self,
        query: &str,
    ) -> impl Future<Output = Result<Vec<Message>, ProviderError>> + Send;
}
