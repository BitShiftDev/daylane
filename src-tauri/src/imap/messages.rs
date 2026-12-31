//! Mails eines Ordners abgleichen, die neuesten zuerst.
//!
//! IMAP meldet keine Änderungen seit einem Stand, nur Zahlen, an denen man sie
//! erkennt: die nächste freie Nummer, die Zahl der Mails und, wo es CONDSTORE gibt,
//! einen Zähler für Markierungen. Stimmen sie mit dem Cursor überein, ist nichts zu
//! tun. Sonst holt der Abgleich nur, was sie verraten: neue Mails, geänderte
//! Markierungen und, wenn die Zahl der Mails nicht aufgeht, welche es noch gibt.
//!
//! Der erste Abgleich eines Ordners läuft in Seiten. Bricht er ab, holt der nächste
//! nur, was noch fehlt; was schon gespeichert ist, erkennt er an der Nummer wieder.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::fetch::{self, Batch, Fetched, Flags};
use super::folders::stored;
use super::line::Talk;
use super::proto::{MailboxDatum, Response, ResponseCode};
use super::{Capabilities, Command, ImapError, new_id};
use crate::db::{self, DRAFTS, Db, ImapFolder, NumberedMail};
use crate::mail_header::{self as header, Header};
use crate::mail_structure::Part;
use crate::model::{Change, Message, Next, Page};
use crate::provider::ProviderError;
use crate::texts;

/// So viele neue Mails bringt die erste Seite eines Laufs mit; sie soll schnell da sein.
const FIRST_PAGE: usize = 200;
/// So viele jede weitere: Je größer die Seiten, desto seltener wartet Daylane auf die Leitung.
const LATER_PAGE: usize = 500;
/// So viele Mails sind es höchstens, die schon bekannten mitgezählt. Von ihnen braucht es
/// nur die Markierungen.
const WHOLE_PAGE: usize = 2000;

/// So viele fehlende Vorschauen älterer Mails holt ein Abgleich nach. Beim ersten
/// kämen sie sonst zu den Kopfzeilen dazu, und die alten Mails erschienen später.
const PREVIEWS_PER_RUN: u32 = 500;
/// So viel vom Text reicht für eine Vorschau; in HTML stehen davor oft Formatangaben.
const PREVIEW_OF_TEXT: usize = 1024;
const PREVIEW_OF_HTML: usize = 16 * 1024;
/// Länge der Vorschau in Zeichen, wie bei Microsoft.
const PREVIEW: usize = 255;

/// In so kleinen Gruppen fragt Daylane noch einmal, wenn der Server eine große ablehnt.
/// Meist scheitert er an einer einzigen Mail.
const RETRY: usize = 20;

// ---------- Cursor ----------

/// Woran der nächste Abgleich erkennt, was sich geändert hat.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct State {
    /// UIDVALIDITY
    validity: u32,
    /// UIDNEXT: Mails ab dieser Nummer sind neu.
    next: u32,
    /// Zahl aller Mails im Ordner.
    exists: u32,
    /// Davon zum Löschen vorgemerkt; Daylane zeigt sie nicht.
    deleted: u32,
    /// HIGHESTMODSEQ, wo es CONDSTORE gibt.
    change: Option<u64>,
    /// Sonst eine Prüfsumme aller Markierungen; `None` nach einem Vollabgleich.
    flags: Option<String>,
    /// Unter dieser Nummer fehlen noch Vorschauen; 0, wenn es alle gibt.
    previews: u32,
}

#[derive(Debug, Serialize, Deserialize)]
struct Cursor {
    state: State,
    /// Mails, die in diesem Lauf noch zu holen sind.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    todo: String,
}

fn write_cursor(state: State, todo: &[u32]) -> String {
    let todo = fetch::write_set(todo);
    serde_json::to_string(&Cursor { state, todo }).expect("einfache Typen lassen sich schreiben")
}

// ---------- Ordner öffnen ----------

/// Der Ordner, wie ihn der Server gerade beschreibt.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Opened {
    exists: u32,
    pub validity: u32,
    next: u32,
    change: Option<u64>,
    /// Der Server lässt hier nichts ändern.
    pub is_read_only: bool,
}

/// Wozu ein Ordner geöffnet wird.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Purpose {
    /// Der Server ändert dabei nichts, auch nicht, welche Mails als gelesen gelten.
    Read,
    Change,
}

pub(super) async fn open(
    talk: &mut Talk<'_>,
    name: &str,
    purpose: Purpose,
) -> Result<Opened, ImapError> {
    let has_changes = |offered: &Capabilities| offered.has("CONDSTORE") || offered.has("QRESYNC");
    let reply = talk
        .start(|offered| {
            let command = Command::new(match purpose {
                Purpose::Read => "EXAMINE",
                Purpose::Change => "SELECT",
            });
            let command = command.string(name);
            if has_changes(offered) {
                command.raw("(CONDSTORE)")
            } else {
                command
            }
        })
        .await?;
    let mut opened = Opened::default();
    let codes = reply.responses.iter().filter_map(|r| match r {
        Response::Data { outcome, .. } => outcome.code.as_ref(),
        _ => None,
    });
    for code in codes.chain(&reply.code) {
        match code {
            ResponseCode::UidValidity(n) => opened.validity = *n,
            ResponseCode::UidNext(n) => opened.next = *n,
            ResponseCode::HighestModSeq(n) => opened.change = Some(*n).filter(|n| *n > 0),
            ResponseCode::ReadOnly => opened.is_read_only = true,
            _ => {}
        }
    }
    for response in &reply.responses {
        if let Response::MailboxData(MailboxDatum::Exists(n)) = response {
            opened.exists = *n;
        }
    }
    // Ohne CONDSTORE ist auf den Zähler kein Verlass, selbst wenn der Server einen nennt.
    if !talk.offered().is_some_and(has_changes) {
        opened.change = None;
    }
    if opened.next == 0 {
        // Die Angabe war einmal freiwillig.
        let last = fetch::search(talk, "UID *").await?.unwrap_or_default();
        opened.next = last.last().map_or(1, |uid| uid.saturating_add(1));
    }
    Ok(opened)
}

/// Alle Mails, die es im geöffneten Ordner gibt.
async fn live(talk: &mut Talk<'_>, opened: &Opened) -> Result<Vec<u32>, ImapError> {
    let mut live = fetch::search(talk, "UNDELETED").await?;
    if live.is_none() && opened.exists > 0 {
        // Heißt das „keine“, oder fehlt die Antwort? Dann gälte alles als gelöscht.
        fetch::search(talk, "ALL")
            .await?
            .ok_or_else(|| ImapError::Unexpected(texts::imap::unreadable_search().to_owned()))?;
        live = Some(Vec::new());
    }
    let mut live = live.unwrap_or_default();
    live.retain(|uid| *uid < opened.next);
    Ok(live)
}

// ---------- Mails wiederfinden ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Trace {
    Found(u32),
    /// Im Ordner liegt sie nicht.
    Gone,
    /// Nicht alles ließ sich ansehen; der nächste Abgleich weiß mehr.
    Unclear,
}

/// Sucht im geöffneten Ordner eine Mail, deren Nummer nicht bekannt ist, unter denen, die
/// Daylane dort noch nicht kennt. Meist ist sie gerade erst verschoben und damit die neueste.
pub(super) async fn trace(
    db: &Db,
    account_id: &str,
    folder_id: &str,
    talk: &mut Talk<'_>,
    opened: &Opened,
    match_key: i64,
) -> Result<Trace, ProviderError> {
    // Ohne jede Angabe gleicht eine Mail der anderen.
    if match_key == Header::default().match_key() {
        return Ok(Trace::Unclear);
    }
    let known = db::known_imap_messages(db, account_id, folder_id, None)
        .await
        .map_err(stored)?;
    let mut open = live(talk, opened).await?;
    open.retain(|uid| !known.contains_key(uid));
    let mut is_complete = open.len() <= WHOLE_PAGE;
    open.drain(..open.len().saturating_sub(WHOLE_PAGE));

    let items = format!("(UID BODY.PEEK[HEADER.FIELDS ({})])", header::FIELDS);
    let mut limit = RETRY;
    while !open.is_empty() {
        let part = open.split_off(open.len().saturating_sub(limit));
        let batch = fetch_most(talk, &part, &items).await?;
        is_complete &= !batch.has_unreadable;
        let is_wanted = |mail: &Fetched| {
            let header = mail.header.as_deref();
            header.is_some_and(|raw| Header::read(raw).match_key() == match_key)
        };
        if let Some((uid, _)) = batch.mails.iter().rev().find(|(_, mail)| is_wanted(mail)) {
            return Ok(Trace::Found(*uid));
        }
        limit = LATER_PAGE;
    }
    Ok(if is_complete {
        Trace::Gone
    } else {
        Trace::Unclear
    })
}

// ---------- Abgleich ----------

/// Ein Abgleich eines Ordners.
struct Run<'a, 't> {
    db: &'a Db,
    account_id: &'a str,
    folder: &'a ImapFolder,
    talk: &'a mut Talk<'t>,
    opened: Opened,
    changes: Vec<Change<Message>>,
}

pub(super) async fn delta(
    db: &Db,
    account_id: &str,
    folder: &ImapFolder,
    talk: &mut Talk<'_>,
    cursor: Option<&str>,
) -> Result<Page<Message>, ProviderError> {
    let opened = open(talk, &folder.name, Purpose::Read).await?;
    let run = Run {
        db,
        account_id,
        folder,
        talk,
        opened,
        changes: Vec::new(),
    };
    let Some(cursor) = cursor else {
        return run.first().await;
    };
    let Cursor { state, todo } = serde_json::from_str(cursor).map_err(|_| ProviderError::Reset)?;
    let todo = fetch::read_set(&todo).ok_or(ProviderError::Reset)?;
    // Neu nummeriert: Damit ist nichts mehr zuzuordnen.
    if state.validity != opened.validity || folder.uid_validity != Some(opened.validity) {
        return Err(ProviderError::Reset);
    }
    if todo.is_empty() {
        run.next(state).await
    } else {
        run.page(state, todo, false).await
    }
}

impl Run<'_, '_> {
    /// Der erste Abgleich, oder einer ohne brauchbaren Stand: Jede Mail kommt vor.
    async fn first(mut self) -> Result<Page<Message>, ProviderError> {
        let Opened {
            exists,
            validity,
            next,
            change,
            ..
        } = self.opened;
        if self.folder.uid_validity != Some(validity) {
            db::renumber_imap_folder(self.db, self.account_id, &self.folder.id, validity)
                .await
                .map_err(stored)?;
        }
        let live = self.live().await?;
        let state = State {
            validity,
            next,
            exists,
            deleted: exists.saturating_sub(live.len() as u32),
            change,
            flags: None,
            previews: next,
        };
        self.page(state, live, true).await
    }

    /// Ein weiterer Abgleich ab dem Stand `last`.
    async fn next(mut self, last: State) -> Result<Page<Message>, ProviderError> {
        let now = self.opened;
        let mut state = State {
            next: now.next.max(last.next),
            exists: now.exists,
            change: now.change,
            ..last.clone()
        };
        let mut is_same = now.exists == last.exists && now.next == last.next;
        let mut recount = false;
        match (now.change, last.change) {
            (Some(now), Some(before)) if now == before => {}
            (Some(now), Some(before)) if now > before && last.next > 1 => {
                is_same = false;
                let batch = fetch::changed_since(self.talk, last.next - 1, before).await?;
                recount = match batch.has_unreadable {
                    // Welche Mail es betrifft, ist nicht zu lesen.
                    true => self.compare_flags(&mut state).await?,
                    false => self.apply_flags(&batch).await?,
                };
                state.flags = None;
            }
            // Auch, wenn der Zähler zurückging: Dann sagt der alte Stand nichts mehr.
            _ => {
                recount = self.compare_flags(&mut state).await?;
                is_same &= state.flags == last.flags;
            }
        }
        if is_same {
            return self.finish(state).await;
        }

        let mut todo = Vec::new();
        if now.next > last.next {
            let criteria = format!("UID {}:* UNDELETED", last.next);
            todo = fetch::search(self.talk, &criteria)
                .await?
                .unwrap_or_default();
            // `n:*` nennt immer mindestens die letzte Mail, auch wenn sie nicht neu ist.
            todo.retain(|uid| (last.next..now.next).contains(uid));
        }
        let known = db::count_imap_messages(self.db, self.account_id, &self.folder.id, last.next)
            .await
            .map_err(stored)?;
        if recount || known + last.deleted + todo.len() as u32 != now.exists {
            todo = self.recount(&mut state).await?;
        }
        if todo.is_empty() {
            return self.finish(state).await;
        }
        self.page(state, todo, true).await
    }

    /// Alle Mails, die es im Ordner gibt.
    async fn live(&mut self) -> Result<Vec<u32>, ProviderError> {
        Ok(live(self.talk, &self.opened).await?)
    }

    /// Vergleicht, welche Mails es gibt. Meldet verschwundene als entfernt und gibt
    /// zurück, welche fehlen.
    async fn recount(&mut self, state: &mut State) -> Result<Vec<u32>, ProviderError> {
        let mut missing = self.live().await?;
        let live: HashSet<u32> = missing.iter().copied().collect();
        let known = db::known_imap_messages(self.db, self.account_id, &self.folder.id, None)
            .await
            .map_err(stored)?;
        let gone: HashSet<&str> = known
            .iter()
            .filter(|(uid, _)| !live.contains(uid))
            .map(|(_, mail)| mail.id.as_str())
            .collect();
        // Bei verschwundenen Mails sah der Vergleich der Markierungen „gelesen“.
        self.changes.retain(|change| match change {
            Change::Upsert(mail) | Change::Older(mail) => !gone.contains(mail.id.as_str()),
            Change::Removed { .. } => true,
        });
        self.changes.extend(
            gone.into_iter()
                .map(|id| Change::Removed { id: id.to_owned() }),
        );
        db::forget_imap_messages(self.db, self.account_id, &self.folder.id, &live)
            .await
            .map_err(stored)?;
        state.deleted = self.opened.exists.saturating_sub(live.len() as u32);
        missing.retain(|uid| !known.contains_key(uid));
        Ok(missing)
    }

    // ---------- Markierungen ----------

    fn upsert_flags(&mut self, id: String, flags: Option<Flags>) {
        self.changes.push(Change::Upsert(Message {
            id,
            folder_id: self.folder.id.clone(),
            is_read: flags.map(|f| f.is_read),
            flag_status: flags.map(|f| flag_status(f.is_flagged)),
            ..Message::default()
        }));
    }

    /// Meldet geänderte Markierungen. `true`, wenn darunter eine gelöschte oder eine
    /// unbekannte Mail ist.
    async fn apply_flags(&mut self, batch: &Batch) -> Result<bool, ProviderError> {
        let uids: Vec<u32> = batch.mails.keys().copied().collect();
        let known = db::known_imap_messages(self.db, self.account_id, &self.folder.id, Some(&uids))
            .await
            .map_err(stored)?;
        let mut recount = false;
        for (uid, mail) in &batch.mails {
            let Some(flags) = mail.flags else { continue };
            match known.get(uid) {
                Some(known) if !flags.is_deleted => {
                    if (flags.is_read, flags.is_flagged) != (known.is_read, known.is_flagged) {
                        self.upsert_flags(known.id.clone(), Some(flags));
                    }
                }
                Some(_) => recount = true,
                None => recount |= !flags.is_deleted,
            }
        }
        Ok(recount)
    }

    /// Ohne CONDSTORE nennt der Server nicht, was sich geändert hat. Welche Mails
    /// ungelesen, gekennzeichnet oder gelöscht sind, fragt Daylane deshalb jedes Mal
    /// und vergleicht mit dem Bestand, wenn es andere sind. Rückgabe wie bei
    /// [`Self::apply_flags`].
    async fn compare_flags(&mut self, state: &mut State) -> Result<bool, ProviderError> {
        let mut found = Vec::with_capacity(3);
        for criteria in ["UNSEEN UNDELETED", "FLAGGED UNDELETED", "DELETED"] {
            found.push(
                fetch::search(self.talk, criteria)
                    .await?
                    .unwrap_or_default(),
            );
        }
        let sets: Vec<String> = found.iter().map(|uids| fetch::write_set(uids)).collect();
        let digest = Sha256::digest(sets.join(" ").as_bytes());
        let checksum: String = digest[..16].iter().map(|b| format!("{b:02x}")).collect();
        if state.flags.as_ref() == Some(&checksum) {
            return Ok(false);
        }
        state.flags = Some(checksum);

        let sets: Vec<HashSet<u32>> = found.into_iter().map(HashSet::from_iter).collect();
        let [unread, flagged, deleted] = &sets[..] else {
            unreachable!("drei Suchen")
        };
        let known = db::known_imap_messages(self.db, self.account_id, &self.folder.id, None)
            .await
            .map_err(stored)?;
        let mut recount = deleted.len() != state.deleted as usize;
        for (uid, mail) in known {
            recount |= deleted.contains(&uid);
            let flags = Flags {
                is_read: !unread.contains(&uid),
                is_flagged: flagged.contains(&uid),
                ..Flags::default()
            };
            if (flags.is_read, flags.is_flagged) != (mail.is_read, mail.is_flagged) {
                self.upsert_flags(mail.id, Some(flags));
            }
        }
        Ok(recount)
    }

    // ---------- Mails holen ----------

    /// Holt die neuesten Mails aus `todo`, die übrigen kommen auf die nächsten Seiten.
    /// Nur auf der ersten sind gleich die Vorschauen dabei.
    async fn page(
        mut self,
        mut state: State,
        mut todo: Vec<u32>,
        is_first: bool,
    ) -> Result<Page<Message>, ProviderError> {
        let newest = &todo[todo.len().saturating_sub(WHOLE_PAGE)..];
        let known =
            db::known_imap_messages(self.db, self.account_id, &self.folder.id, Some(newest))
                .await
                .map_err(stored)?;
        let mut unknown = newest.iter().rev().filter(|uid| !known.contains_key(uid));
        let limit = if is_first { FIRST_PAGE } else { LATER_PAGE };
        // Bis vor die erste unbekannte Mail, die nicht mehr auf die Seite passt.
        let page: Vec<u32> = match unknown.nth(limit) {
            Some(uid) => newest.iter().copied().filter(|u| u > uid).collect(),
            None => newest.to_vec(),
        };
        todo.truncate(todo.len() - page.len());

        let (old, new): (Vec<u32>, Vec<u32>) = page.iter().partition(|uid| known.contains_key(uid));
        if !old.is_empty() {
            let batch = fetch::fetch(self.talk, &old, "(UID FLAGS)").await?;
            for uid in &old {
                let flags = batch.mails.get(uid).and_then(|mail| mail.flags);
                if !flags.is_some_and(|f| f.is_deleted) {
                    self.upsert_flags(known[uid].id.clone(), flags);
                }
            }
        }
        if !new.is_empty() {
            if !is_first {
                state.previews = state.previews.max(new[new.len() - 1].saturating_add(1));
            }
            let mails = read(
                self.db,
                self.account_id,
                self.folder,
                self.talk,
                &new,
                is_first,
            )
            .await?;
            self.changes.extend(mails.into_iter().map(Change::Upsert));
        }

        if todo.is_empty() {
            return self.finish(state).await;
        }
        Ok(Page {
            changes: self.changes,
            next: Next::More(write_cursor(state, &todo)),
        })
    }

    /// Schließt den Lauf ab. War nichts Neues dabei, ist Zeit für Vorschauen, die noch
    /// fehlen.
    async fn finish(mut self, mut state: State) -> Result<Page<Message>, ProviderError> {
        // Jetzt haben alle Mails im Ordner ihre Nummer. Wer noch ohne ist, den gibt es nicht
        // mehr, außer er kam gerade erst an, während dieser Lauf schon über mehrere Seiten ging.
        if self.opened.next <= state.next {
            let gone = db::unnumbered_imap_messages(self.db, self.account_id, &self.folder.id)
                .await
                .map_err(stored)?;
            let gone = gone.into_iter().map(|id| Change::Removed { id });
            self.changes.extend(gone);
        }
        if self.changes.is_empty() && state.previews > 0 {
            let missing = db::imap_messages_without_preview(
                self.db,
                self.account_id,
                &self.folder.id,
                state.previews,
                PREVIEWS_PER_RUN,
            )
            .await
            .map_err(stored)?;
            let uids: Vec<u32> = missing.keys().copied().collect();
            let mails = fetch_most(self.talk, &uids, "(UID BODYSTRUCTURE)").await?;
            let previews = previews(self.talk, &structures(&mails.mails)).await?;
            for (uid, preview) in previews {
                self.changes.push(Change::Upsert(Message {
                    id: missing[&uid].clone(),
                    folder_id: self.folder.id.clone(),
                    body_preview: Some(preview),
                    ..Message::default()
                }));
            }
            let is_last = uids.len() < PREVIEWS_PER_RUN as usize;
            state.previews = if is_last { 0 } else { uids[0] };
        }
        Ok(Page {
            changes: self.changes,
            next: Next::Done(write_cursor(state, &[])),
        })
    }
}

pub(super) fn flag_status(is_flagged: bool) -> String {
    if is_flagged { "flagged" } else { "notFlagged" }.to_owned()
}

/// Wie [`fetch::fetch`]. Lehnt der Server aber ab, fragt Daylane in kleinen Gruppen noch
/// einmal, damit eine einzelne Mail, an der er scheitert, die übrigen nicht aufhält.
async fn fetch_most(talk: &mut Talk<'_>, uids: &[u32], items: &str) -> Result<Batch, ImapError> {
    match fetch::fetch(talk, uids, items).await {
        Err(e) if e.is_about_a_mail() => {}
        result => return result,
    }
    let mut all = Batch::default();
    for part in uids.chunks(RETRY) {
        match fetch::fetch(talk, part, items).await {
            Ok(batch) => {
                all.has_unreadable |= batch.has_unreadable;
                all.mails.extend(batch.mails);
            }
            Err(e) if e.is_about_a_mail() => all.has_unreadable = true,
            Err(e) => return Err(e),
        }
    }
    Ok(all)
}

/// Holt alles, was die Liste zeigt. Was sich nicht lesen lässt, fragt Daylane mit immer
/// weniger Angaben noch einmal; eine Mail, die es gibt, fehlt also nie.
async fn describe(talk: &mut Talk<'_>, uids: &[u32]) -> Result<BTreeMap<u32, Fetched>, ImapError> {
    let header = format!("BODY.PEEK[HEADER.FIELDS ({})]", header::FIELDS);
    let mut found = BTreeMap::new();
    let mut open = uids.to_vec();
    for items in [
        format!("(UID FLAGS INTERNALDATE BODYSTRUCTURE {header})"),
        format!("(UID FLAGS INTERNALDATE {header})"),
        format!("(UID FLAGS {header})"),
    ] {
        let batch = fetch_most(talk, &open, &items).await?;
        let is_complete = !batch.has_unreadable;
        let mails = batch.mails.into_iter();
        found.extend(mails.filter(|(_, mail)| is_complete || mail.is_listable()));
        if is_complete {
            return Ok(found);
        }
        open.retain(|uid| !found.contains_key(uid));
    }
    let mut batch = fetch::fetch(talk, &open, "(UID FLAGS)").await?;
    for uid in open {
        if batch.has_unreadable || batch.mails.contains_key(&uid) {
            found.insert(uid, batch.mails.remove(&uid).unwrap_or_default());
        }
    }
    Ok(found)
}

fn structures(mails: &BTreeMap<u32, Fetched>) -> BTreeMap<u32, &Part> {
    let mails = mails.iter();
    mails
        .filter_map(|(uid, mail)| Some((*uid, mail.structure.as_ref()?)))
        .collect()
}

/// Die Anfänge der Texte. Mails, deren Text im selben Teil steht, brauchen zusammen nur
/// einen Befehl. Eine Mail ohne Text hat eine leere Vorschau.
async fn previews(
    talk: &mut Talk<'_>,
    mails: &BTreeMap<u32, &Part>,
) -> Result<HashMap<u32, String>, ImapError> {
    let mut previews = HashMap::new();
    let mut groups: BTreeMap<(&str, usize), Vec<u32>> = BTreeMap::new();
    for (uid, mail) in mails {
        match mail.preview() {
            Some(part) => {
                let length = if part.is_html() {
                    PREVIEW_OF_HTML
                } else {
                    PREVIEW_OF_TEXT
                };
                groups
                    .entry((&part.section, length))
                    .or_default()
                    .push(*uid);
            }
            None => {
                previews.insert(*uid, String::new());
            }
        }
    }
    for ((section, length), uids) in groups {
        let items = format!("(UID BODY.PEEK[{section}]<0.{length}>)");
        // Fehlt eine, geht es auch ohne Vorschau.
        let batch = fetch_most(talk, &uids, &items).await?;
        for (uid, mail) in batch.mails {
            let part = mails[&uid].find(section);
            if let (Some(part), Some(content)) = (part, mail.contents.get(section)) {
                previews.insert(uid, preview(part, content));
            }
        }
    }
    Ok(previews)
}

fn preview(part: &Part, content: &[u8]) -> String {
    let text = part.text(content);
    let text = if part.is_html() {
        crate::text::html_to_text(&text)
    } else {
        crate::text::collapse_whitespace(&text)
    };
    text.chars().take(PREVIEW).collect()
}

/// Eine einzelne Mail aus dem geöffneten Ordner; `None`, wenn es sie nicht mehr gibt.
pub(super) async fn get(
    db: &Db,
    account_id: &str,
    folder: &ImapFolder,
    talk: &mut Talk<'_>,
    uid: u32,
) -> Result<Option<Message>, ProviderError> {
    let mails = read(db, account_id, folder, talk, &[uid], false).await?;
    Ok(mails.into_iter().next())
}

/// Mails aus dem geöffneten Ordner, die Daylane noch nicht kennt. Zum Löschen vorgemerkte
/// fehlen im Ergebnis.
pub(super) async fn read(
    db: &Db,
    account_id: &str,
    folder: &ImapFolder,
    talk: &mut Talk<'_>,
    uids: &[u32],
    with_previews: bool,
) -> Result<Vec<Message>, ProviderError> {
    let mut mails = describe(talk, uids).await?;
    mails.retain(|_, mail| !mail.flags.is_some_and(|f| f.is_deleted));
    let previews = if with_previews {
        previews(talk, &structures(&mails)).await?
    } else {
        HashMap::new()
    };
    store(db, account_id, folder, mails, previews).await
}

/// Gibt den Mails ihre IDs und Unterhaltungen. Die Mails selbst speichert der Aufrufer.
async fn store(
    db: &Db,
    account_id: &str,
    folder: &ImapFolder,
    mails: BTreeMap<u32, Fetched>,
    mut previews: HashMap<u32, String>,
) -> Result<Vec<Message>, ProviderError> {
    let mut messages = Vec::with_capacity(mails.len());
    let mut numbers = Vec::with_capacity(mails.len());
    let mut references = Vec::with_capacity(mails.len());
    for (uid, mail) in mails {
        let mut header = Header::read(&mail.header.unwrap_or_default());
        let flags = mail.flags.unwrap_or_default();
        let has_attachments = match &mail.structure {
            Some(structure) => structure.layout().has_attachments(),
            None => header.is_mixed,
        };
        numbers.push(NumberedMail {
            uid,
            match_key: header.match_key(),
        });
        references.push(std::mem::take(&mut header.references));
        let mut message = Message {
            folder_id: folder.id.clone(),
            body_preview: previews.remove(&uid),
            received_at: mail.received_at,
            // Eine unlesbare Mail soll nicht für immer als ungelesen zählen.
            is_read: Some(mail.flags.is_none_or(|f| f.is_read)),
            is_draft: Some(flags.is_draft || folder.role.as_deref() == Some(DRAFTS)),
            has_attachments: Some(has_attachments),
            flag_status: Some(flag_status(flags.is_flagged)),
            ..Message::default()
        };
        header.fill(&mut message);
        messages.push(message);
    }

    let mut tx = db::begin_write(db).await.map_err(stored)?;
    let ids = db::number_imap_messages(&mut tx, account_id, &folder.id, &numbers, new_id)
        .await
        .map_err(stored)?;
    let conversations = db::join_conversations(&mut tx, account_id, &references)
        .await
        .map_err(stored)?;
    tx.commit().await.map_err(stored)?;
    for ((message, id), conversation) in messages.iter_mut().zip(ids).zip(conversations) {
        message.id = id;
        message.conversation_id = conversation;
    }
    Ok(messages)
}
