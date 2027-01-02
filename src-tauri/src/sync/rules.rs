//! Wendet die Mail-Regeln an: auf neue Mails im Posteingang und auf Wunsch
//! auf vorhandene, und nimmt zurück, was sie getan haben.
//!
//! Der Abgleich merkt neue Mails in derselben Transaktion vor, in der er sie
//! speichert (`db::mark_for_rules`); hier werden sie abgearbeitet. Die Aktionen
//! gehen über dieselbe Outbox wie von Hand ausgelöste (`mail_ops`), damit
//! gelten für sie auch Wiederholung, Ablehnung und Offline-Betrieb.
//!
//! Vormerkung, Aktionen und Protokoll (`rule_log`) einer Mail stehen in einer
//! Transaktion: Jede neue Mail wird genau einmal sortiert, was jemand danach
//! von Hand ändert, bleibt, und zu jeder Änderung steht da, woher sie kam.
//!
//! Hängt die Entscheidung am Mailtext, wird er vorher geholt. Klappt das nicht,
//! bleibt die Mail vorgemerkt und unverändert. Regeln mit Wartezeit merken sich
//! neue Mails (`rule_wait`) und kommen später an die Reihe.

use std::collections::HashSet;

use sqlx::SqliteConnection;

use super::mail_ops::queue_one;
use super::{SyncError, mail_plan, message_body};
use crate::db::{self, Db, NewRuleLog};
use crate::model::{MailOp, Message};
use crate::provider::{MailProvider, ProviderError};
use crate::rules::{
    BodyText, Facts, Known, Missing, Moment, Outcome, Rule, Step, Targets, evaluate,
};

/// In diese Ordner sortiert keine Regel.
const FORBIDDEN_ROLES: &[&str] = &["inbox", "drafts", "outbox"];

/// Diese Ordner räumt keine Regel auf: Eigenes, Junk und schon Gelöschtes.
const UNSORTED_ROLES: &[&str] = &["drafts", "outbox", "sentitems", "junkemail", "deleteditems"];

/// Die Ordner des Kontos als Ziele für Regeln.
pub async fn rule_targets(db: &Db, account_id: &str) -> sqlx::Result<Targets> {
    let entries = db::list_folder_entries(db, account_id).await?;
    let entry = |name: &str| {
        entries
            .iter()
            .find(|e| e.well_known_name.as_deref() == Some(name))
    };
    let role = |name: &str| entry(name).map(|e| e.folder.id.clone());
    let trashed = db::trashed_folders(&entries);
    Ok(Targets {
        archive: role("archive"),
        trash: role("deleteditems"),
        trash_name: entry("deleteditems")
            .and_then(|e| e.shown_name())
            .map(str::to_owned),
        forbidden: FORBIDDEN_ROLES.iter().filter_map(|r| role(r)).collect(),
        folders: entries
            .iter()
            .map(|e| e.folder.id.clone())
            .filter(|id| !trashed.contains(id))
            .collect::<HashSet<_>>(),
        trashed,
    })
}

/// Lassen sich die Mails dieses Ordners mit Regeln aufräumen?
pub async fn is_sortable(db: &Db, account_id: &str, folder_id: &str) -> sqlx::Result<bool> {
    let entries = db::list_folder_entries(db, account_id).await?;
    Ok(entries.iter().any(|e| {
        e.folder.id == folder_id
            && e.well_known_name
                .as_deref()
                .is_none_or(|r| !UNSORTED_ROLES.contains(&r))
    }))
}

/// Die Regeln mit allem, was ihre Auswertung braucht.
pub struct Sorter {
    account_id: String,
    known: Known,
    pub rules: Vec<Rule>,
    pub targets: Targets,
}

/// Was die Regeln an einer Mail ändern würden und warum.
struct Verdict<'a> {
    outcome: Outcome<'a>,
    steps: Vec<Step>,
}

/// Was Bedingungen außer der Mail selbst kennen müssen.
pub async fn load_known(db: &Db, account_id: &str, own_address: &str) -> sqlx::Result<Known> {
    Ok(Known {
        own_address: own_address.to_owned(),
        contacts: db::contact_addresses(db, account_id).await?,
        senders: db::sender_groups(db, account_id)
            .await?
            .into_iter()
            .map(|s| (s.address, s.is_person))
            .collect(),
    })
}

/// Antwort auf eine Frage nach einer Mail: erst ohne ihren Text, und nur wenn
/// er entscheidet und lokal da ist, noch einmal mit ihm.
pub async fn with_local_body<T>(
    conn: &mut SqliteConnection,
    account_id: &str,
    message: &Message,
    known: &Known,
    ask: impl Fn(&Facts) -> Result<T, Missing>,
) -> sqlx::Result<Result<T, Missing>> {
    let facts = Facts {
        message,
        body: None,
        known,
    };
    let answer = ask(&facts);
    if !matches!(answer, Err(Missing::Body)) {
        return Ok(answer);
    }
    let text = db::plain_body(conn, account_id, &message.id).await?;
    Ok(match text.as_deref().map(BodyText::new) {
        Some(body) => ask(&Facts {
            body: Some(&body),
            ..facts
        }),
        None => answer,
    })
}

impl Sorter {
    pub async fn load(db: &Db, account_id: &str, own_address: &str) -> sqlx::Result<Self> {
        Ok(Self {
            account_id: account_id.to_owned(),
            known: load_known(db, account_id, own_address).await?,
            rules: db::mail_rules(db, account_id).await?,
            targets: rule_targets(db, account_id).await?,
        })
    }

    /// Nur noch diese Regel, auch wenn sie pausiert; `false`, wenn es sie nicht gibt.
    pub fn restrict_to(&mut self, rule_id: &str) -> bool {
        self.rules.retain(|r| r.id == rule_id);
        for rule in &mut self.rules {
            rule.enabled = true;
        }
        !self.rules.is_empty()
    }

    /// Fragt eine aktive Regel nach Kontakten, die noch nie geladen wurden?
    pub fn lacks_contacts(&self) -> bool {
        self.known.contacts.is_none()
            && self
                .rules
                .iter()
                .filter(|r| r.enabled)
                .filter_map(|r| r.definition.as_ref())
                .any(|d| d.asks_for_contacts())
    }

    async fn judge(
        &self,
        conn: &mut SqliteConnection,
        message: &Message,
        moment: Moment,
    ) -> sqlx::Result<Result<Verdict<'_>, Missing>> {
        with_local_body(conn, &self.account_id, message, &self.known, |facts| {
            let outcome =
                evaluate(&self.rules, facts, &self.targets, moment)?.effective(facts.message);
            let steps = outcome.steps(facts);
            Ok(Verdict { outcome, steps })
        })
        .await
    }

    /// Steht fest, was mit der Mail geschieht? Holt dafür nötigenfalls ihren Text.
    async fn decidable<P: MailProvider>(
        &self,
        texts: &mut Texts<'_, P>,
        message: &Message,
        moment: Moment,
    ) -> sqlx::Result<bool> {
        // Die Verbindung wieder hergeben, bevor der Abruf eine braucht.
        let missing = {
            let mut conn = texts.db.acquire().await?;
            self.judge(&mut conn, message, moment).await?.err()
        };
        match missing {
            None => Ok(true),
            Some(Missing::Contacts) => Ok(false),
            Some(Missing::Body) => texts.fetch(&message.id).await,
        }
    }

    /// Führt aus, was für eine Mail herauskam, und hält fest, was sich änderte.
    /// `run_id` ist der Lauf über vorhandene Mails, zu dem sie gehört.
    async fn sort(
        &self,
        conn: &mut SqliteConnection,
        message: &Message,
        Verdict { outcome, steps }: &Verdict<'_>,
        run_id: Option<&str>,
        next_id: &mut impl FnMut() -> String,
    ) -> sqlx::Result<bool> {
        if !outcome.changes() {
            return Ok(false);
        }
        let account_id = &self.account_id;
        if outcome.destination.is_some() {
            mail_plan::clear(conn, account_id, message, &mut *next_id).await?;
        }
        let added: Vec<String> = outcome
            .categorized_by
            .iter()
            .map(|&(_, c)| c.to_owned())
            .collect();
        let ops = [
            outcome.read_by.map(|_| MailOp::SetRead { is_read: true }),
            outcome
                .flagged_by
                .map(|_| MailOp::SetFlag { flagged: true }),
            (!added.is_empty()).then(|| MailOp::Categorize {
                add: added.clone(),
                remove: vec![],
            }),
            outcome.destination.map(|id| MailOp::Move {
                destination_id: id.to_owned(),
            }),
        ];
        queue_all(conn, account_id, &message.id, ops, next_id).await?;
        // Archiviert liegt eine Mail an sich selbst bei Gmail unter den gesendeten. Wer die
        // Regel zurücknimmt, findet sie nur dort.
        let now_in = match outcome.destination {
            Some(_) => db::find_message(conn, account_id, &message.id).await?,
            None => None,
        };
        let entry = NewRuleLog {
            message_id: &message.id,
            run_id,
            steps,
            from_folder: &message.folder_id,
            to_folder: now_in.as_ref().map(|m| m.folder_id.as_str()),
            marked_read: outcome.read_by.is_some(),
            flagged: outcome.flagged_by.is_some(),
            added_categories: &added,
        };
        db::insert_rule_log(conn, account_id, &entry).await?;
        Ok(true)
    }
}

/// Reiht mehrere Änderungen an einer Mail ein.
async fn queue_all(
    conn: &mut SqliteConnection,
    account_id: &str,
    message_id: &str,
    ops: impl IntoIterator<Item = Option<MailOp>>,
    next_id: &mut impl FnMut() -> String,
) -> sqlx::Result<()> {
    for op in ops.into_iter().flatten() {
        // Jedes Mal neu lesen: Die Zähler der Ordner hängen am Stand davor.
        if let Some(message) = db::find_message(conn, account_id, message_id).await? {
            queue_one(conn, account_id, &next_id(), &message, op).await?;
        }
    }
    Ok(())
}

/// Holt Mailtexte, die eine Regel braucht. Nach einem Ausfall fragt er in
/// diesem Lauf nicht weiter; ein Fehler bei nur einer Mail hält die übrigen
/// nicht auf.
struct Texts<'a, P> {
    db: &'a Db,
    provider: &'a P,
    account_id: &'a str,
    down: bool,
}

impl<P: MailProvider> Texts<'_, P> {
    /// `true`, wenn der Text jetzt lokal da ist.
    async fn fetch(&mut self, message_id: &str) -> sqlx::Result<bool> {
        if self.down {
            return Ok(false);
        }
        match message_body(self.db, self.provider, self.account_id, message_id).await {
            Ok(body) => Ok(body.is_some()),
            Err(SyncError::Db(e)) => Err(e),
            Err(SyncError::Provider(e)) => {
                self.down = is_outage(&e);
                Ok(false)
            }
        }
    }
}

/// Betrifft der Fehler alle Mails und nicht nur die eine?
pub fn is_outage(error: &ProviderError) -> bool {
    match error {
        ProviderError::Network(_)
        | ProviderError::Throttled { .. }
        | ProviderError::Auth(_)
        | ProviderError::Unauthorized(_)
        | ProviderError::Unavailable(_)
        | ProviderError::NoAccess => true,
        ProviderError::Reset
        | ProviderError::Forbidden(_)
        | ProviderError::NotFound(_)
        | ProviderError::Conflict(_)
        | ProviderError::Rejected(_)
        | ProviderError::Declined(_)
        | ProviderError::Broken(_)
        | ProviderError::Unsupported
        | ProviderError::SendAsDenied
        | ProviderError::SendLimit { .. }
        | ProviderError::InvalidResponse(_) => false,
    }
}

/// Lässt die Regeln über alle vorgemerkten Mails laufen und danach die mit
/// Wartezeit über die Mails, bei denen sie zu `now` (Sekunden seit 1970)
/// vorbei ist. `own_address` ist die Adresse des Kontos, `next_id` liefert die
/// IDs der Änderungen. Gibt die Zahl der Mails zurück, an denen sich etwas ändert.
pub async fn run_rules<P: MailProvider>(
    db: &Db,
    provider: &P,
    account_id: &str,
    own_address: &str,
    now: i64,
    mut next_id: impl FnMut() -> String,
) -> sqlx::Result<usize> {
    let arrived = db::messages_for_rules(db, account_id).await?;
    let waiting = db::tidy_rule_waits(db, account_id).await?;
    if arrived.is_empty() && !waiting {
        return Ok(0);
    }
    let sorter = Sorter::load(db, account_id, own_address).await?;
    let inbox = db::well_known_folder(db, account_id, "inbox").await?;
    let mut texts = Texts {
        db,
        provider,
        account_id,
        down: false,
    };
    let in_inbox = |m: &Message| Some(&m.folder_id) == inbox.as_ref();
    let mut sorted = 0;
    for id in arrived {
        // Sonst schon von Hand weggeräumt.
        if let Some(message) = db::get_message(db, account_id, &id).await?.filter(in_inbox)
            && !sorter
                .decidable(&mut texts, &message, Moment::Arrival)
                .await?
        {
            continue;
        }
        let mut tx = db::begin_write(db).await?;
        db::unmark_for_rules(&mut tx, account_id, &id).await?;
        if let Some(message) = db::find_message(&mut tx, account_id, &id)
            .await?
            .filter(in_inbox)
        {
            let Ok(verdict) = sorter.judge(&mut tx, &message, Moment::Arrival).await? else {
                // Ohne Abschluss bleibt sie vorgemerkt.
                continue;
            };
            if sorter
                .sort(&mut tx, &message, &verdict, None, &mut next_id)
                .await?
            {
                sorted += 1;
            }
            if verdict.outcome.destination.is_none() {
                for rule in &verdict.outcome.later {
                    db::insert_rule_wait(&mut tx, account_id, &id, &rule.id).await?;
                }
            }
        }
        tx.commit().await?;
    }
    sorted += run_waiting(&mut texts, sorter, now, next_id).await?;
    Ok(sorted)
}

/// Wendet jede Regel mit Wartezeit auf die Mails an, bei denen sie vorbei ist.
/// Danach hat sie die Mail gesehen und lässt sie künftig in Ruhe.
async fn run_waiting<P: MailProvider>(
    texts: &mut Texts<'_, P>,
    mut sorter: Sorter,
    now: i64,
    mut next_id: impl FnMut() -> String,
) -> sqlx::Result<usize> {
    let Texts { db, account_id, .. } = *texts;
    let moment = Moment::At(now);
    let inbox = db::well_known_folder(db, account_id, "inbox").await?;
    let in_inbox = |m: &Message| Some(&m.folder_id) == inbox.as_ref();
    let mut sorted = 0;
    for rule in std::mem::take(&mut sorter.rules) {
        let wait = rule
            .definition
            .as_ref()
            .filter(|d| rule.enabled && d.problem(&sorter.targets).is_none())
            .and_then(|d| d.wait);
        let Some(wait) = wait else { continue };
        let overdue = db::overdue_for_rule(db, account_id, &rule.id, wait, now).await?;
        // Zu dieser Zeit gilt nur diese eine Regel.
        sorter.rules = vec![rule];
        for id in overdue {
            // Die vorige Regel kann sie gerade erst weggeräumt haben.
            let Some(message) = db::get_message(db, account_id, &id).await?.filter(in_inbox) else {
                continue;
            };
            if !sorter.decidable(texts, &message, moment).await? {
                continue;
            }
            let mut tx = db::begin_write(db).await?;
            if let Some(message) = db::find_message(&mut tx, account_id, &id)
                .await?
                .filter(in_inbox)
                && let Ok(verdict) = sorter.judge(&mut tx, &message, moment).await?
            {
                db::delete_rule_wait(&mut tx, account_id, &id, &sorter.rules[0].id).await?;
                if sorter
                    .sort(&mut tx, &message, &verdict, None, &mut next_id)
                    .await?
                {
                    sorted += 1;
                }
                tx.commit().await?;
            }
        }
    }
    Ok(sorted)
}

/// Eine vorhandene Mail, an der die Regeln etwas ändern würden.
#[derive(Debug)]
pub struct Candidate {
    pub message: Message,
    pub steps: Vec<Step>,
    /// Zielordner; `None`: Sie bleibt liegen.
    pub destination: Option<String>,
}

/// Was die Regeln an den Mails eines Ordners ändern würden.
#[derive(Debug, Default)]
pub struct Candidates {
    /// Geprüfte Mails.
    pub checked: usize,
    /// Eingeplante Mails, die deshalb liegen bleiben.
    pub planned: usize,
    /// Mails, bei denen der Text entscheidet, der noch nicht geladen ist.
    pub without_text: Vec<String>,
    /// Neueste zuerst.
    pub found: Vec<Candidate>,
}

/// Sucht im lokalen Stand eines Ordners, was die Regeln ändern würden. Wer
/// eine Mail eingeplant hat, will sie noch behalten; sie bleibt unberührt.
/// `now` sind Sekunden seit 1970; danach richten sich Wartezeiten.
pub async fn find_candidates(
    db: &Db,
    sorter: &Sorter,
    folder_id: &str,
    now: i64,
) -> sqlx::Result<Candidates> {
    let planned = db::planned_messages(db, &sorter.account_id).await?;
    let messages = db::list_messages(db, &sorter.account_id, folder_id, i64::MAX).await?;
    let mut conn = db.acquire().await?;
    let mut result = Candidates::default();
    for message in messages {
        if message.is_draft == Some(true) {
            continue;
        }
        result.checked += 1;
        let verdict = sorter.judge(&mut conn, &message, Moment::At(now)).await?;
        let Ok(Verdict { outcome, steps }) = verdict else {
            if !planned.contains(&message.id) {
                result.without_text.push(message.id);
            }
            continue;
        };
        if !outcome.changes() {
            continue;
        }
        if planned.contains(&message.id) {
            result.planned += 1;
            continue;
        }
        let destination = outcome.destination.map(str::to_owned);
        result.found.push(Candidate {
            message,
            steps,
            destination,
        });
    }
    Ok(result)
}

/// Wendet die Regeln auf vorhandene Mails des Ordners an, alle in einer
/// Transaktion. Was seit der Suche verschoben oder eingeplant wurde, bleibt,
/// ebenso, was sich ohne den Mailtext nicht entscheiden lässt.
/// Gibt die Zahl der geänderten Mails zurück.
pub async fn sort_existing(
    db: &Db,
    sorter: &Sorter,
    folder_id: &str,
    run_id: &str,
    message_ids: &[String],
    now: i64,
    mut next_id: impl FnMut() -> String,
) -> sqlx::Result<usize> {
    let mut tx = db::begin_write(db).await?;
    let planned = db::planned_messages(&mut *tx, &sorter.account_id).await?;
    let mut sorted = 0;
    for id in message_ids.iter().filter(|&id| !planned.contains(id)) {
        if let Some(message) = db::find_message(&mut tx, &sorter.account_id, id)
            .await?
            .filter(|m| m.folder_id == folder_id)
            && let Ok(verdict) = sorter.judge(&mut tx, &message, Moment::At(now)).await?
            && sorter
                .sort(&mut tx, &message, &verdict, Some(run_id), &mut next_id)
                .await?
        {
            sorted += 1;
        }
    }
    tx.commit().await?;
    Ok(sorted)
}

/// Nimmt Einträge des Protokolls zurück, alle in einer Transaktion. Mails, die
/// seitdem jemand verschoben oder zurückgesetzt hat, bleiben, wie sie sind.
/// Gibt die Zahl der zurückgenommenen Einträge zurück.
pub async fn undo(
    db: &Db,
    account_id: &str,
    entries: &[i64],
    mut next_id: impl FnMut() -> String,
) -> sqlx::Result<usize> {
    let mut tx = db::begin_write(db).await?;
    let mut undone = 0;
    for &id in entries {
        let Some(undo) = db::take_rule_undo(&mut tx, account_id, id).await? else {
            continue;
        };
        let ops = [
            undo.back_to
                .map(|destination_id| MailOp::Move { destination_id }),
            undo.marked_read
                .then_some(MailOp::SetRead { is_read: false }),
            undo.flagged.then_some(MailOp::SetFlag { flagged: false }),
            (!undo.added_categories.is_empty()).then_some(MailOp::Categorize {
                add: vec![],
                remove: undo.added_categories,
            }),
        ];
        queue_all(&mut tx, account_id, &undo.message_id, ops, &mut next_id).await?;
        undone += 1;
    }
    tx.commit().await?;
    Ok(undone)
}
