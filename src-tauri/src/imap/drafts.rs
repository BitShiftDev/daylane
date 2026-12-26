//! Entwürfe auf dem Mailserver speichern und von dort übernehmen.
//!
//! Dort lässt sich eine Mail nicht ändern. Jeder Stand eines Entwurfs kommt deshalb als neue
//! Mail in „Entwürfe“, und erst danach verschwindet die alte: Bricht es dazwischen ab, liegen
//! kurz zwei da, aber nie keiner. Für Daylane bleibt es dieselbe Mail mit derselben ID.
//!
//! `draft_attempt` steht am Eintrag der Outbox, bevor der neue Stand hinausgeht. Der nächste
//! Lauf sucht ihn dann zuerst, statt ihn ein zweites Mal abzulegen.
//!
//! Wer einen Entwurf aus einem anderen Programm fortsetzt, bekommt ihn ganz, mit Anhängen und
//! Verweisen: Der nächste Stand ersetzt die Mail, und was Daylane nicht kennt, ginge verloren.

use super::compose::draft_id;
use super::content::Mail;
use super::filing::{append, moved_away};
use super::header::{self, Header};
use super::line::Talk;
use super::messages::{self, Purpose, Trace};
use super::{ImapError, ImapMailbox, changes, fetch, source};
use crate::auth::AuthError;
use crate::civil::now_seconds;
use crate::db::{self, DRAFTS, ImapFolder};
use crate::model::{BodyType, DraftRest, Message, MessageBody, RemoteDraftContent};
use crate::provider::{DeliveryError, MailProvider, OutgoingMail, ProviderError};
use crate::sync::outbox::escape_html;
use crate::texts;

impl ImapMailbox {
    pub(super) async fn store_draft(&self, mail: &OutgoingMail<'_>) -> Result<(), DeliveryError> {
        let entry = mail.entry;
        let mut stored = entry.remote_draft_id.clone();
        if let Some(revision) = entry.draft_attempt
            && let Some(mut folder) = self.role_folder(mail, DRAFTS).await?
        {
            let key = version_key(mail, revision).await?;
            let mut talk = self.talk().await;
            match self.find_version(&mut talk, &mut folder, key).await? {
                Trace::Found(uid) => {
                    let version = Version { folder, uid, key };
                    stored = Some(self.replace(mail, &mut talk, stored, version).await?);
                    if revision == entry.revision {
                        return Ok(());
                    }
                }
                Trace::Gone => {}
                Trace::Unclear => return Err(ProviderError::Reset.into()),
            }
        }

        // Holt vielleicht die Bezugsmail und braucht dafür selbst die Verbindung.
        let now = now_seconds();
        let ready = self.compose_draft(mail, now).await?;
        let key = header::match_key(&ready.message_id);

        let mut talk = self.talk().await;
        let name = texts::folders::drafts();
        let folder = self.role_folder_or_new(mail, &mut talk, DRAFTS, name);
        let mut folder = folder.await?;
        self.open_drafts(&mut talk, &mut folder).await?;
        db::begin_draft(mail.db, mail.account_id, &entry.id, entry.revision).await?;
        let flags = "(\\Seen \\Draft)";
        let reply = append(&mut talk, &folder, flags, now, ready.own_copy()).await?;

        let found = match changes::appended(&reply) {
            Some(number) if folder.uid_validity == Some(number.validity) => {
                Trace::Found(number.uid)
            }
            _ => self.find_version(&mut talk, &mut folder, key).await?,
        };
        match found {
            Trace::Found(uid) => {
                let version = Version { folder, uid, key };
                self.replace(mail, &mut talk, stored, version).await?;
            }
            // Der Server nahm sie an, zeigt sie aber nicht unter ihrer Message-ID. Sie noch
            // einmal abzulegen ergäbe bei jedem Lauf eine weitere.
            Trace::Gone => {
                if let Some(id) = &stored {
                    self.remove_version(&mut talk, id, None).await?;
                }
                db::finish_draft(mail.db, mail.account_id, &entry.id, None).await?;
            }
            // Nach dem nächsten Abgleich des Ordners ist sie bekannt.
            Trace::Unclear => return Err(ProviderError::Reset.into()),
        }
        Ok(())
    }

    /// Den Entwurf `id`, um ihn fortzusetzen; `None`, wenn es ihn nicht mehr gibt.
    pub(super) async fn read_draft(
        &self,
        id: &str,
    ) -> Result<Option<RemoteDraftContent>, ProviderError> {
        let mut talk = self.talk().await;
        let Some(place) = self.locate(&mut talk, id, Purpose::Read).await? else {
            return Ok(None);
        };
        let uid = place.uid;
        let mut batch = fetch::fetch(&mut talk, &[uid], "(UID FLAGS BODY.PEEK[])").await?;
        let unreadable = || ImapError::Unexpected(texts::imap::unreadable_mail().to_owned());
        let Some(mut found) = batch.mails.remove(&uid) else {
            return match batch.has_unreadable {
                true => Err(unreadable().into()),
                false => Ok(None),
            };
        };
        let flags = found.flags.unwrap_or_default();
        if flags.is_deleted {
            return Ok(None);
        }
        let whole = found.contents.remove("").ok_or_else(unreadable)?;
        let mut header = Header::read(&whole);
        let answers = header::answers(&whole);
        let mail = Mail::of_whole(uid, whole)?;
        if mail.is_encrypted() {
            let reason = texts::mail::draft_encrypted();
            return Err(ProviderError::Rejected(reason.to_owned()));
        }
        let html = editable(&mail.body(&mut talk).await?);
        let files = source::files(&mut talk, &mail, &html, true).await?;

        let bcc = std::mem::take(&mut header.bcc);
        let mut message = Message::default();
        header.fill(&mut message);
        Ok(Some(RemoteDraftContent {
            subject: message.subject,
            to: message.to_recipients.unwrap_or_default(),
            cc: message.cc_recipients.unwrap_or_default(),
            bcc,
            body: MessageBody {
                content_type: BodyType::Html,
                content: html,
            },
            is_draft: flags.is_draft || place.folder.role.as_deref() == Some(DRAFTS),
            rest: Some(DraftRest { files, answers }),
        }))
    }

    /// Entfernt den Entwurf vom Server, auch einen Stand, von dem noch offen ist, ob er dort
    /// ankam.
    pub(super) async fn remove_draft(&self, mail: &OutgoingMail<'_>) -> Result<(), DeliveryError> {
        let entry = mail.entry;
        if let Some(id) = &entry.remote_draft_id {
            self.delete_message(id).await?;
            db::delete_message(mail.db, mail.account_id, id).await?;
        }
        if let Some(revision) = entry.draft_attempt
            && let Some(mut folder) = self.role_folder(mail, DRAFTS).await?
        {
            let key = version_key(mail, revision).await?;
            let mut talk = self.talk().await;
            if let Trace::Found(uid) = self.find_version(&mut talk, &mut folder, key).await? {
                let opened = messages::open(&mut talk, &folder.name, Purpose::Change).await;
                let validity = opened.map_err(moved_away)?.validity;
                if folder.uid_validity != Some(validity) {
                    return Err(ProviderError::Reset.into());
                }
                let removed = changes::remove(&mut talk, &folder.name, validity, uid).await;
                removed.map_err(ProviderError::from)?;
            }
        }
        Ok(())
    }

    async fn open_drafts(
        &self,
        talk: &mut Talk<'_>,
        folder: &mut ImapFolder,
    ) -> Result<messages::Opened, ProviderError> {
        let opened = messages::open(talk, &folder.name, Purpose::Read)
            .await
            .map_err(moved_away)?;
        self.use_numbers(folder, opened.validity).await?;
        folder.uid_validity = Some(opened.validity);
        Ok(opened)
    }

    /// Sucht in „Entwürfe“ den Stand mit diesem Schlüssel.
    async fn find_version(
        &self,
        talk: &mut Talk<'_>,
        folder: &mut ImapFolder,
        key: i64,
    ) -> Result<Trace, DeliveryError> {
        let (db, account_id) = self.stored_in();
        let opened = self.open_drafts(talk, folder).await?;
        // Vielleicht hat ihn der Abgleich inzwischen gesehen, für eine neue Mail gehalten …
        if let Some(uid) = db::imap_message_with_key(db, account_id, &folder.id, key).await?
            && fetch::flags(talk, uid)
                .await
                .map_err(ProviderError::from)?
                .is_some()
        {
            return Ok(Trace::Found(uid));
        }
        // … und sonst ist er unter denen, die Daylane noch nicht kennt.
        Ok(self.trace(talk, folder, &opened, key).await?)
    }

    /// Ab jetzt ist `version` der Entwurf. Den bisherigen, `stored`, gibt es danach nicht
    /// mehr. Nennt die ID der Mail.
    async fn replace(
        &self,
        mail: &OutgoingMail<'_>,
        talk: &mut Talk<'_>,
        stored: Option<String>,
        version: Version,
    ) -> Result<String, DeliveryError> {
        let (db, account_id) = self.stored_in();
        let Version { folder, uid, key } = &version;
        if let Some(id) = &stored {
            self.remove_version(talk, id, Some(&version)).await?;
            let uid = Some(*uid);
            db::place_imap_message(db, account_id, id, &folder.id, uid, Some(*key)).await?;
        }
        let opened = messages::open(talk, &folder.name, Purpose::Read).await;
        let opened = opened.map_err(moved_away)?;
        let mut read = Vec::new();
        if folder.uid_validity == Some(opened.validity) {
            read = messages::read(db, account_id, folder, talk, &[*uid], true).await?;
        }
        // Schon wieder weg oder neu nummeriert: Der nächste Lauf sucht noch einmal.
        let message = read.pop().ok_or(ProviderError::Reset)?;
        db::finish_draft(db, account_id, &mail.entry.id, Some(&message)).await?;
        Ok(message.id)
    }

    /// Löscht die Mail `id` vom Server, falls es sie noch gibt und sie nicht selbst schon
    /// `kept` ist.
    async fn remove_version(
        &self,
        talk: &mut Talk<'_>,
        id: &str,
        kept: Option<&Version>,
    ) -> Result<(), ProviderError> {
        let Some(old) = self.locate(talk, id, Purpose::Change).await? else {
            return Ok(());
        };
        if kept.is_some_and(|kept| (&kept.folder.id, kept.uid) == (&old.folder.id, old.uid)) {
            return Ok(());
        }
        let validity = old.folder.uid_validity.unwrap_or_default();
        Ok(changes::remove(talk, &old.folder.name, validity, old.uid).await?)
    }
}

/// Ein Stand des Entwurfs auf dem Server.
struct Version {
    folder: ImapFolder,
    uid: u32,
    /// Woran die Mail wiederzuerkennen ist, siehe [`header::match_key`].
    key: i64,
}

/// Der Text für den Editor. Reiner Text behält seine Zeilen; als `<pre>` wäre er dort Code.
fn editable(body: &MessageBody) -> String {
    match body.content_type {
        BodyType::Html => source::without_charset(&body.content),
        BodyType::Text => {
            let lines: Vec<String> = body.content.trim_end().lines().map(escape_html).collect();
            match lines.is_empty() {
                true => String::new(),
                false => format!("<p>{}</p>", lines.join("<br>")),
            }
        }
    }
}

async fn version_key(mail: &OutgoingMail<'_>, revision: i64) -> Result<i64, DeliveryError> {
    let account = db::get_account(mail.db, mail.account_id)
        .await?
        .ok_or(ProviderError::Auth(AuthError::ReauthRequired))?;
    let id = draft_id(&account, mail.entry, revision)?;
    Ok(header::match_key(&id))
}
