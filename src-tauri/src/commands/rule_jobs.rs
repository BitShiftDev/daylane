//! Regeln auf vorhandene Mails anwenden und solche Läufe zurücknehmen.
//!
//! Das können tausende Mails sein, und jede kostet Aufrufe beim Anbieter.
//! Deshalb geht es in Päckchen: lokal anwenden, senden, dann das nächste. So
//! bleibt Platz für den Abruf und für eigene Aktionen, „Abbrechen“ lässt den
//! Rest unberührt, und drosselt der Anbieter oder fehlt das Netz, wartet der
//! Lauf, statt alles aufzustauen. Er lebt nur, solange Daylane läuft.

use std::collections::HashMap;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::watch;

use super::calendar::{send_pending_changes, spawn_pending_changes};
use super::{AppState, CommandError, CommandResult, ErrorKind, MessageSummary};
use crate::auth;
use crate::db::{self, Db};
use crate::rules::Step;
use crate::sync::rules::{self, Sorter};

/// Ereignis bei jedem Fortschritt eines Laufs, mit `RuleJob`.
pub const RULE_JOB_EVENT: &str = "rule-job";

/// So viele Mails gehen auf einmal an den Anbieter.
const BATCH: usize = 50;
/// So viele Mails zeigt die Vorschau einzeln; gezählt werden alle.
const PREVIEW_LIMIT: usize = 50;
/// Längste Pause, bevor ein wartender Lauf es wieder versucht.
const MAX_WAIT: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum JobKind {
    Sort,
    Undo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum JobStatus {
    Running,
    /// Der Anbieter ist nicht erreichbar oder drosselt; es geht von selbst weiter.
    Waiting,
    Done,
    Cancelled,
    Failed,
}

/// Stand des laufenden oder zuletzt beendeten Laufs.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleJob {
    /// Lauf im Verlauf, den dieser Vorgang füllt oder zurücknimmt.
    run_id: String,
    kind: JobKind,
    status: JobStatus,
    total: usize,
    /// Schon geprüfte Mails.
    done: usize,
    /// Davon tatsächlich verändert.
    changed: usize,
}

impl RuleJob {
    fn active(&self) -> bool {
        matches!(self.status, JobStatus::Running | JobStatus::Waiting)
    }
}

pub(super) struct JobSlot {
    job: RuleJob,
    cancel: watch::Sender<bool>,
}

impl AppState {
    /// Beendet einen Lauf und vergisst ihn, etwa beim Abmelden.
    pub(super) fn drop_rule_job(&self) {
        if let Some(slot) = self.job_slot().take() {
            let _ = slot.cancel.send(true);
        }
    }

    fn job_slot(&self) -> std::sync::MutexGuard<'_, Option<JobSlot>> {
        self.rule_job.lock().expect("Sperre nicht vergiftet")
    }
}

/// Was ein Lauf Päckchen für Päckchen tut.
enum Work {
    Sort {
        sorter: Box<Sorter>,
        folder_id: String,
        run_id: String,
        ids: Vec<String>,
    },
    Undo {
        account_id: String,
        ids: Vec<i64>,
    },
}

impl Work {
    fn len(&self) -> usize {
        match self {
            Work::Sort { ids, .. } => ids.len(),
            Work::Undo { ids, .. } => ids.len(),
        }
    }

    async fn apply(&self, db: &Db, range: std::ops::Range<usize>) -> sqlx::Result<usize> {
        let next_id = auth::pkce::random_token;
        match self {
            Work::Sort {
                sorter,
                folder_id,
                run_id,
                ids,
            } => rules::sort_existing(db, sorter, folder_id, run_id, &ids[range], next_id).await,
            Work::Undo { account_id, ids } => {
                rules::undo(db, account_id, &ids[range], next_id).await
            }
        }
    }
}

fn busy() -> CommandError {
    CommandError::new(
        ErrorKind::Invalid,
        "Daylane räumt gerade schon Mails auf. Warte, bis das fertig ist, oder brich es ab.",
    )
}

/// Belegt den Platz für einen Lauf und startet ihn im Hintergrund.
fn start(
    app: AppHandle,
    state: &AppState,
    kind: JobKind,
    run_id: String,
    work: Work,
) -> CommandResult<RuleJob> {
    let job = RuleJob {
        run_id,
        kind,
        status: JobStatus::Running,
        total: work.len(),
        done: 0,
        changed: 0,
    };
    let (cancel, cancelled) = watch::channel(false);
    {
        let mut slot = state.job_slot();
        if slot.as_ref().is_some_and(|s| s.job.active()) {
            return Err(busy());
        }
        *slot = Some(JobSlot {
            job: job.clone(),
            cancel,
        });
    }
    tauri::async_runtime::spawn(async move {
        let status = run(&app, &work, cancelled.clone()).await;
        report(&app, &cancelled, |job| job.status = status);
        // Was das letzte Päckchen geändert hat, geht ohne den Lauf hinaus.
        spawn_pending_changes(app);
    });
    Ok(job)
}

/// Ändert den Stand und meldet ihn. Ein vergessener Lauf meldet nichts mehr.
fn report(app: &AppHandle, own: &watch::Receiver<bool>, change: impl FnOnce(&mut RuleJob)) {
    let state = app.state::<AppState>();
    let job = {
        let mut slot = state.job_slot();
        // Inzwischen kann hier ein anderer Lauf stehen.
        let Some(slot) = slot
            .as_mut()
            .filter(|s| s.cancel.subscribe().same_channel(own))
        else {
            return;
        };
        change(&mut slot.job);
        slot.job.clone()
    };
    let _ = app.emit(RULE_JOB_EVENT, job);
}

async fn run(app: &AppHandle, work: &Work, mut cancelled: watch::Receiver<bool>) -> JobStatus {
    let state = app.state::<AppState>();
    let own = cancelled.clone();
    for start in (0..work.len()).step_by(BATCH) {
        // Erst wenn das vorige Päckchen beim Anbieter ist oder abgelehnt wurde.
        while start > 0 && !*cancelled.borrow() {
            let Some(sent) = send_pending_changes(app).await else {
                return JobStatus::Cancelled;
            };
            if sent.deferred == 0 {
                break;
            }
            report(app, &own, |job| job.status = JobStatus::Waiting);
            let wait = wait_for_retry(&state).await;
            let _ = tokio::time::timeout(wait, cancelled.wait_for(|&c| c)).await;
        }
        if *cancelled.borrow() {
            return JobStatus::Cancelled;
        }
        let end = (start + BATCH).min(work.len());
        let changed = match work.apply(&state.db, start..end).await {
            Ok(changed) => changed,
            Err(e) => {
                eprintln!("Daylane: Aufräumen abgebrochen: {e}");
                return JobStatus::Failed;
            }
        };
        report(app, &own, |job| {
            job.status = JobStatus::Running;
            job.done = end;
            job.changed += changed;
        });
    }
    JobStatus::Done
}

/// Wie lange der Anbieter noch in Ruhe gelassen werden will.
async fn wait_for_retry(state: &AppState) -> Duration {
    let seconds = match state.session().await {
        Ok(session) => db::seconds_to_next_attempt(&state.db, session.account_id())
            .await
            .ok()
            .flatten(),
        Err(_) => None,
    };
    let wait = Duration::from_secs(seconds.unwrap_or(0).max(1).unsigned_abs());
    wait.min(MAX_WAIT)
}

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
    matched: usize,
    /// Wie viele Mails jede Regel verändern würde, in der Reihenfolge der Regeln.
    by_rule: Vec<RuleCount>,
    /// Die neuesten Treffer.
    hits: Vec<TidyHit>,
}

impl AppState {
    /// Die gewählte oder alle aktiven Regeln, geprüft für den Ordner.
    async fn sorter_for(
        &self,
        account_id: &str,
        rule_id: Option<&str>,
        folder_id: &str,
    ) -> CommandResult<Sorter> {
        if !rules::is_sortable(&self.db, account_id, folder_id).await? {
            return Err(CommandError::new(
                ErrorKind::Invalid,
                "Dieser Ordner lässt sich nicht mit Regeln aufräumen.",
            ));
        }
        let own_address = db::current_account(&self.db)
            .await?
            .map(|a| a.email)
            .unwrap_or_default();
        let mut sorter = Sorter::load(&self.db, account_id, &own_address).await?;
        if let Some(rule_id) = rule_id {
            if !sorter.restrict_to(rule_id) {
                return Err(CommandError::new(
                    ErrorKind::NotFound,
                    "Die Regel gibt es nicht mehr.",
                ));
            }
            let problem = sorter.rules[0]
                .definition
                .as_ref()
                .and_then(|d| d.problem(&sorter.targets));
            if let Some(problem) = problem {
                return Err(CommandError::new(ErrorKind::Invalid, problem));
            }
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
    rule_id: Option<String>,
    folder_id: String,
) -> CommandResult<TidyPreview> {
    let session = state.session().await?;
    let account_id = session.account_id();
    let sorter = state
        .sorter_for(account_id, rule_id.as_deref(), &folder_id)
        .await?;
    let candidates = rules::find_candidates(&state.db, &sorter, &folder_id).await?;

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
        .map(|e| (e.folder.id, e.folder.display_name.unwrap_or_default()))
        .collect();
    Ok(TidyPreview {
        checked: candidates.checked,
        planned: candidates.planned,
        matched: candidates.found.len(),
        by_rule,
        hits: candidates
            .found
            .into_iter()
            .take(PREVIEW_LIMIT)
            .map(|c| TidyHit {
                message: c.message.into(),
                steps: c.steps,
                to_folder: c.destination.and_then(|id| names.get(&id).cloned()),
            })
            .collect(),
    })
}

/// Wendet Regeln auf die vorhandenen Mails eines Ordners an, wie in
/// `preview_rule_run` gezeigt. Den Fortschritt meldet `RULE_JOB_EVENT`.
#[tauri::command]
pub async fn start_rule_run(
    app: AppHandle,
    state: State<'_, AppState>,
    rule_id: Option<String>,
    folder_id: String,
) -> CommandResult<RuleJob> {
    if state.job_slot().as_ref().is_some_and(|s| s.job.active()) {
        return Err(busy());
    }
    let session = state.session().await?;
    let account_id = session.account_id();
    let sorter = state
        .sorter_for(account_id, rule_id.as_deref(), &folder_id)
        .await?;
    let ids: Vec<String> = rules::find_candidates(&state.db, &sorter, &folder_id)
        .await?
        .found
        .into_iter()
        .map(|c| c.message.id)
        .collect();
    let run_id = auth::pkce::random_token();
    let rule_name = rule_id.is_some().then(|| sorter.rules[0].name.clone());
    db::insert_rule_run(
        &state.db,
        account_id,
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
    start(app, &state, JobKind::Sort, run_id, work)
}

/// Nimmt einen Lauf über vorhandene Mails zurück, soweit die Mails seitdem
/// niemand verändert hat.
#[tauri::command]
pub async fn undo_rule_run(
    app: AppHandle,
    state: State<'_, AppState>,
    run_id: String,
) -> CommandResult<RuleJob> {
    let session = state.session().await?;
    let account_id = session.account_id().to_owned();
    let ids = db::undoable_in_run(&state.db, &account_id, &run_id).await?;
    let work = Work::Undo { account_id, ids };
    start(app, &state, JobKind::Undo, run_id, work)
}

/// Der laufende oder zuletzt beendete Lauf seit dem Start.
#[tauri::command]
pub async fn rule_job(state: State<'_, AppState>) -> CommandResult<Option<RuleJob>> {
    Ok(state.job_slot().as_ref().map(|s| s.job.clone()))
}

/// Hält den Lauf nach dem aktuellen Päckchen an; der Rest bleibt, wie er ist.
#[tauri::command]
pub async fn cancel_rule_job(state: State<'_, AppState>) -> CommandResult<()> {
    if let Some(slot) = state.job_slot().as_ref() {
        let _ = slot.cancel.send(true);
    }
    Ok(())
}
