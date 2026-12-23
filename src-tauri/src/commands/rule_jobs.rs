//! Regeln auf vorhandene Mails anwenden und solche Läufe zurücknehmen.
//!
//! Das können tausende Mails sein, und jede kostet Aufrufe beim Anbieter.
//! Deshalb geht es in Päckchen: lokal anwenden, senden, dann das nächste. So
//! bleibt Platz für den Abruf und für eigene Aktionen, „Abbrechen“ lässt den
//! Rest unberührt, und drosselt der Anbieter oder fehlt das Netz, wartet der
//! Lauf, statt alles aufzustauen. Er lebt nur, solange Daylane läuft.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, State};
use tokio::sync::watch;

use super::accounts::{AccountState, emit_for};
use super::pending_changes::{send_pending_changes, spawn_pending_changes};
use super::rules::NO_CONTACTS;
use super::{AppState, CommandError, CommandResult, ErrorKind, MessageSummary, now_seconds};
use crate::auth::{self, AuthError};
use crate::db::{self, Db};
use crate::graph::{Provider, ProviderError};
use crate::rules::Step;
use crate::sync::rules::{self, Sorter};
use crate::sync::{self, SyncError};

/// Ereignis bei jedem Fortschritt eines Laufs, mit `RuleJob`.
pub const RULE_JOB_EVENT: &str = "rule-job";

/// So viele Mails gehen auf einmal an den Anbieter.
const BATCH: usize = 50;
/// So viele Mailtexte holt ein Lauf, bevor er den Fortschritt meldet.
const TEXT_BATCH: usize = 5;
/// So viele Mails zeigt die Vorschau einzeln; gezählt werden alle.
const PREVIEW_LIMIT: usize = 50;
/// Längste Pause, bevor ein wartender Lauf es wieder versucht.
const MAX_WAIT: Duration = Duration::from_secs(60);
/// Pause ohne Netz, bis der nächste Mailtext versucht wird.
const OFFLINE_WAIT: Duration = Duration::from_secs(15);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum JobKind {
    Sort,
    Undo,
    /// Mailtexte laden, damit die Vorschau vollständig ist.
    Load,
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
    /// Lauf im Verlauf, den dieser Vorgang füllt oder zurücknimmt; beim Laden
    /// von Texten nur eine Kennung.
    run_id: String,
    kind: JobKind,
    status: JobStatus,
    total: usize,
    /// Schon geprüfte Mails.
    done: usize,
    /// Davon tatsächlich verändert oder geladen.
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

impl AccountState {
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
        ids: Vec<i64>,
    },
    Load {
        ids: Vec<String>,
    },
}

/// Wie ein Päckchen ausging.
#[derive(Debug, PartialEq, Eq)]
enum Batch {
    /// Erledigt; so viele Mails wurden verändert oder geladen.
    Done(usize),
    /// Gerade nicht möglich; nach dieser Pause dasselbe noch einmal.
    Wait(Duration),
    /// Abgemeldet.
    Gone,
    Failed,
}

impl Work {
    fn len(&self) -> usize {
        match self {
            Work::Sort { ids, .. } | Work::Load { ids } => ids.len(),
            Work::Undo { ids } => ids.len(),
        }
    }

    fn batch(&self) -> usize {
        match self {
            Work::Sort { .. } | Work::Undo { .. } => BATCH,
            Work::Load { .. } => TEXT_BATCH,
        }
    }

    async fn apply(&self, account: &AccountState, range: Range<usize>) -> Batch {
        let next_id = auth::pkce::random_token;
        let db = &account.db;
        let changed = match self {
            Work::Sort {
                sorter,
                folder_id,
                run_id,
                ids,
            } => {
                let (ids, now) = (&ids[range], now_seconds());
                rules::sort_existing(db, sorter, folder_id, run_id, ids, now, next_id).await
            }
            Work::Undo { ids } => rules::undo(db, account.id(), &ids[range], next_id).await,
            Work::Load { ids } => {
                let Ok(graph) = account.graph() else {
                    return Batch::Gone;
                };
                return load_texts(db, &graph, account.id(), &ids[range]).await;
            }
        };
        match changed {
            Ok(changed) => Batch::Done(changed),
            Err(e) => {
                eprintln!("Daylane: Aufräumen abgebrochen: {e}");
                Batch::Failed
            }
        }
    }

    /// Wartet, bis das vorige Päckchen beim Anbieter ist oder abgelehnt wurde.
    async fn settle(&self, app: &AppHandle, account: &AccountState) -> Batch {
        if matches!(self, Work::Load { .. }) {
            return Batch::Done(0);
        }
        match send_pending_changes(app, account).await {
            None => Batch::Gone,
            Some(sent) if sent.deferred == 0 => Batch::Done(0),
            Some(_) => Batch::Wait(wait_for_retry(account).await),
        }
    }
}

/// Holt die Texte dieser Mails. Eine Mail, deren Text sich nicht laden lässt,
/// hält die übrigen nicht auf; die Vorschau zählt sie weiter als ungeprüft.
async fn load_texts<P: Provider>(db: &Db, provider: &P, account_id: &str, ids: &[String]) -> Batch {
    let mut loaded = 0;
    for id in ids {
        match sync::message_body(db, provider, account_id, id).await {
            Ok(body) => loaded += usize::from(body.is_some()),
            Err(SyncError::Provider(ProviderError::Throttled { retry_after })) => {
                return Batch::Wait(retry_after.min(MAX_WAIT));
            }
            // Darauf zu warten hilft nicht.
            Err(SyncError::Provider(
                ProviderError::NoAccess
                | ProviderError::Auth(AuthError::ReauthRequired | AuthError::ConsentRequired),
            )) => return Batch::Failed,
            Err(SyncError::Provider(e)) if rules::is_outage(&e) => {
                return Batch::Wait(OFFLINE_WAIT);
            }
            Err(SyncError::Provider(_)) => {}
            Err(SyncError::Db(e)) => {
                eprintln!("Daylane: Laden der Mailtexte abgebrochen: {e}");
                return Batch::Failed;
            }
        }
    }
    Batch::Done(loaded)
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
    account: Arc<AccountState>,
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
        let mut slot = account.job_slot();
        if slot.as_ref().is_some_and(|s| s.job.active()) {
            return Err(busy());
        }
        *slot = Some(JobSlot {
            job: job.clone(),
            cancel,
        });
    }
    tauri::async_runtime::spawn(async move {
        let status = run(&app, &account, &work, cancelled.clone()).await;
        report(&app, &account, &cancelled, |job| job.status = status);
        // Was das letzte Päckchen geändert hat, geht ohne den Lauf hinaus.
        spawn_pending_changes(app, account);
    });
    Ok(job)
}

/// Ändert den Stand und meldet ihn. Ein vergessener Lauf meldet nichts mehr.
fn report(
    app: &AppHandle,
    account: &AccountState,
    own: &watch::Receiver<bool>,
    change: impl FnOnce(&mut RuleJob),
) {
    let job = {
        let mut slot = account.job_slot();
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
    emit_for(app, account, RULE_JOB_EVENT, job);
}

/// Was `drive` zwischendurch meldet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Progress {
    Waiting,
    Done { done: usize, changed: usize },
}

/// Die Schritte eines Laufs; in Tests nachgebaut.
trait Steps {
    /// Muss fertig sein, bevor das nächste Päckchen beginnt.
    fn settle(&self) -> impl Future<Output = Batch> + Send;
    fn apply(&self, range: Range<usize>) -> impl Future<Output = Batch> + Send;
    fn report(&self, progress: Progress);
}

/// Arbeitet `total` Einträge in Päckchen zu `batch` ab. „Abbrechen“ wirkt
/// zwischen zwei Päckchen und beendet jede Pause.
async fn drive(
    total: usize,
    batch: usize,
    mut cancelled: watch::Receiver<bool>,
    steps: &impl Steps,
) -> JobStatus {
    let mut done = 0;
    let mut settled = true;
    while done < total {
        if *cancelled.borrow() {
            return JobStatus::Cancelled;
        }
        let end = (done + batch).min(total);
        let result = if settled {
            steps.apply(done..end).await
        } else {
            steps.settle().await
        };
        match result {
            Batch::Done(changed) if settled => {
                done = end;
                settled = false;
                steps.report(Progress::Done { done, changed });
            }
            Batch::Done(_) => settled = true,
            Batch::Wait(pause) => {
                steps.report(Progress::Waiting);
                let _ = tokio::time::timeout(pause, cancelled.wait_for(|&c| c)).await;
            }
            Batch::Gone => return JobStatus::Cancelled,
            Batch::Failed => return JobStatus::Failed,
        }
    }
    JobStatus::Done
}

struct Live<'a> {
    app: &'a AppHandle,
    account: &'a AccountState,
    work: &'a Work,
    own: watch::Receiver<bool>,
}

impl Steps for Live<'_> {
    async fn settle(&self) -> Batch {
        self.work.settle(self.app, self.account).await
    }

    async fn apply(&self, range: Range<usize>) -> Batch {
        self.work.apply(self.account, range).await
    }

    fn report(&self, progress: Progress) {
        report(self.app, self.account, &self.own, |job| match progress {
            Progress::Waiting => job.status = JobStatus::Waiting,
            Progress::Done { done, changed } => {
                job.status = JobStatus::Running;
                job.done = done;
                job.changed += changed;
            }
        });
    }
}

async fn run(
    app: &AppHandle,
    account: &AccountState,
    work: &Work,
    cancelled: watch::Receiver<bool>,
) -> JobStatus {
    let steps = Live {
        app,
        account,
        work,
        own: cancelled.clone(),
    };
    drive(work.len(), work.batch(), cancelled, &steps).await
}

/// Wie lange der Anbieter noch in Ruhe gelassen werden will.
async fn wait_for_retry(account: &AccountState) -> Duration {
    let seconds = db::seconds_to_next_attempt(&account.db, account.id())
        .await
        .ok()
        .flatten();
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
                "Dieser Ordner lässt sich nicht mit Regeln aufräumen.",
            ));
        }
        let own_address = db::own_address(&self.db, account_id).await?;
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
        if sorter.lacks_contacts() {
            return Err(CommandError::new(ErrorKind::Invalid, NO_CONTACTS));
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
        .map(|e| (e.folder.id, e.folder.display_name.unwrap_or_default()))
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
    let account = state.account(&account_id)?;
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
    let account = state.account(&account_id)?;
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

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::sync::Mutex;

    use super::*;
    use crate::graph::scripted::{ScriptedProvider, Step as Reply};
    use crate::model::Message;

    /// Spielt vorgegebene Ergebnisse ab und schreibt mit.
    struct Script {
        applies: Mutex<VecDeque<Batch>>,
        settles: Mutex<VecDeque<Batch>>,
        log: Mutex<Vec<String>>,
        /// Bricht bei der ersten Pause ab.
        cancel_on_wait: Option<watch::Sender<bool>>,
    }

    impl Script {
        fn new(applies: Vec<Batch>, settles: Vec<Batch>) -> Self {
            Self {
                applies: Mutex::new(applies.into()),
                settles: Mutex::new(settles.into()),
                log: Mutex::default(),
                cancel_on_wait: None,
            }
        }

        fn note(&self, line: String) {
            self.log.lock().unwrap().push(line);
        }

        async fn drive(&self, total: usize, cancelled: watch::Receiver<bool>) -> JobStatus {
            drive(total, 2, cancelled, self).await
        }

        fn log(&self) -> Vec<String> {
            self.log.lock().unwrap().clone()
        }
    }

    impl Steps for Script {
        async fn settle(&self) -> Batch {
            self.note("senden".into());
            let next = self.settles.lock().unwrap().pop_front();
            next.unwrap_or(Batch::Done(0))
        }

        async fn apply(&self, range: Range<usize>) -> Batch {
            self.note(format!("{range:?}"));
            let next = self.applies.lock().unwrap().pop_front();
            next.unwrap_or(Batch::Done(range.len()))
        }

        fn report(&self, progress: Progress) {
            match progress {
                Progress::Waiting => {
                    self.note("wartet".into());
                    if let Some(cancel) = &self.cancel_on_wait {
                        cancel.send(true).unwrap();
                    }
                }
                Progress::Done { done, changed } => self.note(format!("{done} fertig, {changed}")),
            }
        }
    }

    const SOON: Duration = Duration::from_millis(1);

    #[tokio::test]
    async fn next_batch_waits_until_the_previous_one_is_sent() {
        let (_cancel, cancelled) = watch::channel(false);
        let script = Script::new(vec![], vec![Batch::Wait(SOON), Batch::Done(0)]);
        assert_eq!(script.drive(3, cancelled).await, JobStatus::Done);
        assert_eq!(
            script.log(),
            [
                "0..2",
                "2 fertig, 2",
                "senden",
                "wartet",
                "senden",
                "2..3",
                "3 fertig, 1",
            ]
        );
    }

    #[tokio::test]
    async fn a_batch_that_has_to_wait_is_repeated() {
        let (_cancel, cancelled) = watch::channel(false);
        let script = Script::new(vec![Batch::Wait(SOON)], vec![]);
        assert_eq!(script.drive(1, cancelled).await, JobStatus::Done);
        assert_eq!(script.log(), ["0..1", "wartet", "0..1", "1 fertig, 1"]);
    }

    #[tokio::test]
    async fn cancelling_ends_a_long_pause_and_leaves_the_rest() {
        let (cancel, cancelled) = watch::channel(false);
        let mut script = Script::new(vec![], vec![Batch::Wait(MAX_WAIT)]);
        script.cancel_on_wait = Some(cancel);
        let driven = tokio::time::timeout(Duration::from_secs(5), script.drive(4, cancelled));
        assert_eq!(driven.await, Ok(JobStatus::Cancelled));
        assert_eq!(script.log(), ["0..2", "2 fertig, 2", "senden", "wartet"]);
    }

    #[tokio::test]
    async fn signing_out_and_errors_end_the_run() {
        for (result, status) in [
            (Batch::Gone, JobStatus::Cancelled),
            (Batch::Failed, JobStatus::Failed),
        ] {
            let (_cancel, cancelled) = watch::channel(false);
            let script = Script::new(vec![result], vec![]);
            assert_eq!(script.drive(4, cancelled).await, status);
            assert_eq!(script.log(), ["0..2"]);
        }
    }

    #[tokio::test]
    async fn texts_load_past_a_broken_mail_but_wait_for_the_network() {
        let db = db::open_in_memory().await;
        db::upsert_account(&db, "acc", "alex@example.org", None)
            .await
            .unwrap();
        let ids = ["a", "b", "c"].map(String::from);
        let mails = ids.clone().map(|id| Message {
            id,
            folder_id: "f".into(),
            ..Message::default()
        });
        db::upsert_messages(&db, "acc", &mails).await.unwrap();
        let text = r#"{"body":{"contentType":"text","content":"Hallo"}}"#;
        let broken = || {
            Reply::Fail(ProviderError::Http {
                status: 500,
                code: "ErrorItemCorrupt".into(),
                message: String::new(),
            })
        };
        let provider = ScriptedProvider::default();
        provider.body("a", [broken(), broken()]);
        provider.body("b", [Reply::Page(text)]);
        provider.body(
            "c",
            [
                Reply::Fail(ProviderError::Network("weg".into())),
                Reply::Page(text),
            ],
        );
        let load = async || load_texts(&db, &provider, "acc", &ids).await;
        assert_eq!(load().await, Batch::Wait(OFFLINE_WAIT));
        assert_eq!(load().await, Batch::Done(2));
    }
}
