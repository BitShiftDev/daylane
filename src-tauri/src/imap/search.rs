//! Suche auf dem Server. IMAP sucht nur in einem Ordner auf einmal, Daylane fragt sie
//! deshalb nacheinander.

use std::collections::HashSet;

use super::folders::stored;
use super::line::{Line, Talk};
use super::messages::{self, Purpose};
use super::{Command, ImapError, fetch};
use crate::db::{self, Db, INBOX, ImapFolder, SENT_ITEMS};
use crate::model::Message;
use crate::provider::ProviderError;

/// So viele Treffer liefert ein Ordner höchstens, die neuesten.
const HITS_PER_FOLDER: usize = 50;

/// Ein Ordner, in dem Daylane sucht.
struct Searched {
    folder: ImapFolder,
    /// Zeigt auch Mails, die schon in anderen Ordnern stehen.
    has_copies: bool,
}

/// Mails aus allen Ordnern, in denen jedes Wort von `query` vorkommt.
///
/// Nach jedem Ordner ist die Verbindung kurz frei, damit etwa eine Mail, die der Nutzer
/// inzwischen öffnet, nicht auf das Ende der Suche wartet.
pub(super) async fn search(
    db: &Db,
    account_id: &str,
    line: &Line,
    query: &str,
) -> Result<Vec<Message>, ProviderError> {
    let words = db::search_words(query);
    if words.is_empty() {
        return Ok(Vec::new());
    }
    let mut found: Vec<Message> = Vec::new();
    let mut known = HashSet::new();
    let mut has_answer = false;
    let mut refusal = None;
    for Searched { folder, has_copies } in searched(db, account_id).await? {
        let mut talk = line.talk().await;
        let mut hits = match hits(&mut talk, &folder, &words).await {
            Ok(hits) => hits,
            // Diesen Ordner gibt es nicht mehr, oder der Server durchsucht ihn nicht.
            Err(e @ (ImapError::Refused { .. } | ImapError::NotUnderstood(_))) => {
                refusal.get_or_insert(e);
                continue;
            }
            Err(e) => return Err(e.into()),
        };
        has_answer = true;
        if hits.uids.is_empty() {
            continue;
        }
        let mut mails = read(db, account_id, &folder, &mut talk, &mut hits, &mut known).await?;
        drop(talk);
        if has_copies {
            drop_copies(db, account_id, &folder, &found, &mut mails).await?;
        }
        found.append(&mut mails);
    }
    match refusal {
        Some(e) if !has_answer => Err(e.into()),
        _ => refresh(db, account_id, found, &known).await,
    }
}

/// Die Suche dauert Sekunden, und nach jedem Ordner kann der Nutzer weiterarbeiten. Was es
/// von `known` nicht mehr gibt, ist deshalb kein Treffer mehr, und der Rest steht da, wo er
/// inzwischen liegt.
async fn refresh(
    db: &Db,
    account_id: &str,
    found: Vec<Message>,
    known: &HashSet<String>,
) -> Result<Vec<Message>, ProviderError> {
    let mut fresh = Vec::with_capacity(found.len());
    for mail in found {
        if known.contains(&mail.id) {
            let mail = db::get_message(db, account_id, &mail.id).await;
            fresh.extend(mail.map_err(stored)?);
        } else {
            fresh.push(mail);
        }
    }
    Ok(fresh)
}

/// Posteingang und Gesendet zuerst. „Markiert“ und „Wichtig“ bei Gmail enthalten nur, was
/// auch woanders liegt; „Alle Nachrichten“ dagegen auch Archiviertes und kommt zuletzt.
async fn searched(db: &Db, account_id: &str) -> Result<Vec<Searched>, ProviderError> {
    let names = db::imap_folders(db, account_id).await.map_err(stored)?;
    let entries = db::list_folder_entries(db, account_id)
        .await
        .map_err(stored)?;
    let mut searched: Vec<Searched> = entries
        .into_iter()
        .filter_map(|entry| {
            let has_copies = entry.folder.is_hidden == Some(true);
            let folder = names.iter().find(|n| n.id == entry.folder.id)?.clone();
            (!has_copies || folder.role.is_some()).then_some(Searched { folder, has_copies })
        })
        .collect();
    searched.sort_by_key(|s| {
        let rank = match s.folder.role.as_deref() {
            Some(INBOX) => 0,
            Some(SENT_ITEMS) => 1,
            _ => 2,
        };
        (s.has_copies, rank)
    });
    Ok(searched)
}

struct Hits {
    /// UIDVALIDITY des Ordners
    validity: u32,
    uids: Vec<u32>,
}

async fn hits(
    talk: &mut Talk<'_>,
    folder: &ImapFolder,
    words: &[String],
) -> Result<Hits, ImapError> {
    let opened = messages::open(talk, &folder.name, Purpose::Read).await?;
    let mut uids = fetch::search_with(talk, command(words))
        .await?
        .unwrap_or_default();
    uids.drain(..uids.len().saturating_sub(HITS_PER_FOLDER));
    Ok(Hits {
        validity: opened.validity,
        uids,
    })
}

/// Sucht dort, wo auch die lokale Suche sucht: Betreff, Absender, Empfänger und Text. Eine
/// Suche in allen Kopfzeilen (`TEXT`) fände „google“ in jeder Mail, die über Google kam.
/// Umlaute stehen in solchen Zeilen nicht, und jedes Wort damit kostet einen eigenen Weg
/// zum Server; deshalb steht es dann nur einmal da.
fn command(words: &[String]) -> Command {
    let mut command = Command::new("UID SEARCH");
    if !words.iter().all(|word| word.is_ascii()) {
        command = command.raw("CHARSET UTF-8");
    }
    command = command.raw("UNDELETED");
    for word in words {
        if word.is_ascii() {
            for field in ["OR SUBJECT", "OR FROM", "OR TO", "OR CC", "BODY"] {
                command = command.raw(field).string(word);
            }
        } else {
            command = command.raw("TEXT").string(word);
        }
    }
    command
}

/// Die Treffer aus dem geöffneten Ordner; vom Server kommen nur die, die Daylane noch
/// nicht kennt. Die IDs der übrigen kommen zu `known_ids`.
async fn read(
    db: &Db,
    account_id: &str,
    folder: &ImapFolder,
    talk: &mut Talk<'_>,
    hits: &mut Hits,
    known_ids: &mut HashSet<String>,
) -> Result<Vec<Message>, ProviderError> {
    // Seit die Suche begann, hat vielleicht schon der Abgleich gemerkt, dass der Server neu
    // nummeriert hat. Solange die Verbindung belegt ist, kommt er nicht dazwischen.
    let folder = db::imap_folder(db, account_id, &folder.id).await;
    let Some(folder) = &folder.map_err(stored)? else {
        return Ok(Vec::new());
    };
    if folder.uid_validity != Some(hits.validity) {
        db::renumber_imap_folder(db, account_id, &folder.id, hits.validity)
            .await
            .map_err(stored)?;
    }
    let known = db::known_imap_messages(db, account_id, &folder.id, Some(&hits.uids))
        .await
        .map_err(stored)?;
    let mut mails = Vec::with_capacity(hits.uids.len());
    for mail in known.values() {
        // Fehlt sie, ist sie lokal schon gelöscht und auf dem Server gleich auch.
        let mail = db::get_message(db, account_id, &mail.id).await;
        mails.extend(mail.map_err(stored)?);
    }
    known_ids.extend(mails.iter().map(|mail| mail.id.clone()));
    hits.uids.retain(|uid| !known.contains_key(uid));
    if !hits.uids.is_empty() {
        let new = messages::read(db, account_id, folder, talk, &hits.uids, true).await?;
        mails.extend(new);
    }
    Ok(mails)
}

/// Entfernt Treffer, die auch in einem anderen Ordner liegen.
async fn drop_copies(
    db: &Db,
    account_id: &str,
    folder: &ImapFolder,
    found: &[Message],
    mails: &mut Vec<Message>,
) -> Result<(), ProviderError> {
    let ids: Vec<&str> = mails
        .iter()
        .filter_map(|m| m.internet_message_id.as_deref())
        .collect();
    let mut elsewhere: HashSet<String> =
        db::message_ids_elsewhere(db, account_id, &folder.id, &ids)
            .await
            .map_err(stored)?;
    elsewhere.extend(found.iter().filter_map(|m| m.internet_message_id.clone()));
    mails.retain(|mail| {
        let id = mail.internet_message_id.as_ref();
        !id.is_some_and(|id| elsewhere.contains(id))
    });
    Ok(())
}
