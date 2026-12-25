//! Zustand je Konto. Jedes angemeldete Konto hat seine eigene Sitzung, eigene
//! Sperren und einen eigenen Abruf im Hintergrund, damit keins auf ein anderes
//! wartet und Abmelden nur das jeweilige Konto trifft.
//!
//! Geteilte Postfächer (`mailbox.rs`) stehen in derselben Liste:
//! Auch sie haben eigene Sperren und einen eigenen Abruf, nur die Sitzung ist
//! die des Kontos, über das sie laufen.
//!
//! Ein „aktives“ Konto kennt der Kern nicht: Jedes Kommando zu einem Postfach
//! nennt seins (`AppState::account`). Sonst landete eine Aktion, die noch
//! unterwegs ist, beim Umschalten im falschen Konto.

pub mod interrupt;
pub mod interval;
pub mod mailbox;

use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex as StdMutex, RwLock as StdRwLock};

use tokio::sync::{Mutex, Notify};

use crate::auth::{KeyringStore, Registration, Session};
use crate::background::calendar::OTHER_CALENDARS_INTERVAL;
use crate::background::contacts::CONTACTS_INTERVAL;
use crate::background::rule_jobs::JobSlot;
use crate::db::Db;
use crate::error::{CommandError, CommandResult, ErrorKind};
use crate::graph::account::{MicrosoftClient, MicrosoftSession};
use crate::provider::{AutoReplyProvider, Capabilities, MailProvider};
use crate::texts;
use interrupt::SignOutSignal;
use interval::Interval;
use mailbox::SharedMailbox;

pub(crate) type KeyringSession = Session<KeyringStore>;

/// Zugang eines Kontos zu seinem Anbieter.
pub(crate) type AccountClient = MicrosoftClient;

/// Womit ein Konto bei seinem Anbieter angemeldet ist. Geteilte Postfächer
/// haben die Anmeldung ihres Kontos; eine neue gilt dann auch für sie.
#[derive(Clone)]
enum AccountSession {
    Microsoft(MicrosoftSession),
}

/// Ein angemeldetes Konto oder ein geteiltes Postfach. Nach dem Abmelden beginnt nichts Neues mehr damit;
/// eine neue Anmeldung legt einen neuen Zustand an.
pub struct AccountState {
    pub(crate) db: Db,
    id: String,
    /// Die Sperren bleiben bei einer neuen Anmeldung, sonst ginge eine Mail
    /// doppelt hinaus.
    session: AccountSession,
    /// `None` beim Konto selbst.
    pub(crate) mailbox: Option<SharedMailbox>,
    /// Bricht beim Abmelden laufende Abgleiche ab.
    pub(crate) sign_out_signal: SignOutSignal,
    /// Verhindert, dass zwei Abgleiche gleichzeitig laufen.
    pub(crate) sync_lock: Mutex<()>,
    /// Verhindert, dass zwei Vorabladungen von Mailtexten gleichzeitig laufen.
    pub(crate) prefetch_lock: Mutex<()>,
    /// Verhindert, dass die Outbox doppelt abgearbeitet oder währenddessen verändert wird.
    pub(crate) outbox_lock: Mutex<()>,
    /// Eine Mail mit eigenem Zeitpunkt kam in die Outbox; siehe `background/send_later.rs`.
    pub(crate) outbox_scheduled: Notify,
    /// Verhindert, dass zwei Kalenderabgleiche gleichzeitig laufen.
    pub(crate) calendar_lock: Mutex<()>,
    /// Verhindert, dass die allgemeine Outbox doppelt abgearbeitet wird.
    pub(crate) pending_lock: Mutex<()>,
    /// Takt für Kalenderliste und weitere Kalender im Hintergrund.
    pub(crate) other_calendars_interval: Interval,
    /// Verhindert, dass zwei Kontaktabgleiche gleichzeitig laufen.
    pub(crate) contacts_lock: Mutex<()>,
    /// Takt für die Kontakte im Hintergrund.
    pub(crate) contacts_interval: Interval,
    /// Der Anbieter hat `/me/people` verweigert; bis zum nächsten Start nicht mehr fragen.
    pub(crate) people_denied: AtomicBool,
    /// Lauf der Regeln über vorhandene Mails; siehe `background/rule_jobs.rs`.
    pub(crate) rule_job: StdMutex<Option<JobSlot>>,
}

impl AccountState {
    /// Ein Microsoft-Konto.
    pub(crate) fn microsoft(db: Db, session: KeyringSession) -> Self {
        let id = session.account_id().to_owned();
        let session = AccountSession::Microsoft(MicrosoftSession::new(session));
        Self::build(db, id, session, None)
    }

    /// Ein geteiltes Postfach, das über die Anmeldung von `owner` läuft.
    pub(crate) fn for_mailbox(id: String, owner: &AccountState, mailbox: SharedMailbox) -> Self {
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
    pub(crate) fn id(&self) -> &str {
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
    pub(crate) fn microsoft_session(&self) -> CommandResult<Arc<KeyringSession>> {
        match self.session()? {
            AccountSession::Microsoft(session) => Ok(session.current()),
        }
    }

    /// Übernimmt eine neue Anmeldung desselben Kontos.
    pub(crate) fn renew(&self, session: KeyringSession) {
        match &self.session {
            AccountSession::Microsoft(current) => current.renew(session),
        }
    }

    /// App-Registrierung, zu der das Token dieses Kontos gehört.
    pub(crate) fn registration(&self) -> Registration {
        match &self.session {
            AccountSession::Microsoft(session) => session.registration(),
        }
    }

    /// Was dieses Konto kann. Ein geteiltes Postfach hat nur Mail.
    pub(crate) fn capabilities(&self) -> Capabilities {
        let own = match &self.session {
            AccountSession::Microsoft(session) => session.capabilities(),
        };
        if self.mailbox.is_none() {
            return own;
        }
        Capabilities {
            categories: own.categories,
            ..Capabilities::default()
        }
    }

    /// Ob Adressvorschläge auch vom Anbieter kommen sollen.
    pub(crate) fn suggests_people(&self) -> bool {
        match &self.session {
            AccountSession::Microsoft(session) => session.suggests_people(),
        }
    }

    /// ID des Kontos, dem Kalender und Kontakte gehören: bei einem geteilten
    /// Postfach das, über das es läuft.
    pub(crate) fn person_id(&self) -> &str {
        self.mailbox.as_ref().map_or(&self.id, |m| &m.owner_id)
    }

    /// Zugang zum Postfach beim Anbieter und zu dem, was das Konto sonst hat.
    pub(crate) fn client(&self) -> CommandResult<AccountClient> {
        match self.session()? {
            AccountSession::Microsoft(session) => Ok(match &self.mailbox {
                Some(mailbox) => session.shared_mailbox(&mailbox.address),
                None => session.client(),
            }),
        }
    }

    /// Zugang zum geteilten Postfach `address` mit der Anmeldung dieses
    /// Kontos; ohne Zustimmung scheitert jeder Aufruf.
    pub(crate) fn shared_mailbox(&self, address: &str) -> CommandResult<impl MailProvider + use<>> {
        match self.session()? {
            AccountSession::Microsoft(session) => Ok(session.shared_mailbox(address)),
        }
    }

    /// Zugang zur Abwesenheitsnotiz; ohne Zustimmung scheitert jeder Aufruf.
    pub(crate) fn auto_replies(&self) -> CommandResult<impl AutoReplyProvider + use<>> {
        match self.session()? {
            AccountSession::Microsoft(session) => Ok(session.auto_replies()),
        }
    }

    /// Entfernt, was der Schlüsselbund zu diesem Konto hat.
    pub(crate) async fn forget_secret(&self) -> CommandResult<()> {
        match &self.session {
            AccountSession::Microsoft(session) => Ok(session.current().forget().await?),
        }
    }

    /// Beendet, was noch läuft, und wartet, bis nichts mehr schreibt.
    pub(crate) async fn retire(&self) {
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

pub(crate) fn signed_out() -> CommandError {
    CommandError::new(ErrorKind::SignedOut, texts::auth::signed_out())
}

/// Die angemeldeten Konten in der Reihenfolge ihrer Anmeldung.
#[derive(Default)]
pub(crate) struct Accounts {
    list: StdRwLock<Vec<Arc<AccountState>>>,
    /// An- und Abmelden nacheinander; dazwischen liegen Schlüsselbund und Datenbank.
    pub(crate) changing: Mutex<()>,
}

impl Accounts {
    pub(crate) fn all(&self) -> Vec<Arc<AccountState>> {
        self.list.read().expect("Sperre nicht vergiftet").clone()
    }

    pub(crate) fn get(&self, id: &str) -> Option<Arc<AccountState>> {
        let list = self.list.read().expect("Sperre nicht vergiftet");
        list.iter().find(|a| a.id == id).cloned()
    }

    pub(crate) fn take(&self, id: &str) -> Option<Arc<AccountState>> {
        let mut list = self.list.write().expect("Sperre nicht vergiftet");
        let at = list.iter().position(|a| a.id == id)?;
        Some(list.remove(at))
    }

    pub(crate) fn sort_like(&self, order: &[String]) {
        let mut list = self.list.write().expect("Sperre nicht vergiftet");
        list.sort_by_key(|a| order.iter().position(|id| *id == a.id));
    }

    pub(crate) fn push(&self, account: Arc<AccountState>) {
        self.list
            .write()
            .expect("Sperre nicht vergiftet")
            .push(account);
    }
}
