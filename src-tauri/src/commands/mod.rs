//! Tauri-Kommandos für die Oberfläche und der Zustand, den sie teilen.
//!
//! Die Oberfläche bekommt nur fertige Daten und Fehlerarten, nie Tokens.
//! Welche Kommandos sie aufrufen darf, regelt `capabilities/default.json`.

use std::future::Future;
use std::path::PathBuf;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_opener::OpenerExt;
use tokio::sync::watch;

use crate::auth::{self, AuthConfig, AuthError, ConfigError, KeyringStore};
use crate::db::{self, Db};
use crate::model::{Account, ComposeKind, DraftContent, Message, MessageBody, Recipient};
use crate::provider::{MailProvider, ProviderError};
use crate::senders::looks_like_person;
use crate::settings::Settings;
use crate::sync::outbox::is_plausible_address;
use crate::sync::{self, SyncError};
use crate::texts;

const INBOX: &str = "inbox";
const SENT_ITEMS: &str = "sentitems";

pub struct AppState {
    db: Db,
    /// Bisherige Datenbank, falls sie sich beim Start nicht öffnen ließ.
    set_aside: Option<PathBuf>,
    config: Result<AuthConfig, ConfigError>,
    config_path: PathBuf,
    store: Result<Arc<KeyringStore>, String>,
    http: reqwest::Client,
    /// Die angemeldeten Konten, jedes mit eigener Sitzung; siehe `commands/accounts.rs`.
    accounts: Accounts,
    /// Laufende Anmeldung, damit ein zweiter Versuch oder „Abbrechen“ sie beenden kann.
    browser_round: std::sync::Mutex<Option<BrowserRound>>,
    /// Einstellungen aus `settings.json`; siehe `commands/settings.rs`.
    settings: std::sync::RwLock<SettingsSlot>,
    settings_path: PathBuf,
    /// Weckt den Abruf im Hintergrund bei jedem Konto, wenn sich seine
    /// Einstellungen geändert haben.
    settings_changed: watch::Sender<()>,
}

impl AppState {
    /// Liest Konfiguration, Einstellungen und Konten.
    pub async fn load(opened: db::Opened, config_dir: PathBuf) -> Result<Self, sqlx::Error> {
        let db::Opened { db, set_aside } = opened;
        let config = AuthConfig::load(&config_dir);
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
            config,
            config_path: config_dir.join(auth::config::CONFIG_FILE),
            store,
            http,
            accounts: Accounts::default(),
            browser_round: std::sync::Mutex::new(None),
            settings: std::sync::RwLock::new(settings),
            settings_path,
            settings_changed: watch::Sender::new(()),
        };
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

// ---------- Fehler ----------

#[derive(Debug, Serialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ErrorKind {
    NotConfigured,
    SignedOut,
    ReauthRequired,
    /// Für diese Funktion fehlt noch eine Zustimmung bei Microsoft.
    ConsentRequired,
    /// Dieser Zugriff braucht einmal die Zustimmung der IT.
    AdminConsentRequired,
    /// Im Browser war ein anderes Konto angemeldet als das gemeinte.
    OtherAccount,
    Cancelled,
    Denied,
    Network,
    /// Auf das geteilte Postfach hat das Konto keinen Zugriff (mehr).
    NoAccess,
    /// Die Mail oder der Ordner existiert nicht mehr.
    NotFound,
    /// Die Eingabe ist unvollständig oder ungültig, etwa eine Mail ohne Empfänger.
    Invalid,
    Other,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandError {
    kind: ErrorKind,
    message: String,
}

impl CommandError {
    fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
}

impl From<AuthError> for CommandError {
    fn from(e: AuthError) -> Self {
        let kind = match &e {
            AuthError::Config(_) => ErrorKind::NotConfigured,
            AuthError::ReauthRequired => ErrorKind::ReauthRequired,
            AuthError::ConsentRequired => ErrorKind::ConsentRequired,
            AuthError::AdminConsentRequired(_) => ErrorKind::AdminConsentRequired,
            AuthError::OtherAccount { .. } => ErrorKind::OtherAccount,
            AuthError::Denied { .. } => ErrorKind::Denied,
            AuthError::Network(_) | AuthError::TimedOut(_) => ErrorKind::Network,
            _ => ErrorKind::Other,
        };
        Self::new(kind, e.to_string())
    }
}

impl From<ProviderError> for CommandError {
    fn from(e: ProviderError) -> Self {
        match e {
            ProviderError::Auth(auth) => auth.into(),
            ProviderError::Network(_) | ProviderError::Throttled { .. } => {
                Self::new(ErrorKind::Network, e.to_string())
            }
            ProviderError::NoAccess => Self::new(ErrorKind::NoAccess, e.to_string()),
            other => Self::new(ErrorKind::Other, other.to_string()),
        }
    }
}

impl From<SyncError> for CommandError {
    fn from(e: SyncError) -> Self {
        match e {
            SyncError::Provider(p) => p.into(),
            SyncError::Db(db) => db.into(),
        }
    }
}

impl From<sqlx::Error> for CommandError {
    fn from(e: sqlx::Error) -> Self {
        Self::new(ErrorKind::Other, texts::common::database(&e.to_string()))
    }
}

type CommandResult<T> = Result<T, CommandError>;

/// Jetzt, in Sekunden seit 1970.
fn now_seconds() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

// ---------- Anmeldung ----------

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthStatus {
    /// Angemeldete Konten und geteilte Postfächer in der Reihenfolge, in der
    /// sie dazukamen; leer, wenn abgemeldet.
    accounts: Vec<SignedInAccount>,
    /// Ohne Client-ID ist keine Anmeldung möglich.
    configured: bool,
    /// Warum die Anmeldung nicht möglich ist (Konfiguration, Schlüsselbund).
    problem: Option<String>,
    /// Wo die Konfigurationsdatei erwartet wird.
    config_path: String,
    /// Ein Konto darf eine eigene App-Registrierung mitbringen.
    own_registration_allowed: bool,
    /// Der Tenant, auf den die Einrichtung alle Konten festlegt.
    fixed_tenant: Option<String>,
    /// Wo die bisherige Datenbank jetzt liegt, falls sie sich bei diesem Start
    /// nicht öffnen ließ und Daylane deshalb leer beginnt.
    set_aside: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SignedInAccount {
    #[serde(flatten)]
    account: Account,
    /// Die App-Registrierung, die jemand für dieses Konto eingetragen hat.
    own_registration: Option<OwnRegistration>,
    #[serde(flatten)]
    sharing: Sharing,
}

/// Eigene App-Registrierung für ein einzelnes Konto.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnRegistration {
    client_id: String,
    #[serde(default)]
    tenant: Option<String>,
}

#[tauri::command]
pub async fn auth_status(state: State<'_, AppState>) -> CommandResult<AuthStatus> {
    let mut accounts = Vec::new();
    for account in state.accounts.all() {
        let Some(profile) = db::get_account(&state.db, account.id()).await? else {
            continue;
        };
        let registration = account.registration();
        let sharing = Sharing::of(&account);
        // Ein geteiltes Postfach hat keine Anmeldung, also auch keine Registrierung.
        let own = registration.own && account.mailbox.is_none();
        accounts.push(SignedInAccount {
            sharing,
            account: profile,
            own_registration: own.then_some(OwnRegistration {
                client_id: registration.client_id,
                tenant: Some(registration.tenant),
            }),
        });
    }
    let config = state.config.as_ref().ok();
    let problem = match (&state.config, &state.store) {
        (Err(e), _) => Some(e.to_string()),
        (_, Err(e)) => Some(texts::auth::keyring_unavailable(e)),
        _ => None,
    };
    Ok(AuthStatus {
        accounts,
        configured: state.config.is_ok(),
        problem,
        config_path: state.config_path.display().to_string(),
        own_registration_allowed: config.is_some_and(AuthConfig::allows_own_registration),
        fixed_tenant: config.and_then(AuthConfig::fixed_tenant).map(str::to_owned),
        set_aside: state
            .set_aside
            .as_ref()
            .map(|path| path.display().to_string()),
    })
}

/// Öffnet eine Adresse im Systembrowser.
fn browser(app: AppHandle) -> impl FnOnce(&str) -> Result<(), AuthError> {
    move |url| {
        app.opener()
            .open_url(url, None::<&str>)
            .map_err(|e| AuthError::Browser(e.to_string()))
    }
}

/// Eine Runde durch den Browser, die noch auf die Rückkehr wartet.
struct BrowserRound {
    task: tokio::task::AbortHandle,
    /// Konto, für das jemand zustimmen oder sich neu anmelden soll; `None`,
    /// wenn ein Konto dazukommt.
    account_id: Option<String>,
}

impl AppState {
    /// Führt eine Runde durch den Browser aus, die `cancel_sign_in` beenden
    /// kann. Eine frühere, die noch wartet, endet damit.
    async fn in_browser<T: Send + 'static>(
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
    fn stop_browser_round(&self, applies: impl FnOnce(&BrowserRound) -> bool) {
        if let Some(round) = self.browser_round().take_if(|round| applies(round)) {
            round.task.abort();
        }
    }

    fn browser_round(&self) -> std::sync::MutexGuard<'_, Option<BrowserRound>> {
        self.browser_round.lock().expect("Sperre nicht vergiftet")
    }
}

impl AppState {
    /// Einrichtung für eine Anmeldung: eine eingetragene App-Registrierung, bei
    /// einer neuen Anmeldung von `account` dessen eigene, sonst die geltende.
    fn sign_in_config(
        &self,
        account: Option<&AccountState>,
        own: Option<&OwnRegistration>,
    ) -> CommandResult<AuthConfig> {
        let config = self
            .config
            .as_ref()
            .map_err(|e| AuthError::from(e.clone()))?;
        if let Some(own) = own {
            return config
                .with_own_registration(&own.client_id, own.tenant.as_deref())
                .map_err(|e| CommandError::new(ErrorKind::Invalid, e.to_string()));
        }
        Ok(match account.map(AccountState::registration) {
            Some(registration) if registration.own => config.for_account(&registration),
            _ => config.clone(),
        })
    }
}

/// Öffnet die Anmeldeseite im Systembrowser und wartet auf die Rückkehr. Das
/// Konto kommt zu den vorhandenen dazu, und sein Abruf im Hintergrund beginnt.
/// Mit `account_id` meldet sich dieses Konto neu an; kommt aus dem Browser ein
/// anderes zurück, ändert sich nichts (`OtherAccount`).
#[tauri::command]
pub async fn sign_in(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: Option<String>,
    registration: Option<OwnRegistration>,
) -> CommandResult<Account> {
    let known = account_id.map(|id| state.person(&id)).transpose()?;
    let config = state.sign_in_config(known.as_deref(), registration.as_ref())?;
    let expected = match &known {
        Some(account) => Some(
            db::get_account(&state.db, account.id())
                .await?
                .ok_or_else(accounts::signed_out)?,
        ),
        None => None,
    };
    let store = state
        .store
        .clone()
        .map_err(|e| CommandError::new(ErrorKind::Other, texts::auth::keyring(&e)))?;
    let http = state.http.clone();

    let open = browser(app.clone());
    let (account, session) = state
        .in_browser(known.as_ref().map(|a| a.id()), async move {
            let timeout = auth::SIGN_IN_TIMEOUT;
            auth::sign_in(&config, &http, store, expected.as_ref(), open, timeout).await
        })
        .await?;
    if let Some(added) = state.admit(&account, session).await? {
        // Den ersten Abgleich beginnt die Oberfläche, denn sie zeigt das Konto gleich.
        run_in_background(&app, &added, FirstSync::ByInterface);
    }
    Ok(account)
}

#[tauri::command]
pub fn cancel_sign_in(state: State<'_, AppState>) {
    state.stop_browser_round(|_| true);
}

/// Entfernt das Token aus dem Schlüsselbund und alle Daten des Kontos und
/// seiner geteilten Postfächer aus der Datenbank; bei einem geteilten Postfach
/// nur dessen Daten. Seine laufenden Abgleiche bricht es ab, statt auf sie zu warten;
/// andere Konten bleiben, wie sie sind.
#[tauri::command]
pub async fn sign_out(state: State<'_, AppState>, account_id: String) -> CommandResult<()> {
    // Sonst legte eine Zustimmung, die noch kommt, das Token wieder ab.
    state.stop_browser_round(|round| round.account_id.as_ref() == Some(&account_id));
    state.dismiss(&account_id).await
}

// ---------- Mail ----------

/// Höchstzahl der Zeilen, die die Liste eines Ordners bekommt. Die Oberfläche
/// beginnt mit weniger und fragt beim Scrollen nach mehr.
const MAX_FOLDER_MESSAGES: u32 = 200_000;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncSummary {
    folders_changed: usize,
    messages_changed: usize,
}

/// Ergebnis von `sync_mail_now`: was die Oberfläche erfährt, und welche Mails
/// neu im Posteingang liegen (für Benachrichtigungen).
struct MailSync {
    summary: SyncSummary,
    /// Posteingang und die Mails, die dieser Abgleich neu angelegt hat.
    new_in_inbox: Option<(String, Vec<String>)>,
    /// So viele neue Mails haben die Regeln verändert.
    sorted: usize,
}

impl MailSync {
    /// Meldet neue Mails und schickt, was die Regeln geändert haben.
    async fn finish(&self, app: &AppHandle, account: &Arc<AccountState>) {
        if self.sorted > 0 {
            spawn_pending_changes(app.clone(), account.clone());
        }
        if let Some((inbox_id, ids)) = &self.new_in_inbox {
            notify_new_mail(app, account, inbox_id, ids).await;
        }
    }
}

impl AccountState {
    /// Gleicht die Ordnerliste, den Posteingang und die gesendeten Elemente ab.
    /// Die Rollen der Standardordner werden nur neu erfragt, wenn sich Ordner geändert haben
    /// oder noch kein Posteingang bekannt ist.
    async fn sync_mail_now(&self) -> CommandResult<MailSync> {
        self.sign_out_signal.run(self.sync_mail_locked()).await
    }

    async fn sync_mail_locked(&self) -> CommandResult<MailSync> {
        let _sync = self.sync_lock.lock().await;
        let account_id = self.id();
        let client = self.client()?;

        let folders = sync::sync_mail_folders(&self.db, &client, account_id).await?;
        let folders_changed = folders.upserted + folders.removed;
        let mut inbox_id = db::well_known_folder(&self.db, account_id, INBOX).await?;
        if folders_changed > 0 || inbox_id.is_none() {
            sync::sync_folder_roles(&self.db, &client, account_id).await?;
            inbox_id = db::well_known_folder(&self.db, account_id, INBOX).await?;
        }
        // Ohne Gesendete fehlten in Konversationen die eigenen Antworten.
        let sent_id = db::well_known_folder(&self.db, account_id, SENT_ITEMS).await?;
        let mut messages_changed = 0;
        let mut new_in_inbox = None;
        let mut sorted = 0;
        if let Some(inbox_id) = inbox_id {
            let (report, inserted) =
                sync::sync_messages_tracking_new(&self.db, &client, account_id, &inbox_id).await?;
            messages_changed += report.upserted + report.removed;
            // Vor den Meldungen: Was eine Regel wegräumt oder als gelesen markiert, meldet sich nicht.
            sorted = self.sort_new_mail(&client, &inbox_id).await?;
            new_in_inbox = Some((inbox_id, inserted));
        }
        if let Some(sent_id) = sent_id {
            let report = sync::sync_messages(&self.db, &client, account_id, &sent_id).await?;
            messages_changed += report.upserted + report.removed;
        }

        Ok(MailSync {
            summary: SyncSummary {
                folders_changed,
                messages_changed,
            },
            new_in_inbox,
            sorted,
        })
    }

    /// Nach einem Abgleich des Posteingangs: lässt die Regeln über die neuen
    /// Mails laufen und die mit Wartezeit über die, bei denen sie vorbei ist.
    /// Gibt zurück, wie viele sie verändert haben.
    async fn sort_new_mail(
        &self,
        provider: &impl MailProvider,
        inbox_id: &str,
    ) -> CommandResult<usize> {
        if !self.applies_rules() {
            return Ok(0);
        }
        let account_id = self.id();
        db::advance_rules_since(&self.db, account_id, inbox_id).await?;
        db::prune_rule_log(&self.db, account_id).await?;
        let own_address = db::own_address(&self.db, account_id).await?;
        Ok(sync::rules::run_rules(
            &self.db,
            provider,
            account_id,
            &own_address,
            now_seconds(),
            auth::pkce::random_token,
        )
        .await?)
    }

    /// Lädt die Texte der neuesten Mails im Posteingang und in den gesendeten
    /// Elementen vorab. Läuft schon eine Vorabladung, passiert nichts. Fehler
    /// bleiben folgenlos: Der nächste Abgleich versucht es erneut, und beim
    /// Öffnen wird nachgeladen.
    async fn prefetch_bodies(&self) {
        let Ok(_running) = self.prefetch_lock.try_lock() else {
            return;
        };
        let Ok(client) = self.client() else {
            return;
        };
        let account_id = self.id();
        for (role, limit) in PREFETCH_BODIES {
            let Ok(Some(folder_id)) = db::well_known_folder(&self.db, account_id, role).await
            else {
                continue;
            };
            // Offline schlägt schon der erste Ordner fehl; dann nicht weiter versuchen.
            if sync::prefetch_bodies(&self.db, &client, account_id, &folder_id, limit)
                .await
                .is_err()
            {
                return;
            }
        }
    }
}

/// So viele der neuesten Mails je Ordner sind auch offline lesbar. Aus den
/// Gesendeten genügen weniger; sie werden vor allem in Konversationen gelesen.
const PREFETCH_BODIES: [(&str, i64); 2] = [(INBOX, 50), (SENT_ITEMS, 20)];

// Alle Ereignisse zu einem Postfach nennen zusätzlich ihr Konto als `accountId`
// (siehe `accounts::emit_for`).

/// Ereignis nach jedem Abruf im Hintergrund, mit `SyncSummary`.
pub const MAIL_SYNCED_EVENT: &str = "mail-synced";
/// Ereignis nach einem fehlgeschlagenen Abruf im Hintergrund, mit `CommandError`.
pub const MAIL_SYNC_FAILED_EVENT: &str = "mail-sync-failed";

/// Gleicht die Ordnerliste, den Posteingang und die gesendeten Elemente ab und
/// lädt danach im Hintergrund die Texte der neuesten Mails.
#[tauri::command]
pub async fn sync_mail(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
) -> CommandResult<SyncSummary> {
    let account = state.account(&account_id)?;
    let sync = account.sync_mail_now().await?;
    sync.finish(&app, &account).await;
    spawn_prefetch(account);
    Ok(sync.summary)
}

fn spawn_prefetch(account: Arc<AccountState>) {
    tauri::async_runtime::spawn(async move { account.prefetch_bodies().await });
}

/// Fragt für ein Konto in regelmäßigen Abständen Posteingang, gesendete
/// Elemente und den Standardkalender ab (weitere Kalender und Kontakte seltener)
/// und schickt eigene Mails sowie Änderungen an Mails und Terminen, bis es
/// abgemeldet wird, und meldet die Ergebnisse der Oberfläche als Ereignisse.
///
/// Ohne eigenen Server gibt es keine Push-Nachrichten von Graph, deshalb wird
/// gefragt; den Abstand bestimmen die Einstellungen. Ändert er sich, beginnt
/// die Wartezeit mit dem neuen Abstand von vorn. Den ersten Abruf des Kontos,
/// das die Oberfläche zeigt, übernimmt sie; die übrigen beginnen kurz danach.
/// Bei geteilten Postfächern bleibt es bei der Mail.
async fn auto_sync(app: AppHandle, account: Arc<AccountState>, first: FirstSync) {
    let state = app.state::<AppState>();
    let mut settings_changed = state.settings_changed.subscribe();
    let mut first_wait = first.wait();
    let mut no_access = false;
    loop {
        let mut interval = state.settings().sync_interval();
        if no_access {
            interval = interval.max(NO_ACCESS_WAIT);
        }
        tokio::select! {
            () = account.sign_out_signal.raised() => return,
            () = tokio::time::sleep(first_wait.unwrap_or(interval)) => first_wait = None,
            _ = settings_changed.changed() => continue,
        }
        process_outbox(&app, &account).await;
        // Eigene Änderungen an Mails und Terminen zuerst, damit der Abgleich sie mitbringt.
        let changed = process_pending_changes(&app, &account).await;
        let synced = account.sync_mail_now().await;
        no_access = matches!(&synced, Err(e) if e.kind == ErrorKind::NoAccess);
        match synced {
            Ok(sync) => {
                sync.finish(&app, &account).await;
                spawn_prefetch(account.clone());
                emit_for(&app, &account, MAIL_SYNCED_EVENT, sync.summary);
            }
            // Währenddessen abgemeldet: nichts zu melden.
            Err(e) if e.kind == ErrorKind::SignedOut => return,
            Err(e) => emit_for(&app, &account, MAIL_SYNC_FAILED_EVENT, e),
        }
        if account.mailbox.is_some() {
            continue;
        }
        let calendar = account.sync_calendar_now(false, &changed).await;
        emit_sync(&app, &account, calendar);
        sync_contacts_if_due(&app, &account).await;
    }
}

/// Gleicht die Mails eines Ordners ab und meldet die Zahl der Änderungen.
#[tauri::command]
pub async fn sync_folder(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
    folder_id: String,
) -> CommandResult<usize> {
    let account = state.account(&account_id)?;
    let (changed, sorted) = account
        .sign_out_signal
        .run(account.sync_folder_locked(&folder_id))
        .await?;
    if sorted > 0 {
        spawn_pending_changes(app, account);
    }
    Ok(changed)
}

impl AccountState {
    /// Zahl der Änderungen im Ordner und der Mails, die Regeln verändert haben.
    async fn sync_folder_locked(&self, folder_id: &str) -> CommandResult<(usize, usize)> {
        let _sync = self.sync_lock.lock().await;
        let account_id = self.id();
        let client = self.client()?;
        if !db::folder_exists(&self.db, account_id, folder_id).await? {
            return Err(CommandError::new(
                ErrorKind::Other,
                texts::folders::not_found(),
            ));
        }
        let report = sync::sync_messages(&self.db, &client, account_id, folder_id).await?;
        let inbox_id = db::well_known_folder(&self.db, account_id, INBOX).await?;
        let sorted = if inbox_id.as_deref() == Some(folder_id) {
            self.sort_new_mail(&client, folder_id).await?
        } else {
            0
        };
        Ok((report.upserted + report.removed, sorted))
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderSummary {
    id: String,
    parent_id: Option<String>,
    name: String,
    /// Standardrolle wie `inbox` oder `sentitems`.
    role: Option<String>,
    unread_count: i64,
    total_count: i64,
}

/// Sichtbare Ordner aus der lokalen Datenbank, flach; die Hierarchie ergibt
/// sich aus `parent_id`.
#[tauri::command]
pub async fn mail_folders(
    state: State<'_, AppState>,
    account_id: String,
) -> CommandResult<Vec<FolderSummary>> {
    let account = state.account(&account_id)?;
    let entries = db::list_folder_entries(&state.db, account.id()).await?;
    Ok(entries
        .into_iter()
        .filter(|e| e.folder.is_hidden != Some(true))
        .map(|e| FolderSummary {
            name: e.folder.display_name.unwrap_or_default(),
            id: e.folder.id,
            parent_id: e.folder.parent_id,
            role: e.well_known_name,
            unread_count: e.folder.unread_count.unwrap_or(0),
            total_count: e.folder.total_count.unwrap_or(0),
        })
        .collect())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageSummary {
    account_id: String,
    id: String,
    folder_id: String,
    conversation_id: Option<String>,
    subject: Option<String>,
    from_name: Option<String>,
    from_address: Option<String>,
    received_at: Option<String>,
    is_read: bool,
    has_attachments: bool,
    is_flagged: bool,
    categories: Vec<String>,
    /// Nach der Adresse schreibt hier ein Mensch. Von Hand sortierte Absender
    /// (`arrived_state`) gehen vor.
    from_person: bool,
    preview: Option<String>,
}

/// Neueste Mails eines Ordners aus der lokalen Datenbank.
#[tauri::command]
pub async fn folder_messages(
    state: State<'_, AppState>,
    account_id: String,
    folder_id: String,
    limit: u32,
) -> CommandResult<Vec<MessageSummary>> {
    let account = state.account(&account_id)?;
    let messages = db::list_messages(
        &state.db,
        account.id(),
        &folder_id,
        limit.min(MAX_FOLDER_MESSAGES).into(),
    )
    .await?;
    Ok(messages
        .into_iter()
        .map(|m| MessageSummary::of(account.id(), m))
        .collect())
}

impl MessageSummary {
    fn of(account_id: &str, m: Message) -> Self {
        let address = m.from.as_ref().and_then(|f| f.address.as_deref());
        Self {
            account_id: account_id.to_owned(),
            from_person: looks_like_person(address.unwrap_or_default()),
            id: m.id,
            folder_id: m.folder_id,
            conversation_id: m.conversation_id,
            subject: m.subject,
            from_name: m.from.as_ref().and_then(|f| f.name.clone()),
            from_address: m.from.and_then(|f| f.address),
            received_at: m.received_at,
            is_read: m.is_read.unwrap_or(true),
            has_attachments: m.has_attachments.unwrap_or(false),
            is_flagged: m.flag_status.as_deref() == Some("flagged"),
            categories: m.categories.unwrap_or_default(),
            preview: m.body_preview,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationSummary {
    /// Neueste Mail der Konversation im Ordner; sie steht für die Zeile.
    latest: MessageSummary,
    /// Mails der Konversation über alle Ordner hinweg, ohne Gelöschte und Junk
    /// (außer man sieht gerade einen dieser Ordner an).
    message_count: i64,
    unread_count: i64,
    has_attachments: bool,
    is_flagged: bool,
}

impl ConversationSummary {
    fn of(account_id: &str, e: db::ConversationEntry) -> Self {
        Self {
            latest: MessageSummary::of(account_id, e.latest),
            message_count: e.message_count,
            unread_count: e.unread_count,
            has_attachments: e.has_attachments,
            is_flagged: e.is_flagged,
        }
    }
}

/// Konversationen mit Mails im Ordner, nach ihrer neuesten Mail dort sortiert.
#[tauri::command]
pub async fn folder_conversations(
    state: State<'_, AppState>,
    account_id: String,
    folder_id: String,
    limit: u32,
) -> CommandResult<Vec<ConversationSummary>> {
    let account = state.account(&account_id)?;
    let entries = db::list_conversations(
        &state.db,
        account.id(),
        &folder_id,
        limit.min(MAX_FOLDER_MESSAGES).into(),
    )
    .await?;
    Ok(entries
        .into_iter()
        .map(|e| ConversationSummary::of(account.id(), e))
        .collect())
}

/// Alle Mails der Konversation einer Mail, älteste zuerst, so wie man sie aus
/// dem Ordner `folder_id` sieht. Nur abgeglichene Ordner tragen dazu bei.
#[tauri::command]
pub async fn conversation_messages(
    state: State<'_, AppState>,
    account_id: String,
    folder_id: String,
    message_id: String,
) -> CommandResult<Vec<MessageSummary>> {
    let account = state.account(&account_id)?;
    let messages =
        db::conversation_messages(&state.db, account.id(), &folder_id, &message_id).await?;
    if messages.is_empty() {
        return Err(CommandError::new(ErrorKind::NotFound, texts::mail::gone()));
    }
    Ok(messages
        .into_iter()
        .map(|m| MessageSummary::of(account.id(), m))
        .collect())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageDetail {
    to_recipients: Vec<Recipient>,
    cc_recipients: Vec<Recipient>,
    /// Unbereinigt; die Oberfläche bereinigt HTML vor der Anzeige.
    body: MessageBody,
}

/// Empfänger und Text einer Mail. Der Text kommt aus der Datenbank oder wird
/// beim Anbieter geholt und gespeichert; offline schlägt das mit `network` fehl.
#[tauri::command]
pub async fn message_detail(
    state: State<'_, AppState>,
    account_id: String,
    message_id: String,
) -> CommandResult<MessageDetail> {
    let account = state.account(&account_id)?;
    let account_id = account.id();
    let not_found = || CommandError::new(ErrorKind::NotFound, texts::mail::gone());
    let message = db::get_message(&state.db, account_id, &message_id)
        .await?
        .ok_or_else(not_found)?;
    let body = sync::message_body(&state.db, &account.client()?, account_id, &message_id)
        .await?
        .ok_or_else(not_found)?;
    Ok(MessageDetail {
        to_recipients: message.to_recipients.unwrap_or_default(),
        cc_recipients: message.cc_recipients.unwrap_or_default(),
        body,
    })
}

mod accounts;
#[cfg(test)]
mod accounts_tests;
mod arrived;
mod attachments;
mod auto_reply;
mod availability;
mod calendar;
mod contacts;
mod drafts;
mod folders;
mod interrupt;
mod interval;
mod joint;
#[cfg(test)]
mod joint_tests;
mod mail_actions;
mod mailboxes;
#[cfg(test)]
mod mailboxes_tests;
mod notifications;
mod pending_changes;
mod people;
mod plans;
mod print;
mod recipients;
mod rule_file;
mod rule_habits;
mod rule_jobs;
mod rule_log;
mod rules;
mod search;
mod send_later;
mod settings;

use accounts::{AccountState, Accounts, FirstSync, emit_for, run_in_background};
use pending_changes::{process_pending_changes, spawn_pending_changes};

pub use accounts::run_accounts;
pub use arrived::*;
pub use attachments::*;
pub use auto_reply::*;
pub use availability::*;
pub use calendar::*;
pub use contacts::*;
pub use drafts::*;
pub use folders::*;
pub use joint::*;
pub use mail_actions::*;
pub use mailboxes::*;
pub use notifications::*;
pub use pending_changes::*;
pub use people::*;
pub use plans::*;
pub use print::*;
pub use recipients::*;
pub use rule_file::*;
pub use rule_habits::*;
pub use rule_jobs::*;
pub use rule_log::*;
pub use rules::*;
pub use search::*;
pub use send_later::*;
pub use settings::*;

// ---------- Outbox ----------

/// Ereignis, wenn sich die Outbox verändert hat (gesendet, verschoben, abgelehnt).
pub const OUTBOX_CHANGED_EVENT: &str = "outbox-changed";

/// Eine Mail, wie sie die Oberfläche zum Senden übergibt.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutgoingMail {
    /// Entwurf, aus dem die Mail entstanden ist; seine Anhänge gehen mit.
    #[serde(default)]
    id: Option<String>,
    kind: ComposeKind,
    /// Bezugsmail bei Antworten und Weiterleitungen.
    source_message_id: Option<String>,
    subject: String,
    to: Vec<Recipient>,
    #[serde(default)]
    cc: Vec<Recipient>,
    #[serde(default)]
    bcc: Vec<Recipient>,
    /// HTML aus dem Editor, ohne Zitat; das setzt bei Antworten der Anbieter.
    body_html: String,
    /// Fester Zeitpunkt (UTC, `YYYY-MM-DDTHH:MM:SSZ`); ohne ihn gilt die Bedenkzeit.
    #[serde(default)]
    send_at: Option<String>,
}

impl OutgoingMail {
    fn validate(&self) -> CommandResult<()> {
        let invalid = |message: &str| Err(CommandError::new(ErrorKind::Invalid, message));
        let all = || self.to.iter().chain(&self.cc).chain(&self.bcc);
        if all().next().is_none() {
            return invalid(texts::mail::no_recipient());
        }
        if let Some(bad) = all().find(|r| !is_plausible_address(r.address.as_deref())) {
            return invalid(&texts::common::invalid_address(
                bad.address.as_deref().unwrap_or_default(),
            ));
        }
        match (self.kind, &self.source_message_id) {
            (ComposeKind::New, _) | (_, Some(_)) => Ok(()),
            _ => invalid(texts::mail::no_source()),
        }
    }
}

#[derive(Debug, Serialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum OutboxItemStatus {
    /// Wartet auf den nächsten Versuch.
    Queued,
    /// Vom Anbieter abgelehnt; wartet auf „Erneut versuchen“ oder „Verwerfen“.
    Failed,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OutboxItem {
    id: String,
    kind: ComposeKind,
    subject: String,
    to: Vec<Recipient>,
    status: OutboxItemStatus,
    attempts: i64,
    last_error: Option<String>,
    created_at: String,
    next_attempt_at: String,
    /// Entwurf beim Anbieter; er steht dort noch im Entwurfsordner.
    remote_draft_id: Option<String>,
}

impl From<db::OutboxEntry> for OutboxItem {
    fn from(e: db::OutboxEntry) -> Self {
        Self {
            id: e.id,
            kind: e.kind,
            subject: e.content.subject,
            to: e.content.to,
            status: match e.status {
                db::OutboxStatus::Queued | db::OutboxStatus::Draft => OutboxItemStatus::Queued,
                db::OutboxStatus::Failed => OutboxItemStatus::Failed,
            },
            attempts: e.attempts,
            last_error: e.last_error,
            created_at: e.created_at,
            next_attempt_at: e.next_attempt_at,
            remote_draft_id: e.remote_draft_id,
        }
    }
}

impl AccountState {
    /// Arbeitet die fälligen Mails der Outbox ab.
    async fn process_outbox_now(&self) -> CommandResult<sync::OutboxReport> {
        let _outbox = self.outbox_lock.lock().await;
        Ok(sync::process_outbox(&self.db, &self.client()?, self.id()).await?)
    }
}

/// Arbeitet die Outbox ab und meldet Änderungen der Oberfläche. Fehler der
/// einzelnen Mails stehen in der Outbox; hier bleibt nur die Datenbank übrig.
async fn process_outbox(app: &AppHandle, account: &AccountState) {
    if let Ok(report) = account.process_outbox_now().await
        && report.changed()
    {
        emit_for(app, account, OUTBOX_CHANGED_EVENT, ());
    }
}

fn spawn_outbox(app: AppHandle, account: Arc<AccountState>) {
    tauri::async_runtime::spawn(async move { process_outbox(&app, &account).await });
}

/// Legt eine Mail in die Outbox. Gesendet wird sie nach der Bedenkzeit aus den
/// Einstellungen oder zu ihrem eigenen Zeitpunkt; bis dahin holt
/// `recall_outbox_item` sie zurück. Ohne Netz bleibt sie in der Outbox und wird
/// mit dem nächsten Abruf erneut versucht.
#[tauri::command]
pub async fn queue_mail(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
    mail: OutgoingMail,
) -> CommandResult<OutboxItem> {
    mail.validate()?;
    let send_at = send_time(
        mail.send_at.as_deref(),
        state.settings().mail.send_delay_secs,
        now_seconds(),
    )?;
    let account = state.account(&account_id)?;
    let account_id = account.id();
    let content = DraftContent {
        subject: mail.subject.trim().to_owned(),
        to: mail.to,
        cc: mail.cc,
        bcc: mail.bcc,
        body_html: mail.body_html,
    };
    let from_draft = match &mail.id {
        Some(id) => {
            db::queue_draft(&state.db, account_id, id, &content, send_at.as_deref()).await?
        }
        None => false,
    };
    let id = match (from_draft, mail.id) {
        (true, Some(id)) => id,
        // Ohne (noch vorhandenen) Entwurf entsteht die Mail neu.
        _ => {
            let id = auth::pkce::random_token();
            db::insert_outbox(
                &state.db,
                account_id,
                &id,
                mail.kind,
                mail.source_message_id.as_deref(),
                &content,
                send_at.as_deref(),
            )
            .await?;
            id
        }
    };
    let entry = db::get_outbox(&state.db, account_id, &id)
        .await?
        .ok_or_else(|| CommandError::new(ErrorKind::Other, texts::mail::outbox_entry_missing()))?;
    if send_at.is_some() {
        account.outbox_scheduled.notify_one();
    } else {
        spawn_outbox(app, account);
    }
    Ok(entry.into())
}

/// Mails, die noch nicht beim Anbieter angekommen sind, älteste zuerst.
#[tauri::command]
pub async fn outbox_items(
    state: State<'_, AppState>,
    account_id: String,
) -> CommandResult<Vec<OutboxItem>> {
    let account = state.account(&account_id)?;
    let entries = db::list_outbox(&state.db, account.id()).await?;
    Ok(entries.into_iter().map(OutboxItem::from).collect())
}

/// Versucht eine wartende oder abgelehnte Mail sofort erneut.
#[tauri::command]
pub async fn retry_outbox_item(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
    id: String,
) -> CommandResult<()> {
    let account = state.account(&account_id)?;
    if !db::requeue_outbox(&state.db, account.id(), &id).await? {
        return Err(CommandError::new(
            ErrorKind::NotFound,
            texts::mail::not_in_outbox(),
        ));
    }
    spawn_outbox(app, account);
    Ok(())
}

/// Nimmt eine Mail oder einen Entwurf aus der Outbox. Der Entwurf beim
/// Anbieter wird gelöscht, solange noch nicht gesendet wurde; offline bleibt
/// er im Entwurfsordner.
#[tauri::command]
pub async fn discard_outbox_item(
    state: State<'_, AppState>,
    account_id: String,
    id: String,
) -> CommandResult<()> {
    let account = state.account(&account_id)?;
    let _outbox = account.outbox_lock.lock().await;
    let account_id = account.id();
    let Some(entry) = db::get_outbox(&state.db, account_id, &id).await? else {
        return Ok(());
    };
    if let Some(draft_id) = entry.remote_draft_id.as_deref()
        && !entry.send_attempted
    {
        // Fehler hier lassen nur einen Entwurf zurück; das Verwerfen gilt trotzdem.
        let _ = account.client()?.delete_message(draft_id).await;
    }
    db::delete_outbox(&state.db, account_id, &id).await?;
    if entry.status == db::OutboxStatus::Draft
        && let Some(draft_id) = entry.remote_draft_id.as_deref()
    {
        // Sonst stünde der Entwurf bis zum nächsten Abgleich noch im Ordner.
        db::delete_message(&state.db, account_id, draft_id).await?;
    }
    Ok(())
}

/// Schemata, die Links aus Mails im Systembrowser bzw. Mailprogramm öffnen dürfen.
const OPENABLE_SCHEMES: &[&str] = &["http", "https", "mailto"];

/// Öffnet einen Link aus einer Mail außerhalb der App. Andere Schemata als
/// http, https und mailto werden abgelehnt, damit eine Mail keine lokalen
/// Dateien oder Programme starten kann.
#[tauri::command]
pub fn open_link(app: AppHandle, url: String) -> CommandResult<()> {
    app.opener()
        .open_url(openable(&url)?.as_str(), None::<&str>)
        .map_err(|e| CommandError::new(ErrorKind::Other, e.to_string()))
}

fn openable(url: &str) -> CommandResult<url::Url> {
    let parsed = url::Url::parse(url)
        .map_err(|_| CommandError::new(ErrorKind::Other, texts::common::invalid_link()))?;
    if !OPENABLE_SCHEMES.contains(&parsed.scheme()) {
        return Err(CommandError::new(
            ErrorKind::Other,
            texts::common::blocked_link(parsed.scheme()),
        ));
    }
    Ok(parsed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::tests_support::in_english;

    fn mail(kind: ComposeKind, to: &[&str]) -> OutgoingMail {
        OutgoingMail {
            id: None,
            kind,
            source_message_id: None,
            subject: "Hallo".into(),
            to: to
                .iter()
                .map(|a| Recipient {
                    name: None,
                    address: Some((*a).into()),
                })
                .collect(),
            cc: vec![],
            bcc: vec![],
            body_html: String::new(),
            send_at: None,
        }
    }

    #[test]
    fn outgoing_mail_needs_valid_recipients() {
        assert!(
            mail(ComposeKind::New, &["anna@example.org"])
                .validate()
                .is_ok()
        );
        for bad in [
            &[][..],
            &["anna"],
            &["anna@localhost"],
            &["@example.org"],
            &["anna @example.org"],
            &["anna@example."],
            &["a@b@example.org"],
        ] {
            let err = mail(ComposeKind::New, bad).validate().unwrap_err();
            assert_eq!(err.kind, ErrorKind::Invalid, "{bad:?}");
        }
    }

    #[test]
    fn reply_needs_source() {
        let mut reply = mail(ComposeKind::Reply, &["anna@example.org"]);
        assert!(reply.validate().is_err());
        reply.source_message_id = Some("msg-1".into());
        assert!(reply.validate().is_ok());
    }

    #[test]
    fn opens_only_web_and_mail_links() {
        for ok in [
            "https://example.org/plan",
            "http://example.org",
            "mailto:anna@example.org",
        ] {
            assert!(openable(ok).is_ok(), "{ok}");
        }
        for bad in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "smb://server/share",
            "tauri://localhost",
            "kein link",
        ] {
            assert!(openable(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn errors_speak_english() {
        let _english = in_english();
        let message = |to: &[&str]| mail(ComposeKind::New, to).validate().unwrap_err().message;
        assert_eq!(message(&[]), "The message needs at least one recipient.");
        assert_eq!(message(&["anna"]), "“anna” is not a valid email address.");
        assert_eq!(
            openable("file:///etc/passwd").unwrap_err().message,
            "Links starting with “file:” are not opened"
        );
        assert_eq!(
            CommandError::from(sqlx::Error::PoolClosed).message,
            format!("Database: {}", sqlx::Error::PoolClosed)
        );
        let gone = CommandError::from(crate::sync::folder_ops::FolderError::Missing);
        assert_eq!(gone.message, "This folder no longer exists.");
    }
}
