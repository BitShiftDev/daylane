//! Mails verschieben und löschen. Der Ordner, in dem sie liegen, ist dabei mit
//! [`Purpose::Change`] geöffnet.

use super::fetch;
use super::line::Talk;
use super::messages::{self, Purpose};
use super::proto::rfc4315::UidSetMember;
use super::proto::{Response, ResponseCode};
use super::{Command, ImapError, Reply};
use crate::texts;

/// Unter welcher Nummer eine Mail im Zielordner liegt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Number {
    /// UIDVALIDITY des Zielordners
    pub validity: u32,
    pub uid: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Transfer {
    Move,
    /// Für Server, die nicht verschieben können (RFC 6851); danach folgt [`remove`].
    Copy,
}

/// Verschiebt oder kopiert eine Mail in den Ordner `name`. Ihre neue Nummer nennt nur ein
/// Server mit UIDPLUS (RFC 4315). Fehlt sie, kann es auch sein, dass es die Mail nicht gibt:
/// Der Server meldet dann trotzdem Erfolg.
pub(super) async fn transfer(
    talk: &mut Talk<'_>,
    transfer: Transfer,
    uid: u32,
    name: &str,
) -> Result<Option<Number>, ImapError> {
    let command = match transfer {
        Transfer::Move => "UID MOVE",
        Transfer::Copy => "UID COPY",
    };
    let command = Command::new(command).raw(&uid.to_string()).string(name);
    Ok(number(&talk.ask(command).await?))
}

fn number(reply: &Reply) -> Option<Number> {
    // Beim Verschieben steht die Angabe in einer eigenen Antwort, beim Kopieren am Ende.
    let codes = reply
        .responses
        .iter()
        .filter_map(|response| match response {
            Response::Data { outcome, .. } => outcome.code.as_ref(),
            _ => None,
        });
    codes.chain(&reply.code).find_map(|code| match code {
        ResponseCode::CopyUid(validity, _, to) => first(*validity, to),
        _ => None,
    })
}

/// Unter welcher Nummer die Mail liegt, die gerade in den Ordner kam; sagt nur ein Server
/// mit UIDPLUS.
pub(super) fn appended(reply: &Reply) -> Option<Number> {
    match reply.code.as_ref()? {
        ResponseCode::AppendUid(validity, uids) => first(*validity, uids),
        _ => None,
    }
}

fn first(validity: u32, uids: &[UidSetMember]) -> Option<Number> {
    let uid = match uids.first()? {
        UidSetMember::Uid(uid) => *uid,
        UidSetMember::UidRange(range) => *range.start(),
    };
    Some(Number { validity, uid })
}

/// Löscht eine Mail endgültig aus dem Ordner `name` mit der Nummerierung `validity`.
///
/// Ohne UIDPLUS bleibt sie zum Löschen vorgemerkt liegen, bis ein anderes Programm oder
/// der Server aufräumt: Das allgemeine `EXPUNGE` träfe auch Mails, die jemand anders
/// vorgemerkt hat.
pub(super) async fn remove(
    talk: &mut Talk<'_>,
    name: &str,
    validity: u32,
    uid: u32,
) -> Result<(), ImapError> {
    match remove_once(talk, uid).await {
        // Gleich noch einmal, sonst bliebe nach dem Kopieren die Mail in beiden Ordnern.
        Err(ImapError::Closed(reason)) => {
            let opened = messages::open(talk, name, Purpose::Change).await?;
            if opened.validity != validity {
                return Err(ImapError::Closed(reason));
            }
            remove_once(talk, uid).await
        }
        result => result,
    }
}

async fn remove_once(talk: &mut Talk<'_>, uid: u32) -> Result<(), ImapError> {
    if fetch::set_flag(talk, uid, "\\Deleted", true)
        .await?
        .is_some()
    {
        // Erfolg gemeldet, aber nicht vorgemerkt.
        return Err(ImapError::Unexpected(texts::imap::not_deleted().to_owned()));
    }
    if talk.offers("UIDPLUS") || talk.offers("IMAP4REV2") {
        talk.ask(Command::new("UID EXPUNGE").raw(&uid.to_string()))
            .await?;
    }
    Ok(())
}
