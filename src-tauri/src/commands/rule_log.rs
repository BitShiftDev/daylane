//! Nachvollziehen, was die Mail-Regeln getan haben, und es zurücknehmen.

use serde::Serialize;
use tauri::{AppHandle, State};

use super::{AppState, CommandError, CommandResult, ErrorKind, MessageSummary};
use crate::auth;
use crate::background::pending::spawn_pending_changes;
use crate::db::{self, RuleLogEntry, RuleRunSummary};
use crate::rules::Step;
use crate::sync::rules;
use crate::texts;

/// Höchstzahl der Einträge, die der Verlauf auf einmal bekommt.
const MAX_ENTRIES: u32 = 1000;

/// Was die Regeln an einer Mail geändert haben.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleEntry {
    id: i64,
    /// Die Mail, wie sie jetzt ist.
    message: MessageSummary,
    at: String,
    steps: Vec<Step>,
    from_folder: Option<String>,
    to_folder: Option<String>,
    undone: bool,
    undoable: bool,
}

impl RuleEntry {
    fn of(account_id: &str, e: RuleLogEntry) -> Self {
        Self {
            id: e.id,
            message: MessageSummary::of(account_id, e.message),
            at: e.at,
            steps: e.steps,
            from_folder: e.from_folder,
            to_folder: e.to_folder,
            undone: e.undone,
            undoable: e.undoable,
        }
    }
}

/// Ein Lauf über vorhandene Mails, im Verlauf zusammengefasst.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleRun {
    id: String,
    at: String,
    /// `None`: alle aktiven Regeln.
    rule_name: Option<String>,
    folder: Option<String>,
    total: i64,
    undone: i64,
    undoable: i64,
}

impl From<RuleRunSummary> for RuleRun {
    fn from(r: RuleRunSummary) -> Self {
        Self {
            id: r.id,
            at: r.at,
            rule_name: r.rule_name,
            folder: r.folder,
            total: r.total,
            undone: r.undone,
            undoable: r.undoable,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum HistoryItem {
    /// Eine Mail, beim Eintreffen sortiert.
    Mail {
        entry: Box<RuleEntry>,
    },
    Run {
        run: RuleRun,
    },
}

impl HistoryItem {
    fn at(&self) -> &str {
        match self {
            HistoryItem::Mail { entry } => &entry.at,
            HistoryItem::Run { run } => &run.at,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleHistory {
    /// Neueste zuerst.
    items: Vec<HistoryItem>,
    /// Es gibt ältere.
    more: bool,
}

/// Führt beide Arten von Einträgen nach der Zeit zusammen. Beide Listen sind
/// um eins länger als `limit` gelesen, damit `more` stimmt.
fn merge(
    account_id: &str,
    entries: Vec<RuleLogEntry>,
    runs: Vec<RuleRunSummary>,
    limit: usize,
) -> RuleHistory {
    let mut items: Vec<HistoryItem> = entries
        .into_iter()
        .map(|e| HistoryItem::Mail {
            entry: Box::new(RuleEntry::of(account_id, e)),
        })
        .chain(runs.into_iter().map(|r| HistoryItem::Run { run: r.into() }))
        .collect();
    items.sort_by(|a, b| b.at().cmp(a.at()));
    let more = items.len() > limit;
    items.truncate(limit);
    RuleHistory { items, more }
}

/// Was die Regeln getan haben, neueste zuerst; mit `rule_id` nur diese Regel.
#[tauri::command]
pub async fn rule_history(
    state: State<'_, AppState>,
    account_id: String,
    rule_id: Option<String>,
    limit: u32,
) -> CommandResult<RuleHistory> {
    let account = state.account(&account_id)?;
    let account_id = account.id();
    let limit = limit.min(MAX_ENTRIES);
    let fetch = i64::from(limit) + 1;
    let rule_id = rule_id.as_deref();
    let entries = db::arrival_rule_log(&state.db, account_id, rule_id, fetch).await?;
    let runs = db::rule_runs(&state.db, account_id, rule_id, fetch).await?;
    Ok(merge(account_id, entries, runs, limit as usize))
}

/// Die Mails eines Laufs, neueste zuerst.
#[tauri::command]
pub async fn rule_run_entries(
    state: State<'_, AppState>,
    account_id: String,
    run_id: String,
    limit: u32,
) -> CommandResult<Vec<RuleEntry>> {
    let account = state.account(&account_id)?;
    let limit = limit.min(MAX_ENTRIES).into();
    let entries = db::run_rule_log(&state.db, account.id(), &run_id, limit).await?;
    Ok(entries
        .into_iter()
        .map(|e| RuleEntry::of(account.id(), e))
        .collect())
}

/// Warum eine Mail ist, wo und wie sie ist; `None`, wenn keine Regel sie
/// verändert hat oder seitdem jemand anders.
#[tauri::command]
pub async fn message_rule_entry(
    state: State<'_, AppState>,
    account_id: String,
    message_id: String,
) -> CommandResult<Option<RuleEntry>> {
    let account = state.account(&account_id)?;
    let entry = db::rule_log_of_message(&state.db, account.id(), &message_id).await?;
    Ok(entry.map(|e| RuleEntry::of(account.id(), e)))
}

/// Nimmt zurück, was die Regeln an einer Mail geändert haben.
#[tauri::command]
pub async fn undo_rule_entry(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
    id: i64,
) -> CommandResult<()> {
    let account = state.mailbox_able(&account_id, |c| c.rules)?;
    let undone = rules::undo(&state.db, account.id(), &[id], auth::pkce::random_token).await?;
    if undone == 0 {
        return Err(CommandError::new(
            ErrorKind::Invalid,
            texts::rules::changed_since(),
        ));
    }
    spawn_pending_changes(app, account);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Message;

    #[test]
    fn merges_mails_and_runs_by_time() {
        let entry = |id, at: &str| RuleLogEntry {
            id,
            message: Message::default(),
            at: at.into(),
            steps: vec![],
            from_folder: None,
            to_folder: None,
            undone: false,
            undoable: false,
        };
        let run = RuleRunSummary {
            id: "run".into(),
            at: "2026-12-02".into(),
            rule_name: None,
            folder: None,
            total: 1,
            undone: 0,
            undoable: 1,
        };
        let history = |limit| {
            merge(
                "konto",
                vec![entry(3, "2026-12-03"), entry(1, "2026-12-01")],
                vec![run.clone()],
                limit,
            )
        };
        let dates: Vec<String> = history(3).items.iter().map(|i| i.at().to_owned()).collect();
        assert_eq!(dates, ["2026-12-03", "2026-12-02", "2026-12-01"]);
        assert!(!history(3).more);
        assert!(history(2).more);
        assert_eq!(history(2).items.len(), 2);
    }
}
