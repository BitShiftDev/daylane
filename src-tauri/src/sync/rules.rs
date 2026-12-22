//! Wendet die Mail-Regeln auf neue Mails im Posteingang an.
//!
//! Der Abgleich merkt neue Mails in derselben Transaktion vor, in der er sie
//! speichert (`db::mark_for_rules`); hier werden sie abgearbeitet. Die Aktionen
//! gehen über dieselbe Outbox wie von Hand ausgelöste (`mail_ops`), damit
//! gelten für sie auch Wiederholung, Ablehnung und Offline-Betrieb.
//!
//! Vormerkung und Aktionen einer Mail stehen in einer Transaktion: Jede Mail
//! wird genau einmal sortiert, und was jemand danach von Hand ändert, bleibt.

use std::collections::HashSet;

use super::mail_ops::queue_one;
use super::mail_plan;
use crate::db::{self, Db};
use crate::model::MailOp;
use crate::rules::{Targets, evaluate};

/// In diese Ordner sortiert keine Regel.
const FORBIDDEN_ROLES: &[&str] = &["inbox", "drafts", "outbox"];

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
    let rules = db::mail_rules(db, account_id).await?;
    let targets = rule_targets(db, account_id).await?;
    let inbox = db::well_known_folder(db, account_id, "inbox").await?;
    let mut sorted = 0;
    for id in waiting {
        let mut tx = db.begin().await?;
        // Zuerst schreiben: Danach ändert niemand sonst die Mail, bis alles steht.
        db::unmark_for_rules(&mut tx, account_id, &id).await?;
        let Some(message) = db::find_message(&mut tx, account_id, &id)
            .await?
            // Schon von Hand weggeräumt.
            .filter(|m| Some(&m.folder_id) == inbox.as_ref())
        else {
            tx.commit().await?;
            continue;
        };
        let outcome = evaluate(&rules, &message, own_address, &targets);
        if outcome.destination.is_some() {
            mail_plan::clear(&mut tx, account_id, &message, &mut next_id).await?;
        }
        let ops = [
            outcome
                .mark_read
                .then_some(MailOp::SetRead { is_read: true }),
            outcome.flag.then_some(MailOp::SetFlag { flagged: true }),
            outcome.destination.map(|id| MailOp::Move {
                destination_id: id.to_owned(),
            }),
        ];
        let mut changed = false;
        for op in ops.into_iter().flatten() {
            // Jedes Mal neu lesen: Die Zähler der Ordner hängen am Stand davor.
            if let Some(message) = db::find_message(&mut tx, account_id, &id).await? {
                changed |= queue_one(&mut tx, account_id, &next_id(), &message, op).await?;
            }
        }
        tx.commit().await?;
        sorted += usize::from(changed);
    }
    Ok(sorted)
}
