//! Der Zustand, den Kommandos und Hintergrund teilen: Datenbank, Einrichtung,
//! Einstellungen und die angemeldeten Konten.

use std::future::Future;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use tokio::sync::watch;

use crate::accounts::mailbox::SharedMailbox;
use crate::accounts::{AccountState, Accounts, NewLogin, signed_out};
use crate::auth::{
    self, AuthError, ConfigError, GoogleConfig, KeyringStore, MicrosoftConfig, Session,
};
use crate::db::{self, Db, StoredAccount};
use crate::error::{CommandError, CommandResult, ErrorKind};
use crate::google::account::Login as GoogleLogin;
use crate::imap::{Access, Connector, ImapError, Server};
use crate::language;
use crate::model::{Account, MailServer, OutgoingServer};
use crate::provider::{Capabilities, ProviderError, ProviderKind};
use crate::settings::{Loaded, Problem, Settings};
use crate::smtp::Outgoing;
use crate::texts;

pub struct AppState {
    pub(crate) db: Db,
    /// Bisherige Datenbank, falls sie sich beim Start nicht öffnen ließ.
    pub(crate) set_aside: Option<PathBuf>,
    /// Einrichtung je Anbieter; fehlt eine, geht der andere trotzdem.
    pub(crate) microsoft: Result<MicrosoftConfig, ConfigError>,
    pub(crate) google: Result<GoogleConfig, ConfigError>,
    pub(crate) config_path: PathBuf,
    pub(crate) store: Result<Arc<KeyringStore>, String>,
    pub(crate) http: reqwest::Client,
    /// Für große Inhalte, siehe [`auth::upload_client`].
    pub(crate) uploads: reqwest::Client,
    /// Für Mailserver; entsteht mit dem ersten IMAP-Konto, siehe `connector`.
    pub(crate) connector: OnceLock<Connector>,
    /// Die angemeldeten Konten, jedes mit eigener Sitzung; siehe `accounts`.
    pub(crate) accounts: Accounts,
    /// Laufende Anmeldung, damit ein zweiter Versuch oder „Abbrechen“ sie beenden kann.
    pub(crate) browser_round: std::sync::Mutex<Option<BrowserRound>>,
    /// Einstellungen aus `settings.json`; siehe `settings.rs`.
    pub(crate) settings: std::sync::RwLock<SettingsSlot>,
    pub(crate) settings_path: PathBuf,
    /// Weckt den Abruf im Hintergrund bei jedem Konto, wenn sich seine
    /// Einstellungen geändert haben.
    pub(crate) settings_changed: watch::Sender<()>,
}

impl AppState {
    /// Liest Konfiguration, Einstellungen und Konten.
    pub async fn load(opened: db::Opened, config_dir: PathBuf) -> Result<Self, sqlx::Error> {
        let db::Opened { db, set_aside } = opened;
        let microsoft = MicrosoftConfig::load(&config_dir);
        let google = GoogleConfig::load(&config_dir);
        let settings_path = config_dir.join(crate::settings::SETTINGS_FILE);
        let settings = SettingsSlot::from(crate::settings::load_at_start(&settings_path));
        settings.apply_language();
        let store = KeyringStore::init()
            .map(Arc::new)
            .map_err(|e| e.to_string());
        let http = auth::http_client();
        let state = Self {
            db,
            set_aside,
            microsoft,
            google,
            config_path: config_dir.join(auth::config::CONFIG_FILE),
            store,
            http,
            uploads: auth::upload_client(),
            connector: OnceLock::new(),
            accounts: Accounts::default(),
            browser_round: std::sync::Mutex::new(None),
            settings: std::sync::RwLock::new(settings),
            settings_path,
            settings_changed: watch::Sender::new(()),
        };
        db::delete_overtaken_drafts(&state.db).await?;
        state.restore_accounts().await?;
        Ok(state)
    }

    /// Die geltenden Einstellungen.
    pub fn settings(&self) -> Settings {
        self.settings
            .read()
            .expect("Sperre nicht vergiftet")
            .settings
            .clone()
    }
}

// ---------- Einstellungen ----------

/// Einstellungen im Speicher, samt dem, was beim Start beim Lesen auffiel.
pub(crate) struct SettingsSlot {
    pub(crate) settings: Settings,
    /// Es gibt noch keine Datei; gilt bis zum ersten Speichern.
    pub(crate) fresh: bool,
    pub(crate) problem: Option<Problem>,
}

impl From<Loaded> for SettingsSlot {
    fn from(loaded: Loaded) -> Self {
        let mut settings = loaded.settings;
        if loaded.fresh {
            settings.general.language = language::FALLBACK;
        }
        Self {
            settings,
            fresh: loaded.fresh,
            problem: loaded.problem,
        }
    }
}

impl SettingsSlot {
    /// Neue Texte des Kerns entstehen ab jetzt in der eingestellten Sprache.
    pub(crate) fn apply_language(&self) {
        texts::set_language(language::effective(self.settings.general.language));
    }
}

// ---------- Browser ----------

/// Eine Runde durch den Browser, die noch auf die Rückkehr wartet.
pub(crate) struct BrowserRound {
    task: tokio::task::AbortHandle,
    /// Konto, für das jemand zustimmen oder sich neu anmelden soll; `None`,
    /// wenn ein Konto dazukommt.
    pub(crate) account_id: Option<String>,
}

impl AppState {
    /// Führt eine Runde durch den Browser aus, die `cancel_sign_in` beenden
    /// kann. Eine frühere, die noch wartet, endet damit.
    pub(crate) async fn in_browser<T: Send + 'static>(
        &self,
        account_id: Option<&str>,
        work: impl Future<Output = Result<T, AuthError>> + Send + 'static,
    ) -> CommandResult<T> {
        let task = tokio::spawn(work);
        let round = BrowserRound {
            task: task.abort_handle(),
            account_id: account_id.map(str::to_owned),
        };
        if let Some(previous) = self.browser_round().replace(round) {
            previous.task.abort();
        }
        match task.await {
            Ok(result) => Ok(result?),
            Err(e) if e.is_cancelled() => Err(CommandError::new(
                ErrorKind::Cancelled,
                texts::auth::cancelled(),
            )),
            Err(e) => Err(CommandError::new(ErrorKind::Other, e.to_string())),
        }
    }

    /// Beendet die laufende Runde, wenn `applies` für sie gilt.
    pub(crate) fn stop_browser_round(&self, applies: impl FnOnce(&BrowserRound) -> bool) {
        if let Some(round) = self.browser_round().take_if(|round| applies(round)) {
            round.task.abort();
        }
    }

    fn browser_round(&self) -> std::sync::MutexGuard<'_, Option<BrowserRound>> {
        self.browser_round.lock().expect("Sperre nicht vergiftet")
    }
}

// ---------- Konten ----------

impl AppState {
    /// Das Konto mit dieser ID; `SignedOut`, wenn es nicht (mehr) angemeldet ist.
    pub(crate) fn account(&self, id: &str) -> CommandResult<Arc<AccountState>> {
        self.accounts.get(id).ok_or_else(signed_out)
    }

    /// Wie `account`, aber nur, wenn das Konto kann, wonach `has` fragt. Ein geteiltes Postfach
    /// zählt mit, anders als bei `capable`.
    pub(crate) fn mailbox_able(
        &self,
        id: &str,
        has: impl FnOnce(Capabilities) -> bool,
    ) -> CommandResult<Arc<AccountState>> {
        let account = self.account(id)?;
        account.require(has)?;
        Ok(account)
    }

    /// Wie `account`, aber nur das Konto eines Menschen, kein geteiltes Postfach.
    pub(crate) fn person(&self, id: &str) -> CommandResult<Arc<AccountState>> {
        let account = self.account(id)?;
        if account.mailbox.is_some() {
            return Err(CommandError::new(
                ErrorKind::Invalid,
                texts::mailboxes::not_here(),
            ));
        }
        Ok(account)
    }

    /// Wie `person`, aber nur, wenn das Konto kann, wonach `has` fragt.
    pub(crate) fn capable(
        &self,
        id: &str,
        has: impl FnOnce(Capabilities) -> bool,
    ) -> CommandResult<Arc<AccountState>> {
        let account = self.person(id)?;
        account.require(has)?;
        Ok(account)
    }

    /// Stellt die Konten aus der Datenbank wieder her, ohne Netzwerkzugriff;
    /// das Token holt erst der erste Abgleich.
    pub(crate) async fn restore_accounts(&self) -> sqlx::Result<()> {
        let stored = db::list_accounts(&self.db).await?;
        let order: Vec<String> = stored.iter().map(|s| s.account.id.clone()).collect();
        // Geteilte Postfächer brauchen die Sitzung ihres Kontos.
        let (mailboxes, own): (Vec<_>, Vec<_>) =
            stored.into_iter().partition(|s| s.mailbox.is_some());
        for stored in own {
            if let Some(account) = self.restore(&stored) {
                if stored.registration.is_none()
                    && let Some(registration) = account.registration()
                {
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
            ProviderKind::Google => self.restore_google(stored),
            ProviderKind::Imap => {
                let server = stored.mail_server.as_ref()?;
                let access = self
                    .mail_access(&stored.account.id, server, stored.outgoing_server.as_ref())
                    .ok()?;
                let account = AccountState::imap(self.db.clone(), access, stored.local_calendar);
                Some(Arc::new(account))
            }
        }
    }

    /// Baut Verbindungen zu Mailservern auf. Die Zertifikate des Systems zu lesen
    /// kostet Zeit; das geschieht einmal, und nur, wenn es ein IMAP-Konto gibt.
    pub(crate) fn connector(&self) -> Result<Connector, ImapError> {
        if let Some(connector) = self.connector.get() {
            return Ok(connector.clone());
        }
        let connector = Connector::system()?;
        Ok(self.connector.get_or_init(|| connector).clone())
    }

    /// Womit sich das IMAP-Konto `account_id` anmeldet, sobald es etwas braucht.
    pub(crate) fn mail_access(
        &self,
        account_id: &str,
        server: &MailServer,
        outgoing: Option<&OutgoingServer>,
    ) -> CommandResult<Access> {
        let outgoing = match outgoing {
            Some(outgoing) => Some(Outgoing {
                server: Server::new(&outgoing.host, outgoing.port).map_err(ProviderError::from)?,
                encryption: outgoing.encryption,
                user: outgoing.user.clone(),
            }),
            None => None,
        };
        Ok(Access {
            connector: self.connector().map_err(ProviderError::from)?,
            server: Server::new(&server.host, server.port).map_err(ProviderError::from)?,
            user: server.user.clone(),
            outgoing,
            account_id: account_id.to_owned(),
            secrets: self.keyring()?,
        })
    }

    /// Der Schlüsselbund, oder warum er fehlt.
    pub(crate) fn keyring(&self) -> CommandResult<Arc<KeyringStore>> {
        self.store
            .clone()
            .map_err(|e| CommandError::new(ErrorKind::Other, texts::auth::keyring(&e)))
    }

    fn restore_microsoft(&self, stored: &StoredAccount) -> Option<Arc<AccountState>> {
        let (Ok(config), Ok(store)) = (&self.microsoft, &self.store) else {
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

    fn restore_google(&self, stored: &StoredAccount) -> Option<Arc<AccountState>> {
        let (Ok(config), Ok(store)) = (&self.google, &self.store) else {
            return None;
        };
        let id = stored.account.id.clone();
        let (config, http) = (config.clone(), self.http.clone());
        let session = Session::restore(config, http, store.clone(), id.clone());
        let login = GoogleLogin::new(session, self.uploads.clone(), stored.google.clone()?);
        Some(Arc::new(AccountState::google(self.db.clone(), id, login)))
    }

    /// Übernimmt eine erfolgreiche Anmeldung im Browser; andere Konten bleiben. War das
    /// Konto schon da, bekommt es nur die neue Sitzung und behält seine Daten.
    /// Gibt den Zustand zurück, wenn es neu dazukam.
    pub(crate) async fn admit(
        &self,
        account: &Account,
        login: impl Into<NewLogin>,
    ) -> CommandResult<Option<Arc<AccountState>>> {
        let login = login.into();
        let _changing = self.accounts.changing.lock().await;
        match &login {
            NewLogin::Microsoft(session) => {
                let name = account.display_name.as_deref();
                db::upsert_account(&self.db, &account.id, &account.email, name).await?;
                let registration = session.config().registration();
                db::set_registration(&self.db, &account.id, &registration).await?;
            }
            NewLogin::Google(login) => {
                db::upsert_google_account(&self.db, account, login.grant()).await?;
            }
        }

        if let Some(known) = self.accounts.get(&account.id) {
            known.renew(login)?;
            return Ok(None);
        }
        let db = self.db.clone();
        let added = Arc::new(match login {
            NewLogin::Microsoft(session) => AccountState::microsoft(db, *session),
            NewLogin::Google(login) => AccountState::google(db, account.id.clone(), login),
        });
        self.accounts.push(added.clone());
        Ok(Some(added))
    }

    /// Mailadresse des Kontos, wenn sie etwas unterscheidet: Mit nur einem
    /// Konto muss es niemand nennen.
    pub(crate) async fn distinguishing_name(&self, id: &str) -> Option<String> {
        if self.accounts.all().len() < 2 {
            return None;
        }
        let account = db::get_account(&self.db, id).await.ok()??;
        Some(account.email)
    }

    /// Meldet ein Konto ab, mit seinen geteilten Postfächern, oder entfernt ein
    /// geteiltes Postfach; die anderen merken davon nichts.
    pub(crate) async fn dismiss(&self, id: &str) -> CommandResult<()> {
        // Laufendes gleich abbrechen, auch wenn gerade noch eine Anmeldung an der Reihe ist.
        for account in self.accounts.all() {
            if account.id() == id || account.person_id() == id {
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
            if account.mailbox.is_some() && (account.id() == id || account.person_id() == id) {
                self.accounts.take(account.id());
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

    /// Was unter „Alle Konten“ steht: jedes Konto, von den geteilten
    /// Postfächern nur die eingeschalteten.
    pub(crate) fn joint_accounts(&self) -> Vec<Arc<AccountState>> {
        let mut accounts = self.accounts.all();
        accounts.retain(|a| a.joins());
        accounts
    }
}
