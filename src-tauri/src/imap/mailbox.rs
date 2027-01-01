//! Ein Postfach über IMAP als [`MailProvider`]. Gesendet wird in [`super::sending`],
//! um Entwürfe kümmert sich [`super::drafts`].

use std::collections::HashSet;
use std::sync::{Arc, Mutex, MutexGuard};

use super::changes::{self, Number, Transfer};
use super::content::Mail;
use super::folders::{self, stored};
use super::line::{Access, Line, Talk};
use super::messages::{self, Opened, Purpose, Trace};
use super::{fetch, folder_changes, search};
use crate::db::{self, Db, ImapFolder, ImapLocation, OutboxEntry};
use crate::model::{
    MailFolder, Message, MessageBody, MessageFlags, Page, RemoteAttachment, RemoteDraftContent,
};
use crate::provider::{DeliveryError, Halt, MailProvider, OutgoingMail, ProviderError, SearchHits};
use crate::texts;

/// Ab so vielen Bytes am Tag lädt Daylane von Gmail vorab keine älteren Texte mehr. Google
/// erlaubt über IMAP 2.500 MB am Tag und sperrt den Zugang sonst eine Weile, auch für andere
/// Programme. Höchstens zweimal passt diese Menge in 24 Stunden.
const GMAIL_DAILY_SHARE: u64 = 1_000_000_000;

/// Kopien teilen sich die Verbindung zum Server. Wo eine Mail oder ein Ordner liegt, liest
/// jeder Aufruf erst, wenn er sie hat: Der davor kann es geändert haben.
#[derive(Clone)]
pub struct ImapMailbox {
    db: Db,
    account_id: String,
    line: Line,
    /// Mails und Zielordner, bei denen das Verschieben durch Kopieren begann und nicht
    /// zu Ende kam. Dann liegt die Kopie vielleicht schon da.
    copying: Arc<Mutex<HashSet<(String, String)>>>,
}

/// Eine Mail in dem Ordner, der gerade geöffnet ist.
pub(super) struct Place {
    pub folder: ImapFolder,
    pub uid: u32,
    match_key: i64,
}

impl ImapMailbox {
    /// Verbunden wird erst beim ersten Abruf.
    pub fn new(db: Db, access: Access) -> Self {
        Self {
            db,
            account_id: access.account_id.clone(),
            line: Line::new(access),
            copying: Arc::default(),
        }
    }

    pub(super) fn access(&self) -> &Access {
        self.line.access()
    }

    /// Dasselbe Postfach mit einer neuen Verbindung, etwa nach einem neuen Passwort.
    pub(super) fn with_access(&self, access: Access) -> Self {
        Self {
            line: Line::new(access),
            ..self.clone()
        }
    }

    /// Die Datenbank und das Konto darin.
    pub(super) fn stored_in(&self) -> (&Db, &str) {
        (&self.db, &self.account_id)
    }

    pub(super) async fn talk(&self) -> Talk<'_> {
        self.line.talk().await
    }

    async fn folder(&self, folder_id: &str) -> Result<Option<ImapFolder>, ProviderError> {
        db::imap_folder(&self.db, &self.account_id, folder_id)
            .await
            .map_err(stored)
    }

    /// Öffnet den Ordner, in dem die Mail liegt, und nennt ihre Nummer darin. `None`,
    /// wenn es die Mail nicht mehr gibt.
    pub(super) async fn locate(
        &self,
        talk: &mut Talk<'_>,
        message_id: &str,
        purpose: Purpose,
    ) -> Result<Option<Place>, ProviderError> {
        let location = db::imap_location(&self.db, &self.account_id, message_id)
            .await
            .map_err(stored)?;
        let Some(ImapLocation {
            mut folder,
            uid,
            match_key,
        }) = location
        else {
            return Ok(None);
        };
        let opened = match messages::open(talk, &folder.name, purpose).await {
            Ok(opened) => opened,
            Err(e) => {
                return Err(match e.into() {
                    // Vielleicht hat ihn ein anderes Programm umbenannt oder gelöscht. Das
                    // zeigt der nächste Abgleich der Ordner; bis dahin ist nichts entschieden.
                    ProviderError::NotFound(_)
                    | ProviderError::Rejected(_)
                    | ProviderError::Declined(_) => ProviderError::Reset,
                    other => other,
                });
            }
        };
        if purpose == Purpose::Change && opened.is_read_only {
            let reason = texts::imap::read_only_folder();
            return Err(ProviderError::Forbidden(reason.to_owned()));
        }
        let uid = match uid {
            Some(uid) if folder.uid_validity == Some(opened.validity) => uid,
            _ => match self.trace(talk, &folder, &opened, match_key).await? {
                Trace::Found(uid) => {
                    self.place(message_id, &folder.id, Some(uid)).await?;
                    uid
                }
                Trace::Gone => return Ok(None),
                Trace::Unclear => return Err(ProviderError::Reset),
            },
        };
        folder.uid_validity = Some(opened.validity);
        Ok(Some(Place {
            folder,
            uid,
            match_key,
        }))
    }

    /// Sucht eine Mail ohne bekannte Nummer im Ordner, der gerade geöffnet ist.
    pub(super) async fn trace(
        &self,
        talk: &mut Talk<'_>,
        folder: &ImapFolder,
        opened: &Opened,
        match_key: i64,
    ) -> Result<Trace, ProviderError> {
        self.use_numbers(folder, opened.validity).await?;
        messages::trace(
            &self.db,
            &self.account_id,
            &folder.id,
            talk,
            opened,
            match_key,
        )
        .await
    }

    /// Ab jetzt gelten im Ordner die Nummern zu `validity`, ältere nicht mehr.
    pub(super) async fn use_numbers(
        &self,
        folder: &ImapFolder,
        validity: u32,
    ) -> Result<(), ProviderError> {
        if folder.uid_validity == Some(validity) {
            return Ok(());
        }
        db::renumber_imap_folder(&self.db, &self.account_id, &folder.id, validity)
            .await
            .map_err(stored)
    }

    async fn place(
        &self,
        message_id: &str,
        folder_id: &str,
        uid: Option<u32>,
    ) -> Result<(), ProviderError> {
        db::place_imap_message(&self.db, &self.account_id, message_id, folder_id, uid, None)
            .await
            .map_err(stored)
    }

    /// Öffnet `folder` und sucht dort nach der Mail.
    async fn trace_in(
        &self,
        talk: &mut Talk<'_>,
        folder: &ImapFolder,
        match_key: i64,
    ) -> Result<(Trace, u32), ProviderError> {
        let opened = messages::open(talk, &folder.name, Purpose::Read).await?;
        let trace = self.trace(talk, folder, &opened, match_key).await?;
        Ok((trace, opened.validity))
    }

    /// Verschiebt durch Kopieren und Löschen. `None`, wenn es die Mail im Ordner nicht mehr
    /// gibt oder der Server ihre neue Nummer nicht nennt.
    async fn copy(
        &self,
        talk: &mut Talk<'_>,
        message_id: &str,
        from: &Place,
        to: &ImapFolder,
    ) -> Result<Option<Number>, ProviderError> {
        if fetch::flags(talk, from.uid).await?.is_none() {
            return Ok(None);
        }
        let attempt = (message_id.to_owned(), to.id.clone());
        let is_first = self.copying().insert(attempt.clone());
        let mut copied = None;
        if !is_first {
            if let (Trace::Found(uid), validity) = self.trace_in(talk, to, from.match_key).await? {
                copied = Some(Number { validity, uid });
            }
            messages::open(talk, &from.folder.name, Purpose::Change).await?;
        }
        let number = match copied {
            Some(number) => Some(number),
            None => changes::transfer(talk, Transfer::Copy, from.uid, &to.name).await?,
        };
        let validity = from.folder.uid_validity.unwrap_or_default();
        changes::remove(talk, &from.folder.name, validity, from.uid).await?;
        self.copying().remove(&attempt);
        Ok(number)
    }

    /// Löscht eine Mail endgültig. Sie liegt in `folder`, und der ist zum Ändern geöffnet;
    /// danach kann es ein anderer sein.
    ///
    /// Gmail nimmt eine gelöschte Mail sonst nur aus dem Ordner und behält sie unter „Alle
    /// Nachrichten“. Ganz weg ist sie dort erst, wenn sie aus dem Papierkorb gelöscht wird.
    pub(super) async fn erase(
        &self,
        talk: &mut Talk<'_>,
        folder: &ImapFolder,
        uid: u32,
    ) -> Result<(), ProviderError> {
        let is_final = matches!(folder.role.as_deref(), Some("deleteditems" | "junkemail"));
        if !is_final
            && folders::is_gmail(talk)
            && let Some(trash) = self.trash().await?
        {
            let moved = changes::transfer(talk, Transfer::Move, uid, &trash.name).await?;
            // Ohne neue Nummer gab es die Mail nicht mehr.
            let Some(number) = moved else {
                return Ok(());
            };
            let opened = messages::open(talk, &trash.name, Purpose::Change).await?;
            if opened.validity == number.validity {
                changes::remove(talk, &trash.name, number.validity, number.uid).await?;
            }
            return Ok(());
        }
        let validity = folder.uid_validity.unwrap_or_default();
        Ok(changes::remove(talk, &folder.name, validity, uid).await?)
    }

    async fn trash(&self) -> Result<Option<ImapFolder>, ProviderError> {
        let folders = db::imap_folders(&self.db, &self.account_id);
        let mut folders = folders.await.map_err(stored)?.into_iter();
        Ok(folders.find(|folder| folder.role.as_deref() == Some("deleteditems")))
    }

    fn copying(&self) -> MutexGuard<'_, HashSet<(String, String)>> {
        self.copying.lock().expect("Sperre nicht vergiftet")
    }

    async fn message_at(
        &self,
        talk: &mut Talk<'_>,
        at: &Place,
    ) -> Result<Option<Message>, ProviderError> {
        messages::get(&self.db, &self.account_id, &at.folder, talk, at.uid).await
    }

    pub(super) async fn mail(
        &self,
        talk: &mut Talk<'_>,
        message_id: &str,
    ) -> Result<Option<Mail>, ProviderError> {
        match self.locate(talk, message_id, Purpose::Read).await? {
            Some(place) => Ok(Mail::find(talk, place.uid).await?),
            None => Ok(None),
        }
    }
}

impl MailProvider for ImapMailbox {
    async fn check_access(&self) -> Result<(), ProviderError> {
        let mut talk = self.line.talk().await;
        messages::open(&mut talk, folders::INBOX_NAME, Purpose::Read).await?;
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
        let folder = self
            .folder(folder_id)
            .await?
            .ok_or_else(|| ProviderError::NotFound(texts::folders::gone().to_owned()))?;
        messages::delta(&self.db, &self.account_id, &folder, &mut talk, cursor).await
    }

    async fn well_known_folder_id(&self, name: &str) -> Result<Option<String>, ProviderError> {
        db::imap_folder_with_role(&self.db, &self.account_id, name)
            .await
            .map_err(stored)
    }

    async fn has_room_for_older_texts(&self) -> bool {
        let talk = self.line.talk().await;
        !folders::is_gmail(&talk) || talk.received_today() < GMAIL_DAILY_SHARE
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
        match self.locate(&mut talk, message_id, Purpose::Read).await? {
            Some(at) => self.message_at(&mut talk, &at).await,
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

    // ---------- Mails ändern ----------

    // Was der Server zurückmeldet, sind nur Markierungen und Ordner; alles Übrige ändert
    // sich nicht und steht schon in der Datenbank.

    async fn update_message(
        &self,
        message_id: &str,
        flags: &MessageFlags,
    ) -> Result<Option<Message>, ProviderError> {
        let MessageFlags {
            is_read,
            flagged,
            categories,
        } = flags;
        if categories.is_some() {
            return Err(ProviderError::Unsupported);
        }
        let mut talk = self.line.talk().await;
        let place = self.locate(&mut talk, message_id, Purpose::Change).await?;
        let Some(at) = place else {
            return Ok(None);
        };
        let mut now = None;
        for (flag, wanted) in [("\\Seen", is_read), ("\\Flagged", flagged)] {
            let Some(is_set) = wanted else { continue };
            now = fetch::set_flag(&mut talk, at.uid, flag, *is_set).await?;
            if now.is_none() {
                return Ok(None);
            }
        }
        Ok(Some(Message {
            id: message_id.to_owned(),
            folder_id: at.folder.id,
            is_read: now.map(|flags| flags.is_read),
            flag_status: now.map(|flags| messages::flag_status(flags.is_flagged)),
            ..Message::default()
        }))
    }

    async fn move_message(
        &self,
        message_id: &str,
        destination_id: &str,
    ) -> Result<Option<Message>, ProviderError> {
        let mut talk = self.line.talk().await;
        let Some(to) = self.folder(destination_id).await? else {
            return Ok(None);
        };
        let place = self.locate(&mut talk, message_id, Purpose::Change).await?;
        let Some(from) = place else {
            return Ok(None);
        };
        if from.folder.id == to.id {
            return self.message_at(&mut talk, &from).await;
        }

        let moved = if talk.offers("MOVE") || talk.offers("IMAP4REV2") {
            changes::transfer(&mut talk, Transfer::Move, from.uid, &to.name)
                .await
                .map_err(ProviderError::from)
        } else {
            self.copy(&mut talk, message_id, &from, &to).await
        };
        let uid = match moved {
            Ok(Some(number)) => {
                self.use_numbers(&to, number.validity).await?;
                Some(number.uid)
            }
            // Der Server nennt die neue Nummer nicht, oder die Mail war nicht mehr da. Dann
            // kam sie vielleicht schon an, und nur die Antwort ging verloren.
            Ok(None) => match self.trace_in(&mut talk, &to, from.match_key).await? {
                (Trace::Found(uid), _) => Some(uid),
                (Trace::Unclear, _) => None,
                (Trace::Gone, _) => return Ok(None),
            },
            // Den Zielordner gibt es nicht mehr.
            Err(ProviderError::NotFound(_)) => return Ok(None),
            Err(e) => return Err(e),
        };
        self.place(message_id, &to.id, uid).await?;
        Ok(Some(Message {
            id: message_id.to_owned(),
            folder_id: to.id,
            ..Message::default()
        }))
    }

    async fn delete_message(&self, message_id: &str) -> Result<(), ProviderError> {
        let mut talk = self.line.talk().await;
        let place = self.locate(&mut talk, message_id, Purpose::Change).await?;
        if let Some(Place { folder, uid, .. }) = place {
            self.erase(&mut talk, &folder, uid).await?;
        }
        db::forget_imap_message(&self.db, &self.account_id, message_id)
            .await
            .map_err(stored)
    }

    async fn search_messages(&self, query: &str) -> Result<SearchHits, ProviderError> {
        let found = search::search(&self.db, &self.account_id, &self.line, query).await?;
        Ok(found.into())
    }

    // ---------- Ordner ändern ----------

    async fn create_mail_folder(
        &self,
        parent_id: Option<&str>,
        name: &str,
    ) -> Result<Option<MailFolder>, ProviderError> {
        let mut talk = self.line.talk().await;
        let parent = match parent_id {
            Some(id) => match self.folder(id).await? {
                Some(parent) => Some(parent),
                None => return Ok(None),
            },
            None => None,
        };
        folder_changes::create(&self.db, &self.account_id, &mut talk, parent.as_ref(), name).await
    }

    async fn rename_mail_folder(
        &self,
        folder_id: &str,
        name: &str,
    ) -> Result<Option<MailFolder>, ProviderError> {
        let mut talk = self.line.talk().await;
        let Some(folder) = self.folder(folder_id).await? else {
            return Ok(None);
        };
        folder_changes::rename(&self.db, &self.account_id, &mut talk, &folder, name).await
    }

    async fn move_mail_folder(
        &self,
        folder_id: &str,
        destination_id: &str,
    ) -> Result<Option<MailFolder>, ProviderError> {
        let mut talk = self.line.talk().await;
        let Some(folder) = self.folder(folder_id).await? else {
            return Ok(None);
        };
        let parent = match destination_id {
            folders::ROOT => None,
            id => match self.folder(id).await? {
                Some(parent) => Some(parent),
                None => return Ok(None),
            },
        };
        folder_changes::relocate(
            &self.db,
            &self.account_id,
            &mut talk,
            &folder,
            parent.as_ref(),
        )
        .await
    }

    async fn delete_mail_folder(&self, folder_id: &str) -> Result<(), ProviderError> {
        let mut talk = self.line.talk().await;
        let Some(folder) = self.folder(folder_id).await? else {
            return Ok(());
        };
        folder_changes::delete(&mut talk, &folder).await
    }

    async fn send_mail(&self, mail: &OutgoingMail<'_>) -> Result<(), DeliveryError> {
        self.deliver(mail).await
    }

    async fn save_draft(&self, mail: &OutgoingMail<'_>, _: &Halt) -> Result<(), DeliveryError> {
        self.store_draft(mail).await
    }

    async fn discard_draft(&self, mail: &OutgoingMail<'_>) -> Result<(), DeliveryError> {
        self.remove_draft(mail).await
    }

    fn draft_to_discard<'a>(&self, entry: &'a OutboxEntry) -> Option<&'a str> {
        entry.remote_draft_id.as_deref()
    }

    fn keeps_draft_files(&self) -> bool {
        false
    }

    async fn draft_content(
        &self,
        message_id: &str,
    ) -> Result<Option<RemoteDraftContent>, ProviderError> {
        self.read_draft(message_id).await
    }
}
