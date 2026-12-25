//! Angaben zu Mails holen: `UID FETCH` und `UID SEARCH`.

use std::collections::BTreeMap;

use super::line::Talk;
use super::proto::{AttributeValue, MailboxDatum, MessageSection, Response, SectionPath};
use super::structure::Part;
use super::{Command, ImapError, header};
use crate::texts;

/// So lang darf eine Liste von Nummern in einem Befehl höchstens werden. Server
/// müssen nur 8000 Zeichen je Zeile annehmen.
const MAX_SET: usize = 4000;

/// Schreibt aufsteigende Nummern wie `1:5,7`.
pub(super) fn write_set(uids: &[u32]) -> String {
    let runs = uids.chunk_by(|a, b| a.checked_add(1) == Some(*b));
    let runs: Vec<String> = runs
        .map(|run| match run {
            [only] => only.to_string(),
            [first, .., last] => format!("{first}:{last}"),
            [] => String::new(),
        })
        .collect();
    runs.join(",")
}

/// Der Rückweg zu [`write_set`]; `None`, wenn es keine solche Liste ist.
pub(super) fn read_set(set: &str) -> Option<Vec<u32>> {
    let mut uids = Vec::new();
    for run in set.split(',').filter(|run| !run.is_empty()) {
        let (first, last) = run.split_once(':').unwrap_or((run, run));
        uids.extend(first.parse::<u32>().ok()?..=last.parse().ok()?);
    }
    Some(uids)
}

/// Dieselben Nummern in Listen, die in einen Befehl passen.
fn split_set(uids: &[u32]) -> Vec<String> {
    let mut sets = vec![String::new()];
    for run in write_set(uids).split(',').filter(|run| !run.is_empty()) {
        let last = sets.last_mut().expect("beginnt mit einer Liste");
        if last.is_empty() {
            last.push_str(run);
        } else if last.len() + run.len() < MAX_SET {
            last.push(',');
            last.push_str(run);
        } else {
            sets.push(run.to_owned());
        }
    }
    sets.retain(|set| !set.is_empty());
    sets
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Flags {
    pub is_read: bool,
    pub is_flagged: bool,
    pub is_draft: bool,
    /// Zum Löschen vorgemerkt; Daylane zeigt solche Mails nicht.
    pub is_deleted: bool,
}

/// Was der Server zu einer Mail geschickt hat.
#[derive(Debug, Default)]
pub(super) struct Fetched {
    pub flags: Option<Flags>,
    pub received_at: Option<String>,
    pub structure: Option<Part>,
    /// Die Kopfzeilen aus [`header::FIELDS`].
    pub header: Option<Vec<u8>>,
    /// Inhalte nach Nummer des Teils; `""` ist die ganze Mail.
    pub contents: BTreeMap<String, Vec<u8>>,
}

impl Fetched {
    /// Ob genug da ist, um die Mail in der Liste zu zeigen.
    pub fn is_listable(&self) -> bool {
        self.flags.is_some() && self.header.is_some()
    }

    fn add(&mut self, value: &AttributeValue<'_>) {
        match value {
            AttributeValue::Flags(names) => {
                let has = |name: &str| names.iter().any(|n| n.eq_ignore_ascii_case(name));
                self.flags = Some(Flags {
                    is_read: has("\\Seen"),
                    is_flagged: has("\\Flagged"),
                    is_draft: has("\\Draft"),
                    is_deleted: has("\\Deleted"),
                });
            }
            AttributeValue::InternalDate(date) => self.received_at = header::internal_date(date),
            AttributeValue::BodyStructure(structure) => {
                self.structure = Some(Part::of_structure(structure));
            }
            AttributeValue::BodySection { section, data, .. } => {
                let data = data.as_deref().unwrap_or_default().to_vec();
                match section {
                    Some(SectionPath::Full(MessageSection::Header)) => self.header = Some(data),
                    Some(SectionPath::Part(numbers, None)) => {
                        let numbers: Vec<String> = numbers.iter().map(u32::to_string).collect();
                        self.contents.insert(numbers.join("."), data);
                    }
                    None => {
                        self.contents.insert(String::new(), data);
                    }
                    Some(_) => {}
                }
            }
            _ => {}
        }
    }
}

/// Mails nach ihrer Nummer, dazu, ob sich eine Antwort nicht lesen ließ.
#[derive(Debug, Default)]
pub(super) struct Batch {
    pub mails: BTreeMap<u32, Fetched>,
    pub has_unreadable: bool,
}

/// Holt `items` zu den Mails `uids`. Der Server darf ungefragt Markierungen anderer
/// Mails dazwischenschieben; die fehlen im Ergebnis.
pub(super) async fn fetch(
    talk: &mut Talk<'_>,
    uids: &[u32],
    items: &str,
) -> Result<Batch, ImapError> {
    let mut batch = Batch::default();
    for set in split_set(uids) {
        let command = Command::new("UID FETCH").raw(&set).raw(items);
        batch.read(talk.ask(command).await?);
    }
    batch.mails.retain(|uid, _| uids.binary_search(uid).is_ok());
    Ok(batch)
}

/// Markierungen aller Mails mit einer Nummer bis `last`, die sich seit dem Stand
/// `since` geändert haben (CONDSTORE).
pub(super) async fn changed_since(
    talk: &mut Talk<'_>,
    last: u32,
    since: u64,
) -> Result<Batch, ImapError> {
    let command = Command::new("UID FETCH")
        .raw(&format!("1:{last}"))
        .raw("(UID FLAGS)")
        .raw(&format!("(CHANGEDSINCE {since})"));
    let mut batch = Batch::default();
    batch.read(talk.ask(command).await?);
    batch.mails.retain(|uid, _| *uid <= last);
    Ok(batch)
}

impl Batch {
    fn read(&mut self, reply: super::Reply) {
        self.has_unreadable |= !reply.unreadable.is_empty();
        for values in reply.fetched() {
            let uid = values.iter().find_map(|value| match value {
                AttributeValue::Uid(uid) => Some(*uid),
                _ => None,
            });
            if let Some(uid) = uid {
                let mail = self.mails.entry(uid).or_default();
                values.iter().for_each(|value| mail.add(value));
            }
        }
    }
}

/// Die Nummern der Mails, auf die `criteria` zutrifft, aufsteigend. `None`, wenn der
/// Server gar nichts nennt: Manche lassen so eine leere Antwort aus.
pub(super) async fn search(
    talk: &mut Talk<'_>,
    criteria: &str,
) -> Result<Option<Vec<u32>>, ImapError> {
    let reply = talk.ask(Command::new("UID SEARCH").raw(criteria)).await?;
    // Eine überlesene Antwort hieße: Die Mails gibt es nicht mehr.
    if !reply.unreadable.is_empty() {
        return Err(ImapError::Unexpected(
            texts::imap::unreadable_search().to_owned(),
        ));
    }
    let mut found = None;
    for response in &reply.responses {
        if let Response::MailboxData(MailboxDatum::Search(uids)) = response {
            found.get_or_insert_with(Vec::new).extend(uids);
        }
    }
    if let Some(uids) = &mut found {
        uids.sort_unstable();
        uids.dedup();
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sets_of_numbers_survive_the_round_trip() {
        for (uids, set) in [
            (vec![], ""),
            (vec![7], "7"),
            (vec![1, 2, 3, 5, 9, 10], "1:3,5,9:10"),
            (vec![u32::MAX - 1, u32::MAX], "4294967294:4294967295"),
        ] {
            assert_eq!(write_set(&uids), set);
            assert_eq!(read_set(set), Some(uids));
        }
        assert_eq!(read_set("1:x"), None);
    }

    #[test]
    fn long_sets_are_split() {
        let uids: Vec<u32> = (1..=5000).map(|n| n * 2).collect();
        let sets = split_set(&uids);
        assert!(sets.len() > 1 && sets.iter().all(|set| set.len() <= MAX_SET));
        assert_eq!(read_set(&sets.join(",")), Some(uids));
    }
}
