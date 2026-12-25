//! Läufe der Regeln über vorhandene Mails und ihre Rücknahme.
//!
//! Das können tausende Mails sein, und jede kostet Aufrufe beim Anbieter.
//! Deshalb geht es in Päckchen: lokal anwenden, senden, dann das nächste. So
//! bleibt Platz für den Abruf und für eigene Aktionen, „Abbrechen“ lässt den
//! Rest unberührt, und drosselt der Anbieter oder fehlt das Netz, wartet der
//! Lauf, statt alles aufzustauen. Er lebt nur, solange Daylane läuft.

use std::ops::Range;
use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;
use tauri::AppHandle;
use tokio::sync::watch;

use super::emit_for;
use super::pending::{send_pending_changes, spawn_pending_changes};
use crate::accounts::AccountState;
use crate::auth::{self, AuthError};
use crate::civil::now_seconds;
use crate::db::{self, Db};
use crate::error::{CommandError, CommandResult, ErrorKind};
use crate::provider::{MailProvider, ProviderError};
use crate::sync::rules::{self, Sorter};
use crate::sync::{self, SyncError};
use crate::texts;

/// Ereignis bei jedem Fortschritt eines Laufs, mit `RuleJob`.
pub const RULE_JOB_EVENT: &str = "rule-job";

/// So viele Mails gehen auf einmal an den Anbieter.
const BATCH: usize = 50;
/// So viele Mailtexte holt ein Lauf, bevor er den Fortschritt meldet.
const TEXT_BATCH: usize = 5;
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
    pub(crate) fn active(&self) -> bool {
        matches!(self.status, JobStatus::Running | JobStatus::Waiting)
    }
}

pub(crate) struct JobSlot {
    pub(crate) job: RuleJob,
    pub(crate) cancel: watch::Sender<bool>,
}

impl AccountState {
    /// Beendet einen Lauf und vergisst ihn, etwa beim Abmelden.
    pub(crate) fn drop_rule_job(&self) {
        if let Some(slot) = self.job_slot().take() {
            let _ = slot.cancel.send(true);
        }
    }

    pub(crate) fn job_slot(&self) -> std::sync::MutexGuard<'_, Option<JobSlot>> {
        self.rule_job.lock().expect("Sperre nicht vergiftet")
    }
}

/// Was ein Lauf Päckchen für Päckchen tut.
pub(crate) enum Work {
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
                let Ok(client) = account.client() else {
                    return Batch::Gone;
                };
                return load_texts(db, &client, account.id(), &ids[range]).await;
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
async fn load_texts<P: MailProvider>(
    db: &Db,
    provider: &P,
    account_id: &str,
    ids: &[String],
) -> Batch {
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

pub(crate) fn busy() -> CommandError {
    CommandError::new(ErrorKind::Invalid, texts::rules::busy())
}

/// Belegt den Platz für einen Lauf und startet ihn im Hintergrund.
pub(crate) fn start(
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
        let broken = || Reply::Fail(ProviderError::Broken("ErrorItemCorrupt".into()));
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
