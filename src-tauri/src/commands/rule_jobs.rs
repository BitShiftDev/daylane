//! Regeln auf vorhandene Mails anwenden und solche Läufe zurücknehmen: die
//! Vorschau und das Starten; der Lauf selbst steht in `background/rule_jobs.rs`.

use std::collections::HashMap;

use serde::Serialize;
use tauri::{AppHandle, State};

use super::MessageSummary;
use crate::accounts::AccountState;
use crate::app_state::AppState;
use crate::auth;
use crate::background::rule_jobs::{JobKind, RuleJob, Work, busy, start};
use crate::civil::now_seconds;
use crate::db;
use crate::error::{CommandError, CommandResult, ErrorKind};
use crate::rules::Step;
use crate::sync::rules::{self, Sorter};
use crate::texts;

/// So viele Mails zeigt die Vorschau einzeln; gezählt werden alle.
const PREVIEW_LIMIT: usize = 50;

/// Eine vorhandene Mail und was mit ihr geschähe.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TidyHit {
    message: MessageSummary,
    steps: Vec<Step>,
    /// Name des Zielordners; `None`: Sie bleibt liegen.
    to_folder: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleCount {
    name: String,
    count: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TidyPreview {
    checked: usize,
    /// Eingeplante Mails, die deshalb liegen bleiben.
    planned: usize,
    /// Mails, bei denen der Text entscheidet, der noch nicht geladen ist. Sie
    /// bleiben liegen, bis `load_rule_texts` ihn geholt hat.
    without_text: usize,
    matched: usize,
    /// Wie viele Mails jede Regel verändern würde, in der Reihenfolge der Regeln.
    by_rule: Vec<RuleCount>,
    /// Die neuesten Treffer.
    hits: Vec<TidyHit>,
}

impl AccountState {
    /// Die gewählte oder alle aktiven Regeln, geprüft für den Ordner.
    async fn sorter_for(&self, rule_id: Option<&str>, folder_id: &str) -> CommandResult<Sorter> {
        let account_id = self.id();
        if !rules::is_sortable(&self.db, account_id, folder_id).await? {
            return Err(CommandError::new(
                ErrorKind::Invalid,
                texts::rules::folder_not_sortable(),
            ));
        }
        let own_address = db::own_address(&self.db, account_id).await?;
        let mut sorter = Sorter::load(&self.db, account_id, &own_address).await?;
        if let Some(rule_id) = rule_id {
            if !sorter.restrict_to(rule_id) {
                return Err(CommandError::new(ErrorKind::NotFound, texts::rules::gone()));
            }
            let problem = sorter.rules[0]
                .definition
                .as_ref()
                .and_then(|d| d.problem(&sorter.targets));
            if let Some(problem) = problem {
                return Err(CommandError::new(ErrorKind::Invalid, problem));
            }
        }
        if sorter.lacks_contacts() {
            return Err(CommandError::new(
                ErrorKind::Invalid,
                texts::rules::no_contacts(),
            ));
        }
        Ok(sorter)
    }
}

/// Zeigt, was die Regeln an den Mails eines Ordners ändern würden, ohne etwas
/// zu ändern. Geprüft wird der lokale Stand; die Oberfläche gleicht ihn vorher
/// ab. Ohne `rule_id` gelten alle aktiven Regeln.
#[tauri::command]
pub async fn preview_rule_run(
    state: State<'_, AppState>,
    account_id: String,
    rule_id: Option<String>,
    folder_id: String,
) -> CommandResult<TidyPreview> {
    let account = state.account(&account_id)?;
    let account_id = account.id();
    let sorter = account.sorter_for(rule_id.as_deref(), &folder_id).await?;
    let candidates = rules::find_candidates(&state.db, &sorter, &folder_id, now_seconds()).await?;

    let mut counts: HashMap<&str, usize> = HashMap::new();
    for step in candidates.found.iter().flat_map(|c| &c.steps) {
        *counts.entry(&step.rule_id).or_default() += 1;
    }
    let by_rule = sorter
        .rules
        .iter()
        .filter_map(|r| {
            Some(RuleCount {
                name: r.name.clone(),
                count: *counts.get(r.id.as_str())?,
            })
        })
        .collect();
    let names: HashMap<String, String> = db::list_folder_entries(&state.db, account_id)
        .await?
        .into_iter()
        .map(|e| {
            let name = e.shown_name().unwrap_or_default().to_owned();
            (e.folder.id, name)
        })
        .collect();
    Ok(TidyPreview {
        checked: candidates.checked,
        planned: candidates.planned,
        without_text: candidates.without_text.len(),
        matched: candidates.found.len(),
        by_rule,
        hits: candidates
            .found
            .into_iter()
            .take(PREVIEW_LIMIT)
            .map(|c| TidyHit {
                message: MessageSummary::of(account_id, c.message),
                steps: c.steps,
                to_folder: c.destination.and_then(|id| names.get(&id).cloned()),
            })
            .collect(),
    })
}

/// Holt die Mailtexte, ohne die `preview_rule_run` manche Mails nicht
/// beurteilen kann. Ändert keine Mail. Den Fortschritt meldet `RULE_JOB_EVENT`.
#[tauri::command]
pub async fn load_rule_texts(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
    rule_id: Option<String>,
    folder_id: String,
) -> CommandResult<RuleJob> {
    let account = state.account(&account_id)?;
    let sorter = account.sorter_for(rule_id.as_deref(), &folder_id).await?;
    let ids = rules::find_candidates(&state.db, &sorter, &folder_id, now_seconds())
        .await?
        .without_text;
    let id = auth::pkce::random_token();
    start(app, account, JobKind::Load, id, Work::Load { ids })
}

/// Wendet Regeln auf die vorhandenen Mails eines Ordners an, wie in
/// `preview_rule_run` gezeigt. Den Fortschritt meldet `RULE_JOB_EVENT`.
#[tauri::command]
pub async fn start_rule_run(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
    rule_id: Option<String>,
    folder_id: String,
) -> CommandResult<RuleJob> {
    let account = state.mailbox_able(&account_id, |c| c.rules)?;
    if account.job_slot().as_ref().is_some_and(|s| s.job.active()) {
        return Err(busy());
    }
    let sorter = account.sorter_for(rule_id.as_deref(), &folder_id).await?;
    let ids: Vec<String> = rules::find_candidates(&state.db, &sorter, &folder_id, now_seconds())
        .await?
        .found
        .into_iter()
        .map(|c| c.message.id)
        .collect();
    let run_id = auth::pkce::random_token();
    let rule_name = rule_id.is_some().then(|| sorter.rules[0].name.clone());
    db::insert_rule_run(
        &state.db,
        account.id(),
        &run_id,
        rule_name.as_deref(),
        &folder_id,
    )
    .await?;
    let work = Work::Sort {
        sorter: Box::new(sorter),
        folder_id,
        run_id: run_id.clone(),
        ids,
    };
    start(app, account, JobKind::Sort, run_id, work)
}

/// Nimmt einen Lauf über vorhandene Mails zurück, soweit die Mails seitdem
/// niemand verändert hat.
#[tauri::command]
pub async fn undo_rule_run(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
    run_id: String,
) -> CommandResult<RuleJob> {
    let account = state.mailbox_able(&account_id, |c| c.rules)?;
    let ids = db::undoable_in_run(&state.db, account.id(), &run_id).await?;
    let work = Work::Undo { ids };
    start(app, account, JobKind::Undo, run_id, work)
}

/// Der laufende oder zuletzt beendete Lauf seit dem Start.
#[tauri::command]
pub async fn rule_job(
    state: State<'_, AppState>,
    account_id: String,
) -> CommandResult<Option<RuleJob>> {
    let account = state.account(&account_id)?;
    let slot = account.job_slot();
    Ok(slot.as_ref().map(|s| s.job.clone()))
}

/// Hält den Lauf nach dem aktuellen Päckchen an; der Rest bleibt, wie er ist.
#[tauri::command]
pub async fn cancel_rule_job(state: State<'_, AppState>, account_id: String) -> CommandResult<()> {
    let account = state.account(&account_id)?;
    if let Some(slot) = account.job_slot().as_ref() {
        let _ = slot.cancel.send(true);
    }
    Ok(())
}
