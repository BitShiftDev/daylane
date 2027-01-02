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

mod client;
pub mod interrupt;
pub mod interval;
pub mod mailbox;

use std::collections::HashSet;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex as StdMutex, RwLock as StdRwLock};

use tokio::sync::{Mutex, Notify};

use crate::auth::Registration;
use crate::background::calendar::OTHER_CALENDARS_INTERVAL;
use crate::background::contacts::CONTACTS_INTERVAL;
use crate::background::rule_jobs::JobSlot;
use crate::db::Db;
use crate::error::{CommandError, CommandResult, ErrorKind};
use crate::google::GoogleClient;
use crate::google::account::{GoogleSession, Login as GoogleLogin};
pub(crate) use crate::graph::account::KeyringSession;
use crate::graph::account::MicrosoftSession;
use crate::imap::{Access, ImapSession};
use crate::model::{MailServer, MailboxChanges};
use crate::provider::{
    AutoReplyProvider, Capabilities, MailProvider, ProviderError, ProviderKind, Turns,
};
use crate::texts;
pub(crate) use client::AccountClient;
use interrupt::{LatestSearch, SignOutSignal};
use interval::Interval;
use mailbox::SharedMailbox;

/// Womit ein Konto bei seinem Anbieter angemeldet ist. Geteilte Postfächer
/// haben die Anmeldung ihres Kontos; eine neue gilt dann auch für sie.
#[derive(Clone)]
enum AccountSession {
    Microsoft(MicrosoftSession),
    Google(GoogleSession),
    Imap(ImapSession),
}

/// Eine Anmeldung, die gerade im Browser gelungen ist.
pub(crate) enum NewLogin {
    Microsoft(Box<KeyringSession>),
    Google(GoogleLogin),
}

impl From<KeyringSession> for NewLogin {
    fn from(session: KeyringSession) -> Self {
        Self::Microsoft(Box::new(session))
    }
}

impl From<GoogleLogin> for NewLogin {
    fn from(login: GoogleLogin) -> Self {
        Self::Google(login)
    }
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
    /// Die Suche beim Anbieter, auf deren Antwort noch jemand wartet.
    pub(crate) latest_search: LatestSearch,
    /// Verhindert, dass zwei Abgleiche gleichzeitig laufen.
    pub(crate) sync_lock: Mutex<()>,
    /// Schon gespeicherte Änderungen am ganzen Postfach, von denen noch niemand weiß. Bricht
    /// ein Abgleich danach ab, meldet sie der nächste.
    pub(crate) unreported: StdMutex<MailboxChanges>,
    /// Es fehlen noch ältere Mails; siehe `background/older_mail.rs`.
    pub(crate) older_mail: Notify,
    /// Verhindert, dass zwei Vorabladungen von Mailtexten gleichzeitig laufen. Enthält die IDs
    /// der Mails, an denen eine scheiterte; bis zum nächsten Start lässt sie diese aus.
    pub(crate) prefetch_lock: Mutex<HashSet<String>>,
    /// Verhindert, dass die Outbox doppelt abgearbeitet oder währenddessen verändert wird.
    pub(crate) outbox_lock: Mutex<()>,
    /// Wer gerade an welcher Mail der Outbox arbeitet.
    pub(crate) turns: Turns,
    /// Lädt der Anbieter Entwürfe neben allem anderen hoch, dann mit dieser Sperre statt mit
    /// `outbox_lock`. `next_upload` hat, wer als Nächster darauf wartet; mehr braucht es nicht.
    pub(crate) upload_lock: Mutex<()>,
    pub(crate) next_upload: Mutex<()>,
    /// Eine Mail mit eigenem Zeitpunkt kam in die Outbox; siehe `background/send_later.rs`.
    pub(crate) outbox_scheduled: Notify,
    /// Eine Mail ging hinaus, und erst der Abgleich bringt sie unter die Gesendeten.
    pub(crate) sync_soon: Notify,
    /// Ob der lokale Kalender eingeschaltet ist; `None`, wo es ihn nicht gibt. Siehe
    /// `crate::local_calendar`.
    pub(crate) local_calendar: Option<AtomicBool>,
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
    /// Regeln für Google-Konten sind fertig, aber noch nicht eingeschaltet; Tests tun es hier.
    #[cfg(test)]
    pub(crate) google_rules: AtomicBool,
}

impl AccountState {
    /// Ein Microsoft-Konto.
    pub(crate) fn microsoft(db: Db, session: KeyringSession) -> Self {
        let id = session.account_id().to_owned();
        let session = AccountSession::Microsoft(MicrosoftSession::new(session));
        Self::build(db, id, session, None)
    }

    /// Ein Google-Konto.
    pub(crate) fn google(db: Db, id: String, login: GoogleLogin) -> Self {
        let session = GoogleSession::new(db.clone(), id.clone(), login);
        let session = AccountSession::Google(session);
        Self::build(db, id, session, None)
    }

    /// Ein Konto über IMAP; `local_calendar`: mit eingeschaltetem lokalem Kalender.
    pub(crate) fn imap(db: Db, access: Access, local_calendar: bool) -> Self {
        let id = access.account_id.clone();
        let session = AccountSession::Imap(ImapSession::new(db.clone(), access));
        Self {
            local_calendar: Some(AtomicBool::new(local_calendar)),
            ..Self::build(db, id, session, None)
        }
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
            latest_search: LatestSearch::default(),
            sync_lock: Mutex::new(()),
            unreported: StdMutex::default(),
            older_mail: Notify::new(),
            prefetch_lock: Mutex::default(),
            outbox_lock: Mutex::new(()),
            turns: Turns::default(),
            upload_lock: Mutex::new(()),
            next_upload: Mutex::new(()),
            outbox_scheduled: Notify::new(),
            sync_soon: Notify::new(),
            local_calendar: None,
            calendar_lock: Mutex::new(()),
            pending_lock: Mutex::new(()),
            other_calendars_interval: Interval::new(OTHER_CALENDARS_INTERVAL),
            contacts_lock: Mutex::new(()),
            contacts_interval: Interval::new(CONTACTS_INTERVAL),
            people_denied: AtomicBool::new(false),
            rule_job: StdMutex::new(None),
            #[cfg(test)]
            google_rules: AtomicBool::new(false),
        }
    }

    /// Schlüssel aller Daten: die unveränderliche Benutzer-ID beim Anbieter,
    /// bei IMAP und einem geteilten Postfach eine eigene.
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

    /// Die Anmeldung bei Microsoft; bei anderen Anbietern `Unsupported`.
    fn microsoft_account(&self) -> CommandResult<&MicrosoftSession> {
        match self.session()? {
            AccountSession::Microsoft(session) => Ok(session),
            AccountSession::Google(_) | AccountSession::Imap(_) => {
                Err(ProviderError::Unsupported.into())
            }
        }
    }

    /// Die Sitzung bei Microsoft, etwa um eine Zustimmung einzuholen.
    pub(crate) fn microsoft_session(&self) -> CommandResult<Arc<KeyringSession>> {
        Ok(self.microsoft_account()?.current())
    }

    /// Die Anmeldung beim Mailserver; bei anderen Anbietern `Unsupported`.
    pub(crate) fn imap_session(&self) -> CommandResult<&ImapSession> {
        match self.session()? {
            AccountSession::Imap(session) => Ok(session),
            AccountSession::Microsoft(_) | AccountSession::Google(_) => {
                Err(ProviderError::Unsupported.into())
            }
        }
    }

    /// Übernimmt eine neue Anmeldung desselben Kontos.
    pub(crate) fn renew(&self, login: NewLogin) -> CommandResult<()> {
        match (self.session()?, login) {
            (AccountSession::Microsoft(known), NewLogin::Microsoft(session)) => {
                known.renew(*session);
            }
            (AccountSession::Google(known), NewLogin::Google(login)) => known.renew(login),
            _ => return Err(ProviderError::Unsupported.into()),
        }
        Ok(())
    }

    /// Bei wem das Konto ist; ein geteiltes Postfach beim Anbieter seines Kontos.
    pub(crate) fn provider(&self) -> ProviderKind {
        match &self.session {
            AccountSession::Microsoft(_) => ProviderKind::Microsoft,
            AccountSession::Google(_) => ProviderKind::Google,
            AccountSession::Imap(_) => ProviderKind::Imap,
        }
    }

    /// App-Registrierung, zu der das Token dieses Kontos gehört; nur bei Microsoft.
    pub(crate) fn registration(&self) -> Option<Registration> {
        match &self.session {
            AccountSession::Microsoft(session) => Some(session.registration()),
            AccountSession::Google(_) | AccountSession::Imap(_) => None,
        }
    }

    /// Wo das Postfach liegt; nur bei IMAP.
    pub(crate) fn mail_server(&self) -> Option<MailServer> {
        match &self.session {
            AccountSession::Imap(session) => Some(session.server()),
            AccountSession::Microsoft(_) | AccountSession::Google(_) => None,
        }
    }

    /// Was dieses Konto kann. Ein geteiltes Postfach hat nur Mail.
    pub(crate) fn capabilities(&self) -> Capabilities {
        let own = match &self.session {
            AccountSession::Microsoft(session) => session.capabilities(),
            AccountSession::Google(_) => Capabilities {
                changes_mail: true,
                sends: true,
                labels: true,
                #[cfg(test)]
                rules: self.google_rules.load(std::sync::atomic::Ordering::Relaxed),
                ..Capabilities::default()
            },
            AccountSession::Imap(_) => Capabilities {
                calendar: self.has_local_calendar(),
                ..Capabilities::whole_mailbox()
            },
        };
        if self.mailbox.is_none() {
            return own;
        }
        Capabilities {
            categories: own.categories,
            ..Capabilities::whole_mailbox()
        }
    }

    /// Scheitert, wenn das Konto nicht kann, wonach `has` fragt. Gehört vor alles, was daran
    /// etwas ändert, auch wenn es erst einmal lokal bleibt.
    pub(crate) fn require(&self, has: impl FnOnce(Capabilities) -> bool) -> CommandResult<()> {
        if has(self.capabilities()) {
            return Ok(());
        }
        Err(CommandError::new(
            ErrorKind::Invalid,
            texts::provider::unsupported(),
        ))
    }

    /// Ob Adressvorschläge auch vom Anbieter kommen sollen.
    pub(crate) fn suggests_people(&self) -> bool {
        match &self.session {
            AccountSession::Microsoft(session) => session.suggests_people(),
            AccountSession::Google(_) | AccountSession::Imap(_) => false,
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
            AccountSession::Microsoft(session) => {
                Ok(AccountClient::Microsoft(match &self.mailbox {
                    Some(mailbox) => session.shared_mailbox(&mailbox.address),
                    None => session.client(),
                }))
            }
            AccountSession::Google(session) => Ok(AccountClient::Google(session.client())),
            AccountSession::Imap(session) => Ok(AccountClient::Imap(session.client())),
        }
    }

    /// Zugang zu Gmail, für das, was nur dort geht.
    pub(crate) fn gmail(&self) -> CommandResult<GoogleClient> {
        match self.session()? {
            AccountSession::Google(session) => Ok(session.client()),
            AccountSession::Microsoft(_) | AccountSession::Imap(_) => {
                Err(ProviderError::Unsupported.into())
            }
        }
    }

    /// Zugang zum geteilten Postfach `address` mit der Anmeldung dieses
    /// Kontos; ohne Zustimmung scheitert jeder Aufruf.
    pub(crate) fn shared_mailbox(&self, address: &str) -> CommandResult<impl MailProvider + use<>> {
        Ok(self.microsoft_account()?.shared_mailbox(address))
    }

    /// Zugang zur Abwesenheitsnotiz; ohne Zustimmung scheitert jeder Aufruf.
    pub(crate) fn auto_replies(&self) -> CommandResult<impl AutoReplyProvider + use<>> {
        Ok(self.microsoft_account()?.auto_replies())
    }

    /// Entfernt, was der Schlüsselbund zu diesem Konto hat.
    pub(crate) async fn forget_secret(&self) -> CommandResult<()> {
        match &self.session {
            AccountSession::Microsoft(session) => Ok(session.current().forget().await?),
            AccountSession::Google(session) => Ok(session.forget().await?),
            AccountSession::Imap(session) => Ok(session.forget().await?),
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
