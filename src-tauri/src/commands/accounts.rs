//! Zustand je Konto. Jedes angemeldete Konto hat seine eigene Sitzung, eigene
//! Sperren und einen eigenen Abruf im Hintergrund, damit keins auf ein anderes
//! wartet und Abmelden nur das jeweilige Konto trifft.
//!
//! Geteilte Postfächer (`commands/mailboxes.rs`) stehen in derselben Liste:
//! Auch sie haben eigene Sperren und einen eigenen Abruf, nur die Sitzung ist
//! die des Kontos, über das sie laufen.
//!
//! Ein „aktives“ Konto kennt der Kern nicht: Jedes Kommando zu einem Postfach
//! nennt seins (`AppState::account`). Sonst landete eine Aktion, die noch
//! unterwegs ist, beim Umschalten im falschen Konto.

use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex as StdMutex, RwLock as StdRwLock};
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::{Mutex, Notify};

use super::calendar::OTHER_CALENDARS_INTERVAL;
use super::contacts::CONTACTS_INTERVAL;
use super::interrupt::SignOutSignal;
use super::interval::Interval;
use super::mailboxes::SharedMailbox;
use super::rule_jobs::JobSlot;
use super::{AppState, CommandError, CommandResult, ErrorKind};
use crate::auth::{KeyringStore, Registration, Session};
use crate::db::{self, Db, StoredAccount};
use crate::graph::account::{MicrosoftClient, MicrosoftSession};
use crate::model::Account;
use crate::provider::{AutoReplyProvider, MailProvider, ProviderKind};
use crate::texts;

pub(super) type KeyringSession = Session<KeyringStore>;

/// Zugang eines Kontos zu seinem Anbieter.
pub(super) type AccountClient = MicrosoftClient;

/// Womit ein Konto bei seinem Anbieter angemeldet ist. Geteilte Postfächer
/// haben die Anmeldung ihres Kontos; eine neue gilt dann auch für sie.
#[derive(Clone)]
enum AccountSession {
    Microsoft(MicrosoftSession),
}

/// Ein angemeldetes Konto oder ein geteiltes Postfach. Nach dem Abmelden beginnt nichts Neues mehr damit;
/// eine neue Anmeldung legt einen neuen Zustand an.
pub struct AccountState {
    pub(super) db: Db,
    id: String,
    /// Die Sperren bleiben bei einer neuen Anmeldung, sonst ginge eine Mail
    /// doppelt hinaus.
    session: AccountSession,
    /// `None` beim Konto selbst.
    pub(super) mailbox: Option<SharedMailbox>,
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
    /// Takt für Kalenderliste und weitere Kalender im Hintergrund.
    pub(super) other_calendars_interval: Interval,
    /// Verhindert, dass zwei Kontaktabgleiche gleichzeitig laufen.
    pub(super) contacts_lock: Mutex<()>,
    /// Takt für die Kontakte im Hintergrund.
    pub(super) contacts_interval: Interval,
    /// Der Anbieter hat `/me/people` verweigert; bis zum nächsten Start nicht mehr fragen.
    pub(super) people_denied: AtomicBool,
    /// Lauf der Regeln über vorhandene Mails; siehe `commands/rule_jobs.rs`.
    pub(super) rule_job: StdMutex<Option<JobSlot>>,
}

impl AccountState {
    /// Ein Microsoft-Konto.
    pub(super) fn microsoft(db: Db, session: KeyringSession) -> Self {
        let id = session.account_id().to_owned();
        let session = AccountSession::Microsoft(MicrosoftSession::new(session));
        Self::build(db, id, session, None)
    }

    /// Ein geteiltes Postfach, das über die Anmeldung von `owner` läuft.
    pub(super) fn for_mailbox(id: String, owner: &AccountState, mailbox: SharedMailbox) -> Self {
        Self::build(owner.db.clone(), id, owner.session.clone(), Some(mailbox))
    }

    fn build(db: Db, id: String, session: AccountSession, mailbox: Option<SharedMailbox>) -> Self {
        Self {
            db,
            id,
            session,
            mailbox,
            sign_out_signal: SignOutSignal::new(),
            sync_lock: Mutex::new(()),
            prefetch_lock: Mutex::new(()),
            outbox_lock: Mutex::new(()),
            outbox_scheduled: Notify::new(),
            calendar_lock: Mutex::new(()),
            pending_lock: Mutex::new(()),
            other_calendars_interval: Interval::new(OTHER_CALENDARS_INTERVAL),
            contacts_lock: Mutex::new(()),
            contacts_interval: Interval::new(CONTACTS_INTERVAL),
            people_denied: AtomicBool::new(false),
            rule_job: StdMutex::new(None),
        }
    }

    /// Schlüssel aller Daten: die unveränderliche Benutzer-ID beim Anbieter,
    /// bei einem geteilten Postfach eine eigene.
    pub(super) fn id(&self) -> &str {
        &self.id
    }

    /// Die Anmeldung; `SignedOut`, sobald jemand das Konto abmeldet.
    fn session(&self) -> CommandResult<&AccountSession> {
        if self.sign_out_signal.is_raised() {
            return Err(signed_out());
        }
        Ok(&self.session)
    }

    /// Die Sitzung bei Microsoft, etwa um eine Zustimmung einzuholen.
    pub(super) fn microsoft_session(&self) -> CommandResult<Arc<KeyringSession>> {
        match self.session()? {
            AccountSession::Microsoft(session) => Ok(session.current()),
        }
    }

    /// App-Registrierung, zu der das Token dieses Kontos gehört.
    pub(super) fn registration(&self) -> Registration {
        match &self.session {
            AccountSession::Microsoft(session) => session.registration(),
        }
    }

    /// Ob Adressvorschläge auch vom Anbieter kommen sollen.
    pub(super) fn suggests_people(&self) -> bool {
        match &self.session {
            AccountSession::Microsoft(session) => session.suggests_people(),
        }
    }

    /// ID des Kontos, dem Kalender und Kontakte gehören: bei einem geteilten
    /// Postfach das, über das es läuft.
    pub(super) fn person_id(&self) -> &str {
        self.mailbox.as_ref().map_or(&self.id, |m| &m.owner_id)
    }

    /// Zugang zum Postfach beim Anbieter und zu dem, was das Konto sonst hat.
    pub(super) fn client(&self) -> CommandResult<AccountClient> {
        match self.session()? {
            AccountSession::Microsoft(session) => Ok(match &self.mailbox {
                Some(mailbox) => session.shared_mailbox(&mailbox.address),
                None => session.client(),
            }),
        }
    }

    /// Zugang zum geteilten Postfach `address` mit der Anmeldung dieses
    /// Kontos; ohne Zustimmung scheitert jeder Aufruf.
    pub(super) fn shared_mailbox(&self, address: &str) -> CommandResult<impl MailProvider + use<>> {
        match self.session()? {
            AccountSession::Microsoft(session) => Ok(session.shared_mailbox(address)),
        }
    }

    /// Zugang zur Abwesenheitsnotiz; ohne Zustimmung scheitert jeder Aufruf.
    pub(super) fn auto_replies(&self) -> CommandResult<impl AutoReplyProvider + use<>> {
        match self.session()? {
            AccountSession::Microsoft(session) => Ok(session.auto_replies()),
        }
    }

    /// Entfernt, was der Schlüsselbund zu diesem Konto hat.
    async fn forget_secret(&self) -> CommandResult<()> {
        match &self.session {
            AccountSession::Microsoft(session) => Ok(session.current().forget().await?),
        }
    }

    /// Beendet, was noch läuft, und wartet, bis nichts mehr schreibt.
    async fn retire(&self) {
        self.sign_out_signal.raise();
        self.drop_rule_job();
        for lock in [
            &self.sync_lock,
            &self.calendar_lock,
            &self.pending_lock,
            &self.contacts_lock,
        ] {
            drop(lock.lock().await);
        }
    }
}

pub(super) fn signed_out() -> CommandError {
    CommandError::new(ErrorKind::SignedOut, texts::auth::signed_out())
}

/// Die angemeldeten Konten in der Reihenfolge ihrer Anmeldung.
#[derive(Default)]
pub(super) struct Accounts {
    list: StdRwLock<Vec<Arc<AccountState>>>,
    /// An- und Abmelden nacheinander; dazwischen liegen Schlüsselbund und Datenbank.
    pub(super) changing: Mutex<()>,
}

impl Accounts {
    pub(super) fn all(&self) -> Vec<Arc<AccountState>> {
        self.list.read().expect("Sperre nicht vergiftet").clone()
    }

    pub(super) fn get(&self, id: &str) -> Option<Arc<AccountState>> {
        let list = self.list.read().expect("Sperre nicht vergiftet");
        list.iter().find(|a| a.id == id).cloned()
    }

    fn take(&self, id: &str) -> Option<Arc<AccountState>> {
        let mut list = self.list.write().expect("Sperre nicht vergiftet");
        let at = list.iter().position(|a| a.id == id)?;
        Some(list.remove(at))
    }

    fn sort_like(&self, order: &[String]) {
        let mut list = self.list.write().expect("Sperre nicht vergiftet");
        list.sort_by_key(|a| order.iter().position(|id| *id == a.id));
    }

    pub(super) fn push(&self, account: Arc<AccountState>) {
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

    /// Wie `account`, aber nur das Konto eines Menschen: Kalender, Kontakte und
    /// Abwesenheitsnotiz gibt es bei geteilten Postfächern nicht.
    pub(super) fn person(&self, id: &str) -> CommandResult<Arc<AccountState>> {
        let account = self.account(id)?;
        if account.mailbox.is_some() {
            return Err(CommandError::new(
                ErrorKind::Invalid,
                texts::mailboxes::not_here(),
            ));
        }
        Ok(account)
    }

    /// Stellt die Konten aus der Datenbank wieder her, ohne Netzwerkzugriff;
    /// das Token holt erst der erste Abgleich.
    pub(super) async fn restore_accounts(&self) -> sqlx::Result<()> {
        let stored = db::list_accounts(&self.db).await?;
        let order: Vec<String> = stored.iter().map(|s| s.account.id.clone()).collect();
        // Geteilte Postfächer brauchen die Sitzung ihres Kontos.
        let (mailboxes, own): (Vec<_>, Vec<_>) =
            stored.into_iter().partition(|s| s.mailbox.is_some());
        for stored in own {
            if let Some(account) = self.restore(&stored) {
                if stored.registration.is_none() {
                    let registration = account.registration();
                    db::set_registration(&self.db, account.id(), &registration).await?;
                }
                self.accounts.push(account);
            }
        }
        for StoredAccount {
            account, mailbox, ..
        } in mailboxes
        {
            if let Some(mailbox) = mailbox
                && let Some(owner) = self.accounts.get(&mailbox.owner_id)
            {
                let shared = SharedMailbox::new(mailbox.owner_id, account.email, mailbox.options);
                let restored = AccountState::for_mailbox(account.id, &owner, shared);
                self.accounts.push(Arc::new(restored));
            }
        }
        self.accounts.sort_like(&order);
        Ok(())
    }

    /// `None`, wenn Einrichtung oder Schlüsselbund fehlen.
    fn restore(&self, stored: &StoredAccount) -> Option<Arc<AccountState>> {
        match stored.provider {
            ProviderKind::Microsoft => self.restore_microsoft(stored),
        }
    }

    fn restore_microsoft(&self, stored: &StoredAccount) -> Option<Arc<AccountState>> {
        let (Ok(config), Ok(store)) = (&self.config, &self.store) else {
            return None;
        };
        let config = match &stored.registration {
            Some(registration) => config.for_account(registration),
            None => config.clone(),
        };
        let id = stored.account.id.clone();
        let session = Session::restore(config, self.http.clone(), store.clone(), id);
        Some(Arc::new(AccountState::microsoft(self.db.clone(), session)))
    }

    /// Übernimmt eine erfolgreiche Anmeldung bei Microsoft; andere Konten bleiben. War das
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

        if let Some(known) = self.accounts.get(&account.id) {
            match &known.session {
                AccountSession::Microsoft(current) => current.renew(session),
            }
            return Ok(None);
        }
        let added = Arc::new(AccountState::microsoft(self.db.clone(), session));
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

    /// Meldet ein Konto ab, mit seinen geteilten Postfächern, oder entfernt ein
    /// geteiltes Postfach; die anderen merken davon nichts.
    pub(super) async fn dismiss(&self, id: &str) -> CommandResult<()> {
        // Laufendes gleich abbrechen, auch wenn gerade noch eine Anmeldung an der Reihe ist.
        for account in self.accounts.all() {
            if account.id == id || account.person_id() == id {
                account.sign_out_signal.raise();
            }
        }
        let _changing = self.accounts.changing.lock().await;
        let accounts = db::list_accounts(&self.db).await?;
        match accounts.iter().find(|a| a.account.id == id) {
            Some(stored) => self.remove(stored).await,
            None => Ok(()),
        }
    }

    /// Entfernt das Token aus dem Schlüsselbund und alle Daten des Kontos aus
    /// der Datenbank. Ein geteiltes Postfach hat kein eigenes Token. Nur mit
    /// der Sperre `changing` aufrufen.
    async fn remove(&self, stored: &StoredAccount) -> CommandResult<()> {
        let id = &stored.account.id;
        for account in self.accounts.all() {
            if account.mailbox.is_some() && (account.id == *id || account.person_id() == id) {
                self.accounts.take(&account.id);
                account.retire().await;
            }
        }
        if stored.mailbox.is_some() {
            db::remove_account(&self.db, id).await?;
            return Ok(());
        }
        // Nicht in der Liste steht es, wenn ein früheres Abmelden auf halbem Weg scheiterte.
        let account = self.accounts.take(id).or_else(|| self.restore(stored));
        if let Some(account) = account {
            account.retire().await;
            account.forget_secret().await?;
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
    /// Die Oberfläche, denn sie zeigt das Konto gerade, vielleicht neben anderen.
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
    let general = state.settings().general;
    let joint = general.all_accounts.then(|| state.joint_accounts());
    let shown = shown_at_start(&accounts, joint.as_deref(), general.last_account.as_deref());
    for account in &accounts {
        let first = if shown.contains(&account.id()) {
            FirstSync::ByInterface
        } else {
            FirstSync::Soon
        };
        run_in_background(app, account, first);
    }
}

/// Womit die Oberfläche beginnt: mit allen aus `joint`, sofern es mehrere
/// sind, sonst mit dem zuletzt gezeigten Konto oder dem ersten.
pub(super) fn shown_at_start<'a>(
    accounts: &'a [Arc<AccountState>],
    joint: Option<&'a [Arc<AccountState>]>,
    last: Option<&str>,
) -> Vec<&'a str> {
    if let Some(joint) = joint.filter(|joint| joint.len() > 1) {
        return joint.iter().map(|a| a.id()).collect();
    }
    accounts
        .iter()
        .find(|a| Some(a.id()) == last)
        .or(accounts.first())
        .map(|a| a.id())
        .into_iter()
        .collect()
}

/// Jedes Konto läuft für sich: Ist eins offline oder seine Anmeldung
/// abgelaufen, geht es bei den anderen weiter.
pub(super) fn run_in_background(app: &AppHandle, account: &Arc<AccountState>, first: FirstSync) {
    tauri::async_runtime::spawn(super::auto_sync(app.clone(), account.clone(), first));
    tauri::async_runtime::spawn(super::send_scheduled(app.clone(), account.clone()));
}
