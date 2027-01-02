//! Änderungen am ganzen Postfach übernehmen: gelesen, markiert, verschoben, gelöscht, neu.
//!
//! Gmail führt darüber Buch (`history.list`), die ältesten Einträge zuerst. Daylane fragt vor
//! jedem Abgleich nach allem seit dem gemerkten Stand (`account.gmail_history_id`):
//!
//! 1. Alle Seiten lesen und je Mail zusammenfassen. Für jedes Label zählt der letzte Eintrag.
//!    Deshalb stimmt es auch, wenn die Mail erst nach dem Stand geholt wurde oder dieselben
//!    Einträge noch einmal kommen.
//! 2. An bekannten Mails gleich ändern, unbekannte vermerken (`db::CHANGED_MAIL`) und in
//!    derselben Transaktion den neuen Stand merken.
//! 3. Die vermerkten Mails holen, bei sehr vielen den Rest später.
//!
//! Reicht das Buch nicht weit genug zurück, gilt ab da der jetzige Stand. Was bis dahin
//! geschah, zeigen die Listen der Ordner und ein Vergleich ([`super::comparison`]).
//!
//! Neu ist, was ins Postfach kam (`messagesAdded`) und im Posteingang liegt, gleich ob es
//! hier, über die Liste eines Ordners oder über die Suche geholt wurde. Auch ein Import kommt so
//! ins Postfach; seine Mails sind älter als die Grenze der Regeln (`account.rules_since`).
//! Reichte das Buch nicht weit genug zurück, zeigt nur noch diese Grenze, was für Regeln neu ist
//! (`db::mark_missed_for_rules`).

use std::collections::{BTreeSet, HashMap, HashSet};

use serde::Deserialize;

use super::client::Progress;
use super::http::cost;
use super::messages::{self, Fetched, LIST_PAGE, Listed, SECTION, SECTION_COST};
use super::places::{Place, relabeled};
use super::{GoogleClient, stored};
use crate::db::{self, CHANGED_MAIL, MissingMail};
use crate::model::{MailboxChanges, Message};
use crate::provider::ProviderError;

/// So viele vermerkte Mails kommen auch dann gleich, wenn das Limit knapp ist.
const FEW: u32 = 10;
/// Bis zu so viele neue Mails auf einmal kommen ganz, mit Text, ebenso viele verschobene.
/// So viele passen auch in einen Abschnitt.
const WHOLE: usize = (SECTION * cost::METADATA / cost::FULL) as usize;

/// Übernimmt, was sich seit dem vorigen Mal geändert hat. Beim ersten Mal merkt es sich nur
/// den Stand; ab ihm zählt auch, was während des ersten Abgleichs geschieht.
pub(super) async fn follow(client: &GoogleClient) -> Result<MailboxChanges, ProviderError> {
    let (db, account_id) = (&client.db, client.account_id.as_str());
    let known = db::gmail_history_id(db, account_id).await.map_err(stored)?;
    let Some(start) = known else {
        let state = profile(client).await?.history_id;
        let mut conn = db.acquire().await.map_err(stored)?;
        db::set_gmail_history_id(&mut conn, account_id, &state)
            .await
            .map_err(stored)?;
        return Ok(MailboxChanges::default());
    };
    let labels = client.lock_labels().await;
    let mut done = match read(client, &start).await {
        Ok(history) => apply(client, history).await?,
        // So weit reicht das Buch nicht mehr zurück, auch nicht für das, was schon begonnen hat.
        Err(ProviderError::NotFound(_)) => {
            let state = profile(client).await?.history_id;
            *client.progress() = Progress::default();
            db::restart_gmail_lists(db, account_id, &state, messages::BEGUN)
                .await
                .map_err(stored)?;
            MailboxChanges::default()
        }
        Err(e) => return Err(e),
    };
    drop(labels);
    report_found(client, &mut done).await.map_err(stored)?;
    match fetch_noted(client).await {
        Ok(mails) => store(client, mails, &mut done).await.map_err(stored)?,
        Err(e) if done.is_empty() => return Err(e),
        // Was schon übernommen ist, soll die Oberfläche erfahren. Die Mails bleiben vermerkt.
        Err(_) => {}
    }
    Ok(done)
}

/// Das Postfach, wie es gerade ist.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Profile {
    pub history_id: String,
    #[serde(default)]
    pub messages_total: u64,
}

pub(super) async fn profile(client: &GoogleClient) -> Result<Profile, ProviderError> {
    client.get(cost::PROFILE, &["profile"], &[]).await
}

// ---------- Lesen ----------

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HistoryPage {
    #[serde(default)]
    history: Vec<Record>,
    next_page_token: Option<String>,
    history_id: String,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Record {
    messages_added: Vec<Entry>,
    messages_deleted: Vec<Entry>,
    labels_added: Vec<Entry>,
    labels_removed: Vec<Entry>,
}

/// Von der Mail nennt Gmail hier meist nur die IDs.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    message: Listed,
    /// Nur bei Labels.
    #[serde(default)]
    label_ids: Vec<String>,
}

/// Was mit einer Mail geschah.
#[derive(Debug, Default)]
pub(super) struct MailChange {
    id: String,
    /// Ihre Unterhaltung, sofern Gmail sie nennt.
    thread_id: Option<String>,
    /// Sie kam ins Postfach.
    is_new: bool,
    /// Sie ist endgültig gelöscht.
    pub is_gone: bool,
    /// Ob sie das Label nun trägt.
    labels: HashMap<String, bool>,
}

/// Alle Änderungen seit einem Stand, je Mail zusammengefasst.
#[derive(Debug, Default)]
pub(super) struct History {
    /// In der Reihenfolge, in der die Mails zuerst vorkamen.
    mails: Vec<MailChange>,
    positions: HashMap<String, usize>,
    /// Ab hier geht es beim nächsten Mal weiter.
    state: String,
}

impl History {
    pub fn of(&self, id: &str) -> Option<&MailChange> {
        self.positions.get(id).map(|at| &self.mails[*at])
    }

    /// Mails, die es noch gibt und die seit dem Stand ins Postfach oder unter die Gesendeten kamen;
    /// mit `thread_id` nur die dieser Unterhaltung.
    pub fn arrived_in(&self, thread_id: Option<&str>) -> Vec<String> {
        // Fehlt die Angabe, zeigt es die Mail selbst.
        let belongs = |mail: &MailChange| {
            let (wanted, known) = (thread_id, mail.thread_id.as_deref());
            wanted.is_none() || known.is_none() || known == wanted
        };
        let arrived = self.mails.iter().filter(|mail| {
            let has_arrived = mail.is_new || mail.labels.get(Place::Sent.id()) == Some(&true);
            !mail.is_gone && has_arrived && belongs(mail)
        });
        arrived.map(|mail| mail.id.clone()).collect()
    }

    fn mail(&mut self, Listed { id, thread_id }: Listed) -> &mut MailChange {
        let position = *self.positions.entry(id).or_insert_with_key(|id| {
            self.mails.push(MailChange {
                id: id.clone(),
                ..MailChange::default()
            });
            self.mails.len() - 1
        });
        let mail = &mut self.mails[position];
        mail.thread_id = thread_id.or(mail.thread_id.take());
        mail
    }

    fn add(&mut self, record: Record) {
        for entry in record.messages_added {
            self.mail(entry.message).is_new = true;
        }
        for (entries, has) in [(record.labels_added, true), (record.labels_removed, false)] {
            for entry in entries {
                let labels = entry.label_ids.into_iter().map(|label| (label, has));
                self.mail(entry.message).labels.extend(labels);
            }
        }
        for entry in record.messages_deleted {
            self.mail(entry.message).is_gone = true;
        }
    }
}

pub(super) async fn read(client: &GoogleClient, start: &str) -> Result<History, ProviderError> {
    let mut history = History::default();
    let mut token: Option<String> = None;
    loop {
        let mut query = vec![("startHistoryId", start), ("maxResults", LIST_PAGE)];
        query.extend(token.as_deref().map(|token| ("pageToken", token)));
        let page: HistoryPage = client.get(cost::HISTORY, &["history"], &query).await?;
        // Der Stand der ersten Seite: Was beim Blättern noch geschieht, fehlt den übrigen
        // vielleicht. Doppelt schadet es nicht.
        if token.is_none() {
            history.state = page.history_id;
        }
        for record in page.history {
            history.add(record);
        }
        token = page.next_page_token;
        if token.is_none() {
            return Ok(history);
        }
    }
}

// ---------- Übernehmen ----------

impl MailChange {
    /// Die Labels der Mail nach der Änderung.
    pub fn applied_to(&self, labels: &BTreeSet<String>) -> BTreeSet<String> {
        let mut labels = labels.clone();
        for (label, has) in &self.labels {
            if *has {
                labels.insert(label.clone());
            } else {
                labels.remove(label);
            }
        }
        labels
    }

    /// Ob die Änderung etwas über dieses Label sagt.
    pub fn mentions(&self, label: &str) -> bool {
        self.labels.contains_key(label)
    }

    /// Ob eine unbekannte Mail durch die Änderung auf eine der Listen gekommen sein kann, die in
    /// `listed` stehen: die eines Platzes oder eines eigenen Labels.
    fn joins(&self, listed: &HashSet<String>) -> bool {
        let added = self.labels.iter().filter(|(_, is_added)| **is_added);
        let mut own = added.filter(|(label, _)| Place::of_folder(label).is_none());
        own.any(|(label, _)| listed.contains(label))
            || self.new_places().iter().any(|p| listed.contains(p.id()))
    }

    /// Wo eine unbekannte Mail jetzt liegen kann, wenn sie ihren Platz gewechselt hat.
    fn new_places(&self) -> Vec<Place> {
        let with = |has: bool| self.labels.iter().filter(move |(_, now)| **now == has);
        let added = with(true).map(|(label, _)| label.clone()).collect();
        let place = Place::of_mail(&added);
        if place != Place::Archive {
            return vec![place];
        }
        let left: Vec<Place> = with(false)
            .filter_map(|(label, _)| Place::of_folder(label))
            .collect();
        let others = Place::ALL.into_iter().filter(|place| !left.contains(place));
        if left.is_empty() {
            Vec::new()
        } else {
            others.collect()
        }
    }
}

/// Speichert die Änderungen und den neuen Stand, alles oder nichts.
async fn apply(client: &GoogleClient, history: History) -> Result<MailboxChanges, ProviderError> {
    let (db, account_id) = (&client.db, client.account_id.as_str());
    let ids: Vec<&str> = history.mails.iter().map(|mail| mail.id.as_str()).collect();
    let known = db::labels_of_messages(db, account_id, &ids)
        .await
        .map_err(stored)?;
    let noted = db::noted_mail(db, account_id, &ids).await.map_err(stored)?;
    let listed = db::listed_mail(db, account_id).await.map_err(stored)?;
    let wanted = unknown_mail(client, &history, &listed, |id| {
        known.contains_key(id) || noted.contains_key(id)
    })
    .await?;

    let save = async {
        let mut done = MailboxChanges::default();
        let mut tx = db::begin_write(db).await?;
        for mail in &history.mails {
            let id = mail.id.as_str();
            let labels = known.get(id);
            if mail.is_gone {
                db::delete_message_anywhere(&mut tx, account_id, id).await?;
                db::forget_missing_mail(&mut tx, account_id, id).await?;
                done.changed += usize::from(labels.is_some());
            } else if let Some(before) = labels {
                let labels = mail.applied_to(before);
                let has_changed = labels != *before;
                let message = relabeled(id.to_owned(), labels);
                if has_changed {
                    // Inzwischen lokal gelöscht, etwa beim Öffnen: Gmail kennt sie nicht mehr.
                    if !db::relabel_message(&mut tx, account_id, &message).await? {
                        continue;
                    }
                    done.changed += 1;
                }
                // Über die Liste eines Ordners oder die Suche geholt, seit dem vorigen Mal: Der
                // Vermerk steht noch. Ohne ihn hat sie sich schon gemeldet.
                if mail.is_new && noted.contains_key(id) {
                    db::forget_missing_mail(&mut tx, account_id, id).await?;
                    arrived(&mut tx, account_id, &message, true, &mut done).await?;
                }
            } else if let Some(noted) = noted.get(id)
                && (mail.is_new || mail.joins(&listed))
                && !noted.is_unreadable
            {
                // Sie geht nun vor: Sonst käme sie erst, wenn ihr bisheriger Ordner so weit ist.
                let mail = MissingMail {
                    id: id.to_owned(),
                    has_attachments: noted.has_attachments,
                    is_new: mail.is_new || noted.is_new,
                };
                db::note_changed_mail(&mut tx, account_id, &mail).await?;
            }
        }
        for mail in &wanted {
            db::note_changed_mail(&mut tx, account_id, mail).await?;
        }
        db::set_gmail_history_id(&mut tx, account_id, &history.state).await?;
        tx.commit().await?;
        Ok(done)
    };
    save.await.map_err(stored)
}

/// Die Mails, die zu holen sind: neue und solche, die auf eine der Listen `listed` kamen, die
/// Daylane schon kennt oder gerade liest; an ihrer Stelle ist es dort vielleicht schon vorbei.
/// Die übrigen bringt später die Liste ihres Ordners oder Labels.
async fn unknown_mail(
    client: &GoogleClient,
    history: &History,
    listed: &HashSet<String>,
    is_known: impl Fn(&str) -> bool,
) -> Result<Vec<MissingMail>, ProviderError> {
    let mut wanted: Vec<MissingMail> = history
        .mails
        .iter()
        .filter(|mail| !mail.is_gone && !is_known(&mail.id))
        .filter(|mail| mail.is_new || mail.joins(listed))
        .map(|mail| MissingMail {
            id: mail.id.clone(),
            has_attachments: None,
            is_new: mail.is_new,
        })
        .collect();
    // Einige wenige kommen ganz, dann zeigt ihr Aufbau, ob sie Anhänge haben. Bei vielen ist es
    // billiger, Gmail nach allen Mails mit Anhang zu fragen.
    let is_many = |is_new| wanted.iter().filter(|mail| mail.is_new == is_new).count() > WHOLE;
    let (many_new, many_moved) = (is_many(true), is_many(false));
    if many_new || many_moved {
        // Neue stehen oben. Eine verschobene kann alt sein und weit unten stehen.
        let pages = if many_moved {
            usize::MAX
        } else {
            wanted.len().div_ceil(messages::LIST_PAGE_SIZE)
        };
        let everywhere = vec![("includeSpamTrash", "true")];
        let with_attachments = messages::with_attachments(client, &everywhere, pages).await?;
        for mail in &mut wanted {
            if if mail.is_new { many_new } else { many_moved } {
                mail.has_attachments = Some(with_attachments.contains(&mail.id));
            }
        }
    }
    Ok(wanted)
}

/// Vermerkte Mails, die eine Suche schon geholt hat, kommen nicht noch einmal. Galten sie als
/// neu, melden sie sich jetzt.
async fn report_found(client: &GoogleClient, done: &mut MailboxChanges) -> sqlx::Result<()> {
    let account_id = client.account_id.as_str();
    let mut tx = db::begin_write(&client.db).await?;
    for (message, is_new) in db::take_found_mail(&mut tx, account_id).await? {
        arrived(&mut tx, account_id, &message, is_new, done).await?;
    }
    tx.commit().await
}

// ---------- Holen ----------

async fn fetch_noted(client: &GoogleClient) -> Result<Vec<Fetched>, ProviderError> {
    let has_spare = client.budget.has_spare(SECTION_COST);
    let limit = if has_spare { SECTION } else { FEW };
    let mut wanted = db::next_missing_mail(&client.db, &client.account_id, CHANGED_MAIL, limit)
        .await
        .map_err(stored)?;
    let mut left = SECTION * cost::METADATA;
    let affordable = wanted.iter().take_while(|mail| {
        let rest = left.checked_sub(messages::fetch_cost(mail));
        left = rest.unwrap_or_default();
        rest.is_some()
    });
    let affordable = affordable.count();
    wanted.truncate(affordable);
    messages::fetch(client, wanted).await
}

async fn store(
    client: &GoogleClient,
    mails: Vec<Fetched>,
    done: &mut MailboxChanges,
) -> sqlx::Result<()> {
    if mails.is_empty() {
        return Ok(());
    }
    let account_id = client.account_id.as_str();
    let mut tx = db::begin_write(&client.db).await?;
    for mail in &mails {
        let message = &mail.message;
        db::upsert_synced_message(&mut tx, account_id, message).await?;
        db::forget_missing_mail(&mut tx, account_id, &message.id).await?;
        if let Some(body) = &mail.body {
            db::store_message_body(&mut *tx, account_id, &message.id, body).await?;
        }
        arrived(&mut tx, account_id, message, mail.is_new, done).await?;
    }
    tx.commit().await?;
    done.changed += mails.len();
    Ok(())
}

/// Eine Mail ist gespeichert, `is_new`, wenn sie gerade ins Postfach kam. Neu ist sie nur im
/// Posteingang.
async fn arrived(
    conn: &mut sqlx::SqliteConnection,
    account_id: &str,
    message: &Message,
    is_new: bool,
    done: &mut MailboxChanges,
) -> sqlx::Result<()> {
    if !is_new {
        db::mark_missed_for_rules(conn, account_id, &message.id).await?;
    } else if message.folder_id == Place::Inbox.id()
        && db::is_recent(conn, account_id, message.received_at.as_deref()).await?
    {
        db::mark_for_rules(conn, account_id, &message.id).await?;
        done.new_in_inbox.push(message.id.clone());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn history(records: serde_json::Value) -> History {
        let page = json!({ "history": records, "historyId": "7" });
        let page: HistoryPage = serde_json::from_value(page).unwrap();
        let mut history = History::default();
        page.history.into_iter().for_each(|r| history.add(r));
        history
    }

    fn labels(kind: &str, labels: &[&str]) -> serde_json::Value {
        json!({ kind: [{ "message": { "id": "m", "threadId": "t" }, "labelIds": labels }] })
    }

    #[test]
    fn the_last_entry_of_a_label_counts() {
        let history = history(json!([
            { "id": "1", "messages": [{ "id": "nur-hier" }] },
            labels("labelsAdded", &["STARRED", "Label_1"]),
            labels("labelsRemoved", &["STARRED", "UNREAD"]),
            labels("labelsAdded", &["UNREAD"]),
        ]));
        assert_eq!(history.mails.len(), 1);
        let after = |labels: &[&str]| {
            let labels = labels.iter().map(|l| (*l).to_owned()).collect();
            let after = history.mails[0].applied_to(&labels);
            after.into_iter().collect::<Vec<_>>().join(" ")
        };
        // Gleich, ob die Mail vor oder nach den ersten Einträgen geholt wurde.
        assert_eq!(after(&["INBOX", "UNREAD"]), "INBOX Label_1 UNREAD");
        assert_eq!(after(&["INBOX", "STARRED"]), "INBOX Label_1 UNREAD");
        assert_eq!(after(&["INBOX", "Label_1"]), "INBOX Label_1 UNREAD");
    }

    #[test]
    fn an_unknown_mail_matters_where_it_moved_to() {
        let places = |records| history(records).mails[0].new_places();
        assert!(places(json!([labels("labelsAdded", &["STARRED", "Label_1"])])).is_empty());
        assert!(places(json!([labels("labelsRemoved", &["UNREAD"])])).is_empty());
        let back = json!([
            labels("labelsRemoved", &["TRASH"]),
            labels("labelsAdded", &["INBOX"]),
        ]);
        assert_eq!(places(back), [Place::Inbox]);
        let left = places(json!([labels("labelsRemoved", &["SPAM"])]));
        assert_eq!(left.len(), 5);
        assert!(left.contains(&Place::Archive) && !left.contains(&Place::Spam));
    }
}
