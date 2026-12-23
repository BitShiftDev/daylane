//! Zustand je Konto. Jedes angemeldete Konto hat seine eigene Sitzung, eigene
//! Sperren und einen eigenen Abruf im Hintergrund, damit keins auf ein anderes
//! wartet und Abmelden nur das jeweilige Konto trifft.
//!
//! Ein „aktives“ Konto kennt der Kern nicht: Jedes Kommando zu einem Postfach
//! nennt seins (`AppState::account`). Sonst landete eine Aktion, die noch
//! unterwegs ist, beim Umschalten im falschen Konto.

use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex as StdMutex, RwLock as StdRwLock};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::{Mutex, Notify};

use super::interrupt::SignOutSignal;
use super::rule_jobs::JobSlot;
use super::{AppState, CommandError, CommandResult, ErrorKind};
use crate::auth::{self, KeyringStore, Registration, Session};
use crate::db::{self, Db, StoredAccount};
use crate::graph::http::GraphClient;
use crate::model::Account;

pub(super) type KeyringSession = Session<KeyringStore>;

/// Ein angemeldetes Konto. Nach dem Abmelden beginnt nichts Neues mehr damit;
/// eine neue Anmeldung legt einen neuen Zustand an.
pub struct AccountState {
    pub(super) db: Db,
    id: String,
    /// Wechselt, wenn sich dasselbe Konto neu anmeldet. Die Sperren bleiben
    /// dabei, sonst ginge eine Mail doppelt hinaus.
    session: StdRwLock<Arc<KeyringSession>>,
    /// Bricht beim Abmelden laufende Abgleiche ab.
    pub(super) sign_out_signal: SignOutSignal,
    /// Verhindert, dass zwei Abgleiche gleichzeitig laufen.
    pub(super) sync_lock: Mutex<()>,
    /// Verhindert, dass zwei Vorabladungen von Mailtexten gleichzeitig laufen.
    pub(super) prefetch_lock: Mutex<()>,
    /// Verhindert, dass die Outbox doppelt abgearbeitet oder währenddessen verändert wird.
    pub(super) outbox_lock: Mutex<()>,
    /// Eine Mail mit eigenem Zeitpunkt kam in die Outbox; siehe `commands/send_later.rs`.
    pub(super) outbox_scheduled: Notify,
    /// Verhindert, dass zwei Kalenderabgleiche gleichzeitig laufen.
    pub(super) calendar_lock: Mutex<()>,
    /// Verhindert, dass die allgemeine Outbox doppelt abgearbeitet wird.
    pub(super) pending_lock: Mutex<()>,
    /// Wann Kalenderliste und weitere Kalender zuletzt abgeglichen wurden.
    pub(super) other_calendars_synced: StdMutex<Option<Instant>>,
    /// Verhindert, dass zwei Kontaktabgleiche gleichzeitig laufen.
    pub(super) contacts_lock: Mutex<()>,
    /// Wann die Kontakte zuletzt abgeglichen wurden.
    pub(super) contacts_synced: StdMutex<Option<Instant>>,
    /// Der Anbieter hat `/me/people` verweigert; bis zum nächsten Start nicht mehr fragen.
    pub(super) people_denied: AtomicBool,
    /// Lauf der Regeln über vorhandene Mails; siehe `commands/rule_jobs.rs`.
    pub(super) rule_job: StdMutex<Option<JobSlot>>,
}

impl AccountState {
    pub(super) fn new(db: Db, session: Arc<KeyringSession>) -> Self {
        Self {
            db,
            id: session.account_id().to_owned(),
            session: StdRwLock::new(session),
            sign_out_signal: SignOutSignal::new(),
            sync_lock: Mutex::new(()),
            prefetch_lock: Mutex::new(()),
            outbox_lock: Mutex::new(()),
            outbox_scheduled: Notify::new(),
            calendar_lock: Mutex::new(()),
            pending_lock: Mutex::new(()),
            other_calendars_synced: StdMutex::new(None),
            contacts_lock: Mutex::new(()),
            contacts_synced: StdMutex::new(None),
            people_denied: AtomicBool::new(false),
            rule_job: StdMutex::new(None),
        }
    }

    /// Unveränderliche Benutzer-ID beim Anbieter, Schlüssel aller Daten.
    pub(super) fn id(&self) -> &str {
        &self.id
    }

    pub(super) fn session(&self) -> CommandResult<Arc<KeyringSession>> {
        if self.sign_out_signal.is_raised() {
            return Err(signed_out());
        }
        Ok(self.current_session())
    }

    fn current_session(&self) -> Arc<KeyringSession> {
        self.session.read().expect("Sperre nicht vergiftet").clone()
    }

    /// App-Registrierung, zu der das Token dieses Kontos gehört.
    pub(super) fn registration(&self) -> Registration {
        self.current_session().config().registration()
    }

    /// Zugang zum Anbieter mit den Tokens dieses Kontos.
    pub(super) fn graph(&self) -> CommandResult<GraphClient<Arc<KeyringSession>>> {
        let session = self.session()?;
        Ok(GraphClient::new(
            session.http().clone(),
            session.config().graph_base.clone(),
            session,
        ))
    }

    /// Wie `graph`, aber mit Tokens, die auch für die Einstellungen des
    /// Postfachs gelten; ohne Zustimmung scheitert jeder Aufruf.
    pub(super) fn mailbox_settings(
        &self,
    ) -> CommandResult<GraphClient<auth::MailboxSettingsTokens<KeyringStore>>> {
        let session = self.session()?;
        Ok(GraphClient::new(
            session.http().clone(),
            session.config().graph_base.clone(),
            auth::MailboxSettingsTokens(session),
        ))
    }
}

pub(super) fn signed_out() -> CommandError {
    CommandError::new(ErrorKind::SignedOut, "Nicht angemeldet")
}

/// Die angemeldeten Konten in der Reihenfolge ihrer Anmeldung.
#[derive(Default)]
pub(super) struct Accounts {
    list: StdRwLock<Vec<Arc<AccountState>>>,
    /// An- und Abmelden nacheinander; dazwischen liegen Schlüsselbund und Datenbank.
    changing: Mutex<()>,
}

impl Accounts {
    pub(super) fn all(&self) -> Vec<Arc<AccountState>> {
        self.list.read().expect("Sperre nicht vergiftet").clone()
    }

    fn get(&self, id: &str) -> Option<Arc<AccountState>> {
        let list = self.list.read().expect("Sperre nicht vergiftet");
        list.iter().find(|a| a.id == id).cloned()
    }

    fn take(&self, id: &str) -> Option<Arc<AccountState>> {
        let mut list = self.list.write().expect("Sperre nicht vergiftet");
        let at = list.iter().position(|a| a.id == id)?;
        Some(list.remove(at))
    }

    fn push(&self, account: Arc<AccountState>) {
        self.list
            .write()
            .expect("Sperre nicht vergiftet")
            .push(account);
    }
}

impl AppState {
    /// Das Konto mit dieser ID; `SignedOut`, wenn es nicht (mehr) angemeldet ist.
    pub(super) fn account(&self, id: &str) -> CommandResult<Arc<AccountState>> {
        self.accounts.get(id).ok_or_else(signed_out)
    }

    /// Stellt die Konten aus der Datenbank wieder her, ohne Netzwerkzugriff;
    /// das Token holt erst der erste Abgleich.
    pub(super) async fn restore_accounts(&self) -> sqlx::Result<()> {
        for stored in db::list_accounts(&self.db).await? {
            if let Some(account) = self.restore(&stored) {
                if stored.registration.is_none() {
                    let registration = account.registration();
                    db::set_registration(&self.db, account.id(), &registration).await?;
                }
                self.accounts.push(account);
            }
        }
        Ok(())
    }

    /// `None`, wenn Einrichtung oder Schlüsselbund fehlen.
    fn restore(&self, stored: &StoredAccount) -> Option<Arc<AccountState>> {
        let (Ok(config), Ok(store)) = (&self.config, &self.store) else {
            return None;
        };
        let config = match &stored.registration {
            Some(registration) => config.for_account(registration),
            None => config.clone(),
        };
        let id = stored.account.id.clone();
        let session = Session::restore(config, self.http.clone(), store.clone(), id);
        Some(Arc::new(AccountState::new(
            self.db.clone(),
            Arc::new(session),
        )))
    }

    /// Übernimmt eine erfolgreiche Anmeldung; andere Konten bleiben. War das
    /// Konto schon da, bekommt es nur die neue Sitzung und behält seine Daten.
    /// Gibt den Zustand zurück, wenn es neu dazukam.
    pub(super) async fn admit(
        &self,
        account: &Account,
        session: KeyringSession,
    ) -> CommandResult<Option<Arc<AccountState>>> {
        let _changing = self.accounts.changing.lock().await;
        db::upsert_account(
            &self.db,
            &account.id,
            &account.email,
            account.display_name.as_deref(),
        )
        .await?;
        let registration = session.config().registration();
        db::set_registration(&self.db, &account.id, &registration).await?;

        let session = Arc::new(session);
        if let Some(known) = self.accounts.get(&account.id) {
            *known.session.write().expect("Sperre nicht vergiftet") = session;
            return Ok(None);
        }
        let added = Arc::new(AccountState::new(self.db.clone(), session));
        self.accounts.push(added.clone());
        Ok(Some(added))
    }

    /// Mailadresse des Kontos, wenn sie etwas unterscheidet: Mit nur einem
    /// Konto muss es niemand nennen.
    pub(super) async fn distinguishing_name(&self, id: &str) -> Option<String> {
        if self.accounts.all().len() < 2 {
            return None;
        }
        let account = db::get_account(&self.db, id).await.ok()??;
        Some(account.email)
    }

    /// Meldet ein Konto ab; die anderen merken davon nichts.
    pub(super) async fn dismiss(&self, id: &str) -> CommandResult<()> {
        // Laufendes gleich abbrechen, auch wenn gerade noch eine Anmeldung an der Reihe ist.
        if let Some(account) = self.accounts.get(id) {
            account.sign_out_signal.raise();
        }
        let _changing = self.accounts.changing.lock().await;
        let accounts = db::list_accounts(&self.db).await?;
        match accounts.iter().find(|a| a.account.id == id) {
            Some(stored) => self.remove(stored).await,
            None => Ok(()),
        }
    }

    /// Entfernt das Token aus dem Schlüsselbund und alle Daten des Kontos aus
    /// der Datenbank. Nur mit der Sperre `changing` aufrufen.
    async fn remove(&self, stored: &StoredAccount) -> CommandResult<()> {
        let id = &stored.account.id;
        // Nicht in der Liste steht es, wenn ein früheres Abmelden auf halbem Weg scheiterte.
        let account = self.accounts.take(id).or_else(|| self.restore(stored));
        if let Some(account) = account {
            account.sign_out_signal.raise();
            account.drop_rule_job();
            let _sync = account.sync_lock.lock().await;
            let _calendar = account.calendar_lock.lock().await;
            let _pending = account.pending_lock.lock().await;
            let _contacts = account.contacts_lock.lock().await;
            account.current_session().forget().await?;
        }
        db::remove_account(&self.db, id).await?;
        Ok(())
    }
}

// ---------- Ereignisse ----------

/// Inhalt eines Ereignisses zu einem Postfach: die Angaben selbst, dazu das Konto.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct AccountEvent<'a, T> {
    pub(super) account_id: &'a str,
    #[serde(flatten)]
    pub(super) content: T,
}

/// Meldet der Oberfläche etwas zu einem Konto. Schlägt das fehl, gibt es kein
/// Fenster mehr; alles andere läuft weiter.
pub(super) fn emit_for(
    app: &AppHandle,
    account: &AccountState,
    event: &str,
    content: impl Serialize + Clone,
) {
    let _ = app.emit(
        event,
        AccountEvent {
            account_id: account.id(),
            content,
        },
    );
}

// ---------- Hintergrund ----------

/// Wer nach dem Start der App oder einer Anmeldung zuerst abruft.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FirstSync {
    /// Die Oberfläche, denn sie zeigt das Konto gerade.
    ByInterface,
    /// Der Hintergrund, kurz nachdem das gezeigte Konto an der Reihe war.
    Soon,
}

impl FirstSync {
    /// Wartezeit bis zum ersten Abruf im Hintergrund; `None`: ein ganzer Abstand.
    pub(super) fn wait(self) -> Option<Duration> {
        match self {
            FirstSync::ByInterface => None,
            FirstSync::Soon => Some(Duration::from_secs(5)),
        }
    }
}

/// Startet den Abruf und das Senden im Hintergrund für alle Konten; beim Start
/// der App. Später angemeldete beginnen mit ihrer Anmeldung.
pub fn run_accounts(app: &AppHandle) {
    let state = app.state::<AppState>();
    let accounts = state.accounts.all();
    let shown = shown_at_start(&accounts, state.settings().general.last_account.as_deref());
    for account in &accounts {
        let first = if Some(account.id()) == shown {
            FirstSync::ByInterface
        } else {
            FirstSync::Soon
        };
        run_in_background(app, account, first);
    }
}

/// Das Konto, mit dem die Oberfläche beginnt: das zuletzt gezeigte, sonst das erste.
pub(super) fn shown_at_start<'a>(
    accounts: &'a [Arc<AccountState>],
    last: Option<&str>,
) -> Option<&'a str> {
    accounts
        .iter()
        .find(|a| Some(a.id()) == last)
        .or(accounts.first())
        .map(|a| a.id())
}

/// Jedes Konto läuft für sich: Ist eins offline oder seine Anmeldung
/// abgelaufen, geht es bei den anderen weiter.
pub(super) fn run_in_background(app: &AppHandle, account: &Arc<AccountState>, first: FirstSync) {
    tauri::async_runtime::spawn(super::auto_sync(app.clone(), account.clone(), first));
    tauri::async_runtime::spawn(super::send_scheduled(app.clone(), account.clone()));
}
