//! Ordnerliste: Namen, Hierarchie, Rollen und Zähler.
//!
//! IMAP kennt keine Änderungen an der Ordnerliste. Jeder Abgleich holt sie deshalb
//! ganz und meldet, was sich gegenüber dem letzten unterscheidet; den letzten
//! Stand trägt der Cursor.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use serde::{Deserialize, Serialize};

use super::line::Talk;
use super::proto::{MailboxDatum, NameAttribute, Response, StatusAttribute};
use super::{Capabilities, Command, ImapError, Reply, new_id, utf7};
use crate::db::{self, DRAFTS, Db, INBOX, ImapFolder, SENT_ITEMS};
use crate::model::{Change, MailFolder, Next, Page};
use crate::provider::ProviderError;
use crate::texts;

/// Als Elternordner aller Ordner auf oberster Ebene, wie bei Microsoft. Leer lassen
/// geht nicht: Das hieße „nicht geliefert“, und ein Ordner käme nie wieder nach oben.
pub(super) const ROOT: &str = "msgfolderroot";

/// Ohne LIST-STATUS kostet der Stand jedes Ordners einen eigenen Befehl. Dann sind
/// neben Posteingang und Gesendet je Abgleich nur so viele an der Reihe.
const STATUS_PER_RUN: usize = 20;

/// Üblicher Name des Posteingangs; Groß- und Kleinschreibung zählt nur bei ihm nicht.
pub(super) const INBOX_NAME: &str = "INBOX";

/// Übliche Namen der Standardordner, klein geschrieben, für Server, die ihre Rollen
/// nicht nennen.
// check:texts aus: Wörter zum Erkennen, in jeder Sprache dieselben
const ROLE_NAMES: &[(&str, &[&str])] = &[
    (DRAFTS, &["drafts", "draft", "entwürfe", "entwurf"]),
    (
        SENT_ITEMS,
        &[
            "sent",
            "sent items",
            "sent messages",
            "sent mail",
            "gesendet",
            "gesendete objekte",
            "gesendete elemente",
            "gesendete nachrichten",
        ],
    ),
    (
        "deleteditems",
        &[
            "trash",
            "deleted items",
            "deleted messages",
            "papierkorb",
            "gelöscht",
            "gelöschte objekte",
            "gelöschte elemente",
        ],
    ),
    (
        "junkemail",
        &[
            "spam",
            "junk",
            "junk e-mail",
            "junk-e-mail",
            "junk mail",
            "spamverdacht",
            "unerwünscht",
        ],
    ),
    ("archive", &["archive", "archives", "archiv"]),
];

// ---------- Was der Server nennt ----------

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Listed {
    /// Wie auf dem Server geschrieben.
    pub name: String,
    pub delimiter: Option<String>,
    /// Nur eine Ebene der Hierarchie; Mails kann der Ordner nicht enthalten.
    pub container: bool,
    /// Zeigt Mails, die in anderen Ordnern liegen, etwa „Alle Nachrichten“ bei Gmail.
    is_virtual: bool,
    /// „Alle Nachrichten“.
    all: bool,
    /// Rolle, die der Server selbst nennt.
    role: Option<&'static str>,
    status: Option<Status>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Status {
    total: Option<u32>,
    unread: Option<u32>,
    uid_validity: Option<u32>,
}

impl Listed {
    pub fn new(name: &str, delimiter: Option<&str>, attributes: &[NameAttribute<'_>]) -> Self {
        let mut folder = Self {
            name: name.to_owned(),
            delimiter: delimiter.filter(|d| !d.is_empty()).map(str::to_owned),
            ..Self::default()
        };
        if name.eq_ignore_ascii_case(INBOX_NAME) {
            folder.name = INBOX_NAME.to_owned();
            folder.role = Some(INBOX);
            return folder;
        }
        for attribute in attributes {
            match attribute {
                NameAttribute::NoSelect => folder.container = true,
                NameAttribute::All => (folder.all, folder.is_virtual) = (true, true),
                NameAttribute::Flagged => folder.is_virtual = true,
                NameAttribute::Archive => folder.role = Some("archive"),
                NameAttribute::Drafts => folder.role = Some(DRAFTS),
                NameAttribute::Junk => folder.role = Some("junkemail"),
                NameAttribute::Sent => folder.role = Some(SENT_ITEMS),
                NameAttribute::Trash => folder.role = Some("deleteditems"),
                NameAttribute::Extension(name) => match name.to_ascii_lowercase().as_str() {
                    "\\nonexistent" => folder.container = true,
                    "\\important" => folder.is_virtual = true,
                    _ => {}
                },
                _ => {}
            }
        }
        folder
    }

    fn levels(&self) -> Vec<&str> {
        match self.delimiter.as_deref() {
            Some(delimiter) => self.name.split(delimiter).collect(),
            None => vec![&self.name],
        }
    }
}

/// Was die Ordnerliste gleich mitbringen kann.
fn list_options(offered: &Capabilities) -> Option<&'static str> {
    match (offered.has("SPECIAL-USE"), offered.has("LIST-STATUS")) {
        (true, true) => Some("RETURN (SPECIAL-USE STATUS (MESSAGES UNSEEN UIDVALIDITY))"),
        (false, true) => Some("RETURN (STATUS (MESSAGES UNSEEN UIDVALIDITY))"),
        (true, false) if offered.has("LIST-EXTENDED") => Some("RETURN (SPECIAL-USE)"),
        _ => None,
    }
}

/// Fragt nach allen Ordnern, wenn möglich gleich mit ihrem Stand. `true`, wenn der dabei ist.
pub(super) async fn list(talk: &mut Talk<'_>) -> Result<(Reply, bool), ImapError> {
    let plain = || Command::new("LIST").string("").string("*");
    let first = talk
        .start(|offered| match list_options(offered) {
            Some(options) => plain().raw(options),
            None => plain(),
        })
        .await;
    let offered = talk.offered();
    let had_options = offered.is_some_and(|o| list_options(o).is_some());
    let has_status = offered.is_some_and(|o| o.has("LIST-STATUS"));
    match first {
        // Angeboten, aber nicht verstanden.
        Err(ImapError::NotUnderstood(_) | ImapError::Refused { .. }) if had_options => {
            Ok((talk.ask(plain()).await?, false))
        }
        reply => Ok((reply?, has_status)),
    }
}

fn read_status(reply: &Reply) -> HashMap<&str, Status> {
    let mut found = HashMap::new();
    for response in &reply.responses {
        let Response::MailboxData(MailboxDatum::Status { mailbox, status }) = response else {
            continue;
        };
        let mut read = Status::default();
        for value in status {
            match value {
                StatusAttribute::Messages(n) => read.total = Some(*n),
                StatusAttribute::Unseen(n) => read.unread = Some(*n),
                StatusAttribute::UidValidity(n) => read.uid_validity = Some(*n),
                _ => {}
            }
        }
        found.insert(mailbox.as_ref(), read);
    }
    found
}

pub(super) fn read_list(reply: &Reply) -> Vec<Listed> {
    let status = read_status(reply);
    let mut folders: BTreeMap<String, Listed> = BTreeMap::new();
    for response in &reply.responses {
        if let Response::MailboxData(MailboxDatum::List(entry)) = response {
            let mut folder = Listed::new(
                &entry.name,
                entry.delimiter.as_deref(),
                &entry.name_attributes,
            );
            folder.status = status.get(folder.name.as_str()).copied();
            folders.insert(folder.name.clone(), folder);
        }
    }
    folders.into_values().collect()
}

// ---------- Wie Daylane sie zeigt ----------

/// Ein Ordner für die Oberfläche; `parent` ist der Name auf dem Server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Shown<'a> {
    pub name: &'a str,
    pub label: String,
    pub parent: Option<&'a str>,
    pub role: Option<&'static str>,
    pub hidden: bool,
}

/// Ordnet jeder Rolle höchstens einen Ordner zu: den, für den der Server sie nennt,
/// sonst den mit dem üblichen Namen auf oberster Ebene oder gleich unter dem Posteingang.
fn assign_roles(folders: &[Listed], gmail: bool) -> HashMap<&str, &'static str> {
    let mut roles = HashMap::new();
    let mut taken = HashSet::new();
    for folder in folders {
        if let Some(role) = folder.role
            && !folder.container
            && taken.insert(role)
        {
            roles.insert(folder.name.as_str(), role);
        }
    }
    // Bei Gmail heißt Archivieren: aus dem Posteingang nehmen. Die Mail liegt dann nur
    // noch in „Alle Nachrichten“.
    if gmail
        && !taken.contains("archive")
        && let Some(all) = folders.iter().find(|f| f.all)
    {
        taken.insert("archive");
        roles.insert(&all.name, "archive");
    }
    for (role, names) in ROLE_NAMES {
        if taken.contains(role) {
            continue;
        }
        // In der Reihenfolge der Namen, damit „Sent“ vor „Gesendete Objekte“ geht.
        let found = names.iter().find_map(|name| {
            folders.iter().find(|folder| {
                let levels = folder.levels();
                let near_top = match levels[..] {
                    [_] => true,
                    [first, _] => first.eq_ignore_ascii_case(INBOX_NAME),
                    _ => false,
                };
                let last = levels.last().copied().unwrap_or_default();
                near_top
                    && !folder.container
                    && !folder.is_virtual
                    && !roles.contains_key(folder.name.as_str())
                    && utf7::decode(last).to_lowercase() == *name
            })
        });
        if let Some(folder) = found {
            roles.insert(&folder.name, role);
        }
    }
    roles
}

/// Ob alle Ordner unter dem Posteingang liegen. So legen manche Server sie an; dann ist
/// das keine Hierarchie.
pub(super) fn inbox_is_prefix(folders: &[Listed]) -> bool {
    let below_inbox = |folder: &Listed| {
        let levels = folder.levels();
        levels.len() > 1 && levels[0].eq_ignore_ascii_case(INBOX_NAME)
    };
    let mut others = folders.iter().filter(|f| f.name != INBOX_NAME).peekable();
    others.peek().is_some() && others.all(below_inbox)
}

/// Baut aus den Namen die Hierarchie. Standardordner stehen immer oben, denn wo sie
/// auf dem Server hängen (`[Gmail]/Gesendet`, `INBOX.Sent`), sagt niemandem etwas.
pub(super) fn arrange(folders: &[Listed], gmail: bool) -> Vec<Shown<'_>> {
    let roles = assign_roles(folders, gmail);
    let by_name: HashMap<&str, &Listed> = folders.iter().map(|f| (f.name.as_str(), f)).collect();
    let inbox_is_prefix = inbox_is_prefix(folders);

    let mut shown = Vec::new();
    for folder in folders {
        let role = roles.get(folder.name.as_str()).copied();
        let levels = folder.levels();
        let start = usize::from(inbox_is_prefix && levels.len() > 1);
        let mut parent = None;
        let mut own = start;
        if role.is_some() {
            own = levels.len() - 1;
        } else if let Some(delimiter) = folder.delimiter.as_deref() {
            // Der nächste Ordner darüber, den es gibt; fehlt einer dazwischen, steht er im Namen.
            for depth in (start + 1..levels.len()).rev() {
                let above = levels[..depth].join(delimiter);
                let above = if above.eq_ignore_ascii_case(INBOX_NAME) {
                    INBOX_NAME
                } else {
                    &above
                };
                if let Some(found) = by_name.get(above) {
                    parent = Some(found.name.as_str());
                    own = depth;
                    break;
                }
            }
        }
        let label = if role == Some(INBOX) {
            texts::folders::inbox().to_owned()
        } else {
            let own: Vec<String> = levels[own..].iter().map(|l| utf7::decode(l)).collect();
            own.join("/")
        };
        shown.push(Shown {
            name: &folder.name,
            label,
            parent,
            role,
            hidden: folder.is_virtual,
        });
    }

    // Eine Ebene ohne Mails lohnt sich nur, wenn darunter etwas zu sehen ist; `[Gmail]`
    // etwa ist leer, sobald die Standardordner oben stehen.
    let mut needed: HashSet<&str> = HashSet::new();
    for folder in &shown {
        if by_name[folder.name].container || folder.hidden {
            continue;
        }
        let mut above = folder.parent;
        while let Some(name) = above {
            if !needed.insert(name) {
                break;
            }
            above = shown.iter().find(|f| f.name == name).and_then(|f| f.parent);
        }
    }
    shown.retain(|f| !by_name[f.name].container || needed.contains(f.name));
    shown
}

// ---------- Abgleich ----------

/// Was der letzte Abgleich zu einem Ordner gemeldet hat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Reported {
    label: String,
    parent: String,
    role: Option<String>,
    hidden: bool,
    total: Option<u32>,
    unread: Option<u32>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Cursor {
    folders: BTreeMap<String, Reported>,
    /// Ohne LIST-STATUS: mit welchem Ordner es beim nächsten Mal weitergeht.
    #[serde(default)]
    next: usize,
}

pub(super) fn is_gmail(talk: &Talk<'_>) -> bool {
    talk.offers("X-GM-EXT-1")
}

pub(super) async fn delta(
    db: &Db,
    account_id: &str,
    talk: &mut Talk<'_>,
    cursor: Option<&str>,
) -> Result<Page<MailFolder>, ProviderError> {
    let last: Cursor = match cursor {
        Some(cursor) => serde_json::from_str(cursor).map_err(|_| ProviderError::Reset)?,
        None => Cursor::default(),
    };
    let known = db::imap_folders(db, account_id).await.map_err(stored)?;

    let (reply, with_status) = list(talk).await?;
    let mut folders = read_list(&reply);
    // Den Posteingang gibt es immer. Fehlt er, stimmt die Liste nicht, und alles
    // Übrige gälte als gelöscht.
    if !folders.iter().any(|f| f.name == INBOX_NAME) {
        return Err(ProviderError::InvalidResponse(
            texts::imap::no_inbox().to_owned(),
        ));
    }
    let incomplete = !reply.unreadable.is_empty();

    let mut next = 0;
    if !with_status {
        next = ask_status(talk, &mut folders, &known, last.next).await?;
    }
    let ids = identify(&folders, &known);
    let gmail = is_gmail(talk);
    let shown = arrange(&folders, gmail);

    let mut now = Cursor {
        folders: BTreeMap::new(),
        next,
    };
    let status: HashMap<&str, Status> = folders
        .iter()
        .filter_map(|f| Some((f.name.as_str(), f.status?)))
        .collect();
    let mut stored_folders = Vec::new();
    for folder in &shown {
        let id = &ids[folder.name];
        let status = status.get(folder.name).copied().unwrap_or_default();
        let before = last.folders.get(id);
        now.folders.insert(
            id.clone(),
            Reported {
                label: folder.label.clone(),
                parent: folder.parent.map_or(ROOT, |name| &ids[name]).to_owned(),
                role: folder.role.map(str::to_owned),
                hidden: folder.hidden,
                total: status.total.or(before.and_then(|b| b.total)),
                unread: status.unread.or(before.and_then(|b| b.unread)),
            },
        );
        stored_folders.push(ImapFolder {
            id: id.clone(),
            name: folder.name.to_owned(),
            role: folder.role.map(str::to_owned),
            uid_validity: status.uid_validity,
        });
    }

    // Auch gemeldete, deren Eintrag inzwischen fehlt: Dann heißt jetzt ein anderer so.
    let before: BTreeSet<&String> = known
        .iter()
        .map(|folder| &folder.id)
        .chain(last.folders.keys())
        .collect();
    let mut gone = Vec::new();
    for id in before {
        if now.folders.contains_key(id) {
            continue;
        }
        match last.folders.get(id) {
            // Vielleicht steht er in der Zeile, die sich nicht lesen ließ.
            Some(before) if incomplete => {
                now.folders.insert(id.clone(), before.clone());
            }
            _ if incomplete => {}
            _ => gone.push(id.clone()),
        }
    }
    db::store_imap_folders(db, account_id, &stored_folders, &gone)
        .await
        .map_err(stored)?;

    let mut changes: Vec<Change<MailFolder>> =
        gone.into_iter().map(|id| Change::Removed { id }).collect();
    for (id, folder) in &now.folders {
        if last.folders.get(id) != Some(folder) {
            changes.push(Change::Upsert(MailFolder {
                id: id.clone(),
                parent_id: Some(folder.parent.clone()),
                display_name: Some(folder.label.clone()),
                is_hidden: Some(folder.hidden),
                child_count: None,
                total_count: folder.total.map(i64::from),
                unread_count: folder.unread.map(i64::from),
            }));
        }
    }
    let cursor = serde_json::to_string(&now).expect("einfache Typen lassen sich schreiben");
    Ok(Page {
        changes,
        next: Next::Done(cursor),
    })
}

/// Fragt den Stand einzeln ab: immer von neuen Ordnern, Posteingang und Gesendet, von
/// den übrigen reihum. Gibt zurück, wo es das nächste Mal weitergeht.
async fn ask_status(
    talk: &mut Talk<'_>,
    folders: &mut [Listed],
    known: &[ImapFolder],
    start: usize,
) -> Result<usize, ImapError> {
    let mut open: Vec<&mut Listed> = folders.iter_mut().filter(|f| !f.container).collect();
    let count = open.len();
    let start = if start < count { start } else { 0 };
    let in_turn = |at: usize| (at + count - start) % count < STATUS_PER_RUN;
    for (at, folder) in open.iter_mut().enumerate() {
        let before = known.iter().find(|k| k.name == folder.name);
        let always = before.is_none_or(|k| matches!(k.role.as_deref(), Some(INBOX | SENT_ITEMS)));
        if !always && !in_turn(at) {
            continue;
        }
        let command = Command::new("STATUS")
            .string(&folder.name)
            .raw("(MESSAGES UNSEEN UIDVALIDITY)");
        match talk.ask(command).await {
            // Der Server nennt den Namen vielleicht anders geschrieben; gefragt ist nur einer.
            Ok(reply) => folder.status = read_status(&reply).into_values().next(),
            // Den Ordner gibt es, nur seine Zähler nicht.
            Err(ImapError::Refused { .. } | ImapError::NotUnderstood(_)) => {}
            Err(e) => return Err(e),
        }
    }
    Ok((start + STATUS_PER_RUN) % count.max(1))
}

/// Gibt jedem Ordner seine ID. Ein umbenannter behält sie: Verschwindet ein Name und
/// taucht zugleich ein neuer mit derselben UIDVALIDITY auf, ist es derselbe Ordner. Das
/// gilt nur, wo der Server sie nicht mehrfach vergibt.
fn identify<'a>(folders: &'a [Listed], known: &[ImapFolder]) -> HashMap<&'a str, String> {
    let validity = |folder: &Listed| folder.status.and_then(|s| s.uid_validity);
    let is_new = |folder: &Listed| !known.iter().any(|k| k.name == folder.name);
    let is_gone = |before: &ImapFolder| !folders.iter().any(|f| f.name == before.name);
    let renamed = |folder: &Listed| {
        let number = Some(validity(folder)?);
        let new = folders
            .iter()
            .filter(|f| is_new(f) && validity(f) == number);
        let mut before = known.iter().filter(|k| k.uid_validity == number);
        let only = before.next().filter(|k| is_gone(k))?;
        (before.next().is_none() && new.count() == 1).then(|| only.id.clone())
    };
    let id = |folder: &Listed| {
        let known = known.iter().find(|k| k.name == folder.name);
        let known = known.map(|k| k.id.clone());
        known.or_else(|| renamed(folder)).unwrap_or_else(new_id)
    };
    folders.iter().map(|f| (f.name.as_str(), id(f))).collect()
}

pub(super) fn stored(e: sqlx::Error) -> ProviderError {
    ProviderError::Unavailable(e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str, attributes: &[NameAttribute<'_>]) -> Listed {
        Listed::new(name, Some("/"), attributes)
    }

    /// Label, Elternordner und Rolle; ausgeblendete in Klammern.
    fn outline(folders: &[Listed], gmail: bool) -> Vec<String> {
        let mut lines: Vec<String> = arrange(folders, gmail)
            .iter()
            .map(|f| {
                let mut line = f.label.clone();
                if let Some(parent) = f.parent {
                    line = format!("{parent} > {line}");
                }
                if let Some(role) = f.role {
                    line = format!("{line} = {role}");
                }
                if f.hidden { format!("({line})") } else { line }
            })
            .collect();
        lines.sort();
        lines
    }

    #[test]
    fn gmail_shows_its_folders_on_top_and_hides_the_duplicates() {
        let folders = [
            folder("INBOX", &[]),
            folder("Rechnungen", &[]),
            folder("[Gmail]", &[NameAttribute::NoSelect]),
            folder("[Gmail]/Alle Nachrichten", &[NameAttribute::All]),
            folder("[Gmail]/Entw&APw-rfe", &[NameAttribute::Drafts]),
            folder("[Gmail]/Gesendet", &[NameAttribute::Sent]),
            folder("[Gmail]/Markiert", &[NameAttribute::Flagged]),
            folder(
                "[Gmail]/Wichtig",
                &[NameAttribute::Extension("\\Important".into())],
            ),
        ];
        assert_eq!(
            outline(&folders, true),
            [
                "(Alle Nachrichten = archive)",
                "([Gmail] > Markiert)",
                "([Gmail] > Wichtig)",
                "Entwürfe = drafts",
                "Gesendet = sentitems",
                "Posteingang = inbox",
                "Rechnungen",
            ]
        );
    }

    #[test]
    fn folders_below_the_inbox_are_a_hierarchy_only_if_some_are_not() {
        let dotted = |name| Listed::new(name, Some("."), &[]);
        let all_below = [
            dotted("INBOX"),
            dotted("INBOX.Sent"),
            dotted("INBOX.Projekte"),
            dotted("INBOX.Projekte.Garten"),
        ];
        assert_eq!(
            outline(&all_below, false),
            [
                "INBOX.Projekte > Garten",
                "Posteingang = inbox",
                "Projekte",
                "Sent = sentitems",
            ]
        );
        let mixed = [dotted("INBOX"), dotted("INBOX.Projekte"), dotted("Verein")];
        assert_eq!(
            outline(&mixed, false),
            ["INBOX > Projekte", "Posteingang = inbox", "Verein"]
        );
    }

    #[test]
    fn names_decide_only_where_the_server_is_silent() {
        let folders = [
            folder("INBOX", &[]),
            folder("Sent", &[]),
            folder("Gesendete Objekte", &[NameAttribute::Sent]),
            folder("Papierkorb", &[]),
            folder("Projekte", &[]),
            folder("Projekte/Archiv", &[]),
        ];
        assert_eq!(
            outline(&folders, false),
            [
                "Gesendete Objekte = sentitems",
                "Papierkorb = deleteditems",
                "Posteingang = inbox",
                "Projekte",
                "Projekte > Archiv",
                "Sent",
            ]
        );
    }

    #[test]
    fn empty_levels_vanish_and_missing_ones_stay_in_the_name() {
        let folders = [
            folder("INBOX", &[]),
            folder("Alt", &[NameAttribute::NoSelect]),
            folder("Kunden", &[NameAttribute::NoSelect]),
            folder("Kunden/Nord", &[]),
            folder("Verein/2026", &[]),
        ];
        assert_eq!(
            outline(&folders, false),
            [
                "Kunden",
                "Kunden > Nord",
                "Posteingang = inbox",
                "Verein/2026",
            ]
        );
    }

    #[test]
    fn a_renamed_folder_keeps_its_id_if_the_number_is_unique() {
        let known = |id: &str, name: &str, validity| ImapFolder {
            id: id.into(),
            name: name.into(),
            role: None,
            uid_validity: Some(validity),
        };
        let now = |name: &str, validity| Listed {
            status: Some(Status {
                uid_validity: Some(validity),
                ..Status::default()
            }),
            ..folder(name, &[])
        };
        let folders = [now("INBOX", 1), now("Neu", 2)];
        let ids = identify(&folders, &[known("a", "INBOX", 1), known("b", "Alt", 2)]);
        assert_eq!(ids["INBOX"], "a");
        assert_eq!(ids["Neu"], "b");

        // Derselbe Wert für alle Ordner sagt nichts.
        let folders = [now("INBOX", 1), now("Neu", 1)];
        let ids = identify(&folders, &[known("a", "INBOX", 1), known("b", "Alt", 1)]);
        assert_ne!(ids["Neu"], "b");
    }
}
