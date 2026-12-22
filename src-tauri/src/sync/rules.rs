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

use std::collections::HashSet;

use sqlx::SqliteConnection;

use super::mail_ops::queue_one;
use super::mail_plan;
use crate::db::{self, Db, NewRuleLog};
use crate::model::{MailOp, Message};
use crate::rules::{Outcome, Rule, Step, Targets, evaluate};

/// In diese Ordner sortiert keine Regel.
const FORBIDDEN_ROLES: &[&str] = &["inbox", "drafts", "outbox"];

/// Diese Ordner räumt keine Regel auf: Eigenes, Junk und schon Gelöschtes.
const UNSORTED_ROLES: &[&str] = &["drafts", "outbox", "sentitems", "junkemail", "deleteditems"];

/// Sperrt sofort zum Schreiben: Zwischen Lesen und Ändern kommt niemand dazwischen.
const WRITE: &str = "BEGIN IMMEDIATE";

/// Die Ordner des Kontos als Ziele für Regeln.
pub async fn rule_targets(db: &Db, account_id: &str) -> sqlx::Result<Targets> {
    let entries = db::list_folder_entries(db, account_id).await?;
    let role = |name: &str| {
        entries
            .iter()
            .find(|e| e.well_known_name.as_deref() == Some(name))
            .map(|e| e.folder.id.clone())
    };
    Ok(Targets {
        archive: role("archive"),
        trash: role("deleteditems"),
        forbidden: FORBIDDEN_ROLES.iter().filter_map(|r| role(r)).collect(),
        folders: entries
            .iter()
            .map(|e| e.folder.id.clone())
            .collect::<HashSet<_>>(),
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
    /// Adresse des Kontos.
    own_address: String,
    pub rules: Vec<Rule>,
    pub targets: Targets,
}

impl Sorter {
    pub async fn load(db: &Db, account_id: &str, own_address: &str) -> sqlx::Result<Self> {
        Ok(Self {
            account_id: account_id.to_owned(),
            own_address: own_address.to_owned(),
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

    fn outcome(&self, message: &Message) -> Outcome<'_> {
        evaluate(&self.rules, message, &self.own_address, &self.targets).effective(message)
    }

    /// Wendet die Regeln auf eine Mail an und hält fest, was sich änderte.
    /// `run_id` ist der Lauf über vorhandene Mails, zu dem sie gehört.
    async fn sort(
        &self,
        conn: &mut SqliteConnection,
        message: &Message,
        run_id: Option<&str>,
        next_id: &mut impl FnMut() -> String,
    ) -> sqlx::Result<bool> {
        let outcome = self.outcome(message);
        if !outcome.changes() {
            return Ok(false);
        }
        let account_id = &self.account_id;
        if outcome.destination.is_some() {
            mail_plan::clear(conn, account_id, message, &mut *next_id).await?;
        }
        let ops = [
            outcome.read_by.map(|_| MailOp::SetRead { is_read: true }),
            outcome
                .flagged_by
                .map(|_| MailOp::SetFlag { flagged: true }),
            outcome.destination.map(|id| MailOp::Move {
                destination_id: id.to_owned(),
            }),
        ];
        queue_all(conn, account_id, &message.id, ops, next_id).await?;
        let entry = NewRuleLog {
            message_id: &message.id,
            run_id,
            steps: &outcome.steps(message, &self.own_address),
            from_folder: &message.folder_id,
            to_folder: outcome.destination,
            marked_read: outcome.read_by.is_some(),
            flagged: outcome.flagged_by.is_some(),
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

/// Lässt die Regeln über alle vorgemerkten Mails laufen. `own_address` ist die
/// Adresse des Kontos, `next_id` liefert die IDs der Änderungen. Gibt die Zahl
/// der Mails zurück, an denen sich etwas ändert.
pub async fn run_rules(
    db: &Db,
    account_id: &str,
    own_address: &str,
    mut next_id: impl FnMut() -> String,
) -> sqlx::Result<usize> {
    let waiting = db::messages_for_rules(db, account_id).await?;
    if waiting.is_empty() {
        return Ok(0);
    }
    let sorter = Sorter::load(db, account_id, own_address).await?;
    let inbox = db::well_known_folder(db, account_id, "inbox").await?;
    let mut sorted = 0;
    for id in waiting {
        let mut tx = db.begin_with(WRITE).await?;
        db::unmark_for_rules(&mut tx, account_id, &id).await?;
        // Sonst schon von Hand weggeräumt.
        if let Some(message) = db::find_message(&mut tx, account_id, &id)
            .await?
            .filter(|m| Some(&m.folder_id) == inbox.as_ref())
            && sorter.sort(&mut tx, &message, None, &mut next_id).await?
        {
            sorted += 1;
        }
        tx.commit().await?;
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
    /// Neueste zuerst.
    pub found: Vec<Candidate>,
}

/// Sucht im lokalen Stand eines Ordners, was die Regeln ändern würden. Wer
/// eine Mail eingeplant hat, will sie noch behalten; sie bleibt unberührt.
pub async fn find_candidates(
    db: &Db,
    sorter: &Sorter,
    folder_id: &str,
) -> sqlx::Result<Candidates> {
    let planned = db::planned_messages(db, &sorter.account_id).await?;
    let mut result = Candidates::default();
    for message in db::list_messages(db, &sorter.account_id, folder_id, i64::MAX).await? {
        if message.is_draft == Some(true) {
            continue;
        }
        result.checked += 1;
        let outcome = sorter.outcome(&message);
        if !outcome.changes() {
            continue;
        }
        if planned.contains(&message.id) {
            result.planned += 1;
            continue;
        }
        let steps = outcome.steps(&message, &sorter.own_address);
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
/// Transaktion. Was seit der Suche verschoben oder eingeplant wurde, bleibt.
/// Gibt die Zahl der geänderten Mails zurück.
pub async fn sort_existing(
    db: &Db,
    sorter: &Sorter,
    folder_id: &str,
    run_id: &str,
    message_ids: &[String],
    mut next_id: impl FnMut() -> String,
) -> sqlx::Result<usize> {
    let mut tx = db.begin_with(WRITE).await?;
    let planned = db::planned_messages(&mut *tx, &sorter.account_id).await?;
    let mut sorted = 0;
    for id in message_ids.iter().filter(|&id| !planned.contains(id)) {
        if let Some(message) = db::find_message(&mut tx, &sorter.account_id, id)
            .await?
            .filter(|m| m.folder_id == folder_id)
            && sorter
                .sort(&mut tx, &message, Some(run_id), &mut next_id)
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
    let mut tx = db.begin_with(WRITE).await?;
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
        ];
        queue_all(&mut tx, account_id, &undo.message_id, ops, &mut next_id).await?;
        undone += 1;
    }
    tx.commit().await?;
    Ok(undone)
}
