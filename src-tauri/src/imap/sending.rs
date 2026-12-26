//! Eigene Mails senden und als Kopie in „Gesendet“ ablegen.
//!
//! Eine Mail darf weder verloren gehen noch doppelt ankommen. Deshalb steht jeder Schritt an
//! ihrem Eintrag der Outbox, bevor der nächste beginnt:
//!
//! 1. Daylane übergibt die Mail dem Mailserver bis auf ihr Ende. Bricht es bis dahin ab,
//!    ist nichts geschehen, und der nächste Versuch beginnt von vorn.
//! 2. `send_attempted`: Gleich kommt das Ende, ab da entscheidet der Server. Geht seine
//!    Antwort verloren, kann nur noch der Ordner „Gesendet“ zeigen, dass die Mail hinausging.
//!    Steht sie nicht darin, bleibt es offen ([`DeliveryError::Unclear`]).
//! 3. `accepted`: Der Server hat sie angenommen. Ab jetzt fehlt nur noch die Kopie, und nur
//!    die wird wiederholt.

use jiff::Timestamp;

use super::compose::{ReadyMail, outgoing_id};
use super::line::Talk;
use super::messages::{self, Purpose};
use super::{Command, ImapError, ImapMailbox, Server, fetch, folder_changes};
use crate::auth::AuthError;
use crate::civil::now_seconds;
use crate::db::{self, ImapFolder, SENT_ITEMS, SentCopy};
use crate::provider::{DeliveryError, OutgoingMail, ProviderError};
use crate::smtp::{self, SmtpError};
use crate::sync::outbox::{Retry, classify};
use crate::texts;

impl ImapMailbox {
    pub(super) async fn deliver(&self, mail: &OutgoingMail<'_>) -> Result<(), DeliveryError> {
        if mail.entry.accepted {
            return self.file_copy(mail).await;
        }
        if mail.entry.send_attempted {
            return match self.is_in_sent(mail).await {
                Ok(true) => Ok(()),
                Ok(false) => Err(DeliveryError::Unclear),
                // Wer jetzt nicht nachsehen kann, sieht später nach. Geht es nie, bleibt es
                // offen; „fehlgeschlagen“ hieße, dass die Mail nicht hinausging.
                Err(DeliveryError::Provider(e)) if matches!(classify(&e), Retry::Never) => {
                    Err(DeliveryError::Unclear)
                }
                Err(e) => Err(e),
            };
        }
        self.submit(mail).await?;
        self.file_copy(mail).await
    }

    /// Übergibt die Mail dem Server zum Senden. Danach ist sie unterwegs.
    async fn submit(&self, mail: &OutgoingMail<'_>) -> Result<(), DeliveryError> {
        let OutgoingMail {
            db,
            account_id,
            entry,
        } = *mail;
        let access = self.access();
        let Some(outgoing) = &access.outgoing else {
            let reason = texts::smtp::no_server();
            return Err(ProviderError::Rejected(reason.to_owned()).into());
        };
        let sent_at = now_seconds();
        let ready = self.compose(mail, sent_at).await?;
        let password = access.password().await.map_err(ProviderError::Auth)?;

        let connection = smtp::sign_in(&access.connector, outgoing, &password);
        let mut connection = connection.await.map_err(refused)?;
        let ReadyMail {
            sender,
            recipients,
            content,
            ..
        } = &ready;
        connection
            .begin(sender, recipients, content)
            .await
            .map_err(refused)?;
        connection.transfer(content).await.map_err(refused)?;

        let copy = (!files_itself(&outgoing.server)).then(|| SentCopy {
            sent_at,
            content: ready.own_copy(),
        });
        db::begin_delivery(db, account_id, &entry.id, copy.as_ref()).await?;
        match connection.finish(content).await {
            Ok(()) => Ok(db::accept_outbox(db, account_id, &entry.id).await?),
            Err(e) if e.is_refusal() => {
                db::set_outbox_send_attempted(db, account_id, &entry.id, false).await?;
                Err(refused(e))
            }
            // Vielleicht hat der Server die Mail angenommen; der nächste Versuch sieht nach.
            Err(e) => Err(ProviderError::Network(e.to_string()).into()),
        }
    }

    /// Legt die Kopie in „Gesendet“, sofern sie dort nicht schon liegt.
    async fn file_copy(&self, mail: &OutgoingMail<'_>) -> Result<(), DeliveryError> {
        let copy = db::sent_copy(mail.db, mail.account_id, &mail.entry.id).await?;
        let Some(SentCopy { sent_at, content }) = copy else {
            return Ok(());
        };
        let id = own_id(mail).await?;
        let mut talk = self.talk().await;
        let folder = match self.sent_folder(mail).await? {
            Some(folder) => folder,
            None => self.create_sent_folder(mail, &mut talk).await?,
        };
        // Ein früherer Versuch kam vielleicht an, oder der Server legt selbst eine Kopie ab.
        if holds(&mut talk, &folder, &id).await? {
            return Ok(());
        }
        let received = Timestamp::from_second(sent_at)
            .unwrap_or_default()
            .strftime("\"%d-%b-%Y %H:%M:%S +0000\"");
        let append = Command::new("APPEND")
            .string(&folder.name)
            .raw("(\\Seen)")
            .raw(&received.to_string())
            .literal(content);
        match talk.ask(append).await {
            Ok(_) => Ok(()),
            // Sonst ginge die ganze Mail immer wieder umsonst zum Server.
            Err(e @ ImapError::NotUnderstood(_)) => {
                Err(ProviderError::Rejected(e.to_string()).into())
            }
            Err(e) => Err(moved_away(e).into()),
        }
    }

    async fn is_in_sent(&self, mail: &OutgoingMail<'_>) -> Result<bool, DeliveryError> {
        let id = own_id(mail).await?;
        let mut talk = self.talk().await;
        match self.sent_folder(mail).await? {
            Some(folder) => Ok(holds(&mut talk, &folder, &id).await?),
            None => Ok(false),
        }
    }

    async fn sent_folder(
        &self,
        mail: &OutgoingMail<'_>,
    ) -> Result<Option<ImapFolder>, DeliveryError> {
        let folders = db::imap_folders(mail.db, mail.account_id).await?;
        if folders.is_empty() {
            // Vor dem ersten Abgleich ist noch keiner bekannt.
            return Err(ProviderError::Reset.into());
        }
        let is_sent = |folder: &ImapFolder| folder.role.as_deref() == Some(SENT_ITEMS);
        Ok(folders.into_iter().find(is_sent))
    }

    async fn create_sent_folder(
        &self,
        mail: &OutgoingMail<'_>,
        talk: &mut Talk<'_>,
    ) -> Result<ImapFolder, DeliveryError> {
        let name = texts::folders::sent_items();
        folder_changes::create(mail.db, mail.account_id, talk, None, name).await?;
        let created = self.sent_folder(mail).await?;
        // Unter diesem Namen hat ihn der Abgleich erkannt; sonst weiß es der nächste.
        Ok(created.ok_or(ProviderError::Reset)?)
    }
}

/// Gmail legt alles, was über seinen Server hinausgeht, selbst in „Gesendet“; eine eigene
/// Kopie stünde dort doppelt.
fn files_itself(server: &Server) -> bool {
    matches!(server.host(), "smtp.gmail.com" | "smtp.googlemail.com")
}

async fn own_id(mail: &OutgoingMail<'_>) -> Result<String, DeliveryError> {
    let account = db::get_account(mail.db, mail.account_id)
        .await?
        .ok_or(ProviderError::Auth(AuthError::ReauthRequired))?;
    Ok(outgoing_id(&account, mail.entry)?)
}

/// Ob im Ordner eine Mail mit dieser Message-ID liegt.
async fn holds(talk: &mut Talk<'_>, folder: &ImapFolder, id: &str) -> Result<bool, ProviderError> {
    let opened = messages::open(talk, &folder.name, Purpose::Read);
    opened.await.map_err(moved_away)?;
    let command = Command::new("UID SEARCH")
        .raw("HEADER Message-ID")
        .string(id);
    let found = fetch::search_with(talk, command).await?;
    Ok(found.is_some_and(|uids| !uids.is_empty()))
}

/// Gibt es den Ordner nicht mehr, hat ihn vielleicht ein anderes Programm umbenannt. Das
/// zeigt der nächste Abgleich der Ordner; bis dahin wartet die Kopie.
fn moved_away(error: ImapError) -> ProviderError {
    match error.into() {
        ProviderError::NotFound(_) => ProviderError::Reset,
        other => other,
    }
}

fn refused(error: SmtpError) -> DeliveryError {
    ProviderError::from(error).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_gmail_files_mails_itself() {
        for (host, expected) in [
            ("smtp.gmail.com", true),
            ("SMTP.googlemail.com", true),
            ("smtp.example.org", false),
            ("gmail.com.example.org", false),
        ] {
            let server = Server::new(host, 465).unwrap();
            assert_eq!(files_itself(&server), expected, "{host}");
        }
    }
}
