//! Tauri-Kommandos für die Oberfläche und der Zustand, den sie teilen.
//!
//! Die Oberfläche bekommt nur fertige Daten und Fehlerarten, nie Tokens.
//! Welche Kommandos sie aufrufen darf, regelt `capabilities/default.json`.

use std::path::PathBuf;
use std::sync::Arc;

use serde::Serialize;
use tauri::{AppHandle, State};
use tauri_plugin_opener::OpenerExt;
use tokio::sync::{Mutex, RwLock};

use crate::auth::{self, AuthConfig, AuthError, ConfigError, KeyringStore, Session};
use crate::db::{self, Db};
use crate::graph::ProviderError;
use crate::graph::http::GraphClient;
use crate::model::Account;
use crate::sync::{self, SyncError};

const INBOX: &str = "inbox";

type KeyringSession = Session<KeyringStore>;

pub struct AppState {
    db: Db,
    config: Result<AuthConfig, ConfigError>,
    config_path: PathBuf,
    store: Result<Arc<KeyringStore>, String>,
    http: reqwest::Client,
    session: RwLock<Option<Arc<KeyringSession>>>,
    /// Laufende Anmeldung, damit ein zweiter Versuch oder „Abbrechen“ sie beenden kann.
    sign_in_task: std::sync::Mutex<Option<tokio::task::AbortHandle>>,
    /// Verhindert, dass zwei Abgleiche gleichzeitig laufen.
    sync_lock: Mutex<()>,
}

impl AppState {
    /// Liest Konfiguration und Konto. Ein angemeldetes Konto wird ohne
    /// Netzwerkzugriff wiederhergestellt; das Token holt erst der erste Abgleich.
    pub async fn load(db: Db, config_dir: PathBuf) -> Result<Self, sqlx::Error> {
        let config = AuthConfig::load(&config_dir);
        let store = KeyringStore::init()
            .map(Arc::new)
            .map_err(|e| e.to_string());
        let http = auth::http_client();
        let session = match (&config, &store, db::current_account(&db).await?) {
            (Ok(config), Ok(store), Some(account)) => Some(Arc::new(Session::restore(
                config.clone(),
                http.clone(),
                store.clone(),
                account.id,
            ))),
            _ => None,
        };
        Ok(Self {
            db,
            config,
            config_path: config_dir.join(auth::config::CONFIG_FILE),
            store,
            http,
            session: RwLock::new(session),
            sign_in_task: std::sync::Mutex::new(None),
            sync_lock: Mutex::new(()),
        })
    }

    async fn session(&self) -> Result<Arc<KeyringSession>, CommandError> {
        self.session
            .read()
            .await
            .clone()
            .ok_or_else(|| CommandError::new(ErrorKind::SignedOut, "Nicht angemeldet"))
    }
}

// ---------- Fehler ----------

#[derive(Debug, Serialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ErrorKind {
    NotConfigured,
    SignedOut,
    ReauthRequired,
    Cancelled,
    Denied,
    Network,
    Other,
}

#[derive(Debug, Serialize)]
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
        Self::new(ErrorKind::Other, format!("Datenbank: {e}"))
    }
}

type CommandResult<T> = Result<T, CommandError>;

// ---------- Anmeldung ----------

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthStatus {
    /// Angemeldetes Konto; `None`, wenn abgemeldet.
    account: Option<Account>,
    /// Ohne Client-ID ist keine Anmeldung möglich.
    configured: bool,
    /// Warum die Anmeldung nicht möglich ist (Konfiguration, Schlüsselbund).
    problem: Option<String>,
    /// Wo die Konfigurationsdatei erwartet wird.
    config_path: String,
}

#[tauri::command]
pub async fn auth_status(state: State<'_, AppState>) -> CommandResult<AuthStatus> {
    let account = match state.session.read().await.as_ref() {
        Some(_) => db::current_account(&state.db).await?,
        None => None,
    };
    let problem = match (&state.config, &state.store) {
        (Err(e), _) => Some(e.to_string()),
        (_, Err(e)) => Some(format!("Schlüsselbund nicht verfügbar: {e}")),
        _ => None,
    };
    Ok(AuthStatus {
        account,
        configured: state.config.is_ok(),
        problem,
        config_path: state.config_path.display().to_string(),
    })
}

/// Öffnet die Anmeldeseite im Systembrowser und wartet auf die Rückkehr.
/// Meldet sich ein anderes Konto an als bisher, werden die alten Daten gelöscht.
#[tauri::command]
pub async fn sign_in(app: AppHandle, state: State<'_, AppState>) -> CommandResult<Account> {
    let config = state.config.clone().map_err(AuthError::from)?;
    let store = state
        .store
        .clone()
        .map_err(|e| CommandError::new(ErrorKind::Other, format!("Schlüsselbund: {e}")))?;
    let http = state.http.clone();

    let task = tokio::spawn(async move {
        let open = move |url: &str| {
            app.opener()
                .open_url(url, None::<&str>)
                .map_err(|e| AuthError::Browser(e.to_string()))
        };
        auth::sign_in(&config, &http, store, open, auth::SIGN_IN_TIMEOUT).await
    });
    if let Some(previous) = state
        .sign_in_task
        .lock()
        .expect("Sperre nicht vergiftet")
        .replace(task.abort_handle())
    {
        previous.abort();
    }

    let (account, session) = match task.await {
        Ok(result) => result?,
        Err(e) if e.is_cancelled() => {
            return Err(CommandError::new(
                ErrorKind::Cancelled,
                "Anmeldung abgebrochen",
            ));
        }
        Err(e) => return Err(CommandError::new(ErrorKind::Other, e.to_string())),
    };

    let mut current = state.session.write().await;
    if let Some(previous) = db::current_account(&state.db).await?
        && previous.id != account.id
    {
        if let Some(old) = current.as_ref() {
            old.forget().await?;
        }
        db::remove_account(&state.db, &previous.id).await?;
    }
    db::upsert_account(
        &state.db,
        &account.id,
        &account.email,
        account.display_name.as_deref(),
    )
    .await?;
    *current = Some(Arc::new(session));
    Ok(account)
}

#[tauri::command]
pub fn cancel_sign_in(state: State<'_, AppState>) {
    if let Some(task) = state
        .sign_in_task
        .lock()
        .expect("Sperre nicht vergiftet")
        .take()
    {
        task.abort();
    }
}

/// Entfernt das Token aus dem Schlüsselbund und alle Daten des Kontos aus der Datenbank.
#[tauri::command]
pub async fn sign_out(state: State<'_, AppState>) -> CommandResult<()> {
    let _sync = state.sync_lock.lock().await;
    let mut current = state.session.write().await;
    if let Some(session) = current.take() {
        session.forget().await?;
        db::remove_account(&state.db, session.account_id()).await?;
    }
    Ok(())
}

// ---------- Mail ----------

/// Höchstzahl der Mails, die die Liste eines Ordners auf einmal bekommt.
const MAX_FOLDER_MESSAGES: u32 = 5000;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncSummary {
    folders_changed: usize,
    messages_changed: usize,
}

impl AppState {
    fn graph(&self, session: &Arc<KeyringSession>) -> GraphClient<Arc<KeyringSession>> {
        GraphClient::new(
            session.http().clone(),
            session.config().graph_base.clone(),
            session.clone(),
        )
    }
}

/// Gleicht die Ordnerliste und den Posteingang ab. Die Rollen der
/// Standardordner werden nur neu erfragt, wenn sich Ordner geändert haben
/// oder noch kein Posteingang bekannt ist.
#[tauri::command]
pub async fn sync_mail(state: State<'_, AppState>) -> CommandResult<SyncSummary> {
    let _sync = state.sync_lock.lock().await;
    let session = state.session().await?;
    let account_id = session.account_id().to_owned();
    let graph = state.graph(&session);

    let folders = sync::sync_mail_folders(&state.db, &graph, &account_id).await?;
    let folders_changed = folders.upserted + folders.removed;
    let mut inbox_id = db::well_known_folder(&state.db, &account_id, INBOX).await?;
    if folders_changed > 0 || inbox_id.is_none() {
        sync::sync_folder_roles(&state.db, &graph, &account_id).await?;
        inbox_id = db::well_known_folder(&state.db, &account_id, INBOX).await?;
    }
    let messages_changed = match inbox_id {
        Some(inbox_id) => {
            let report = sync::sync_messages(&state.db, &graph, &account_id, &inbox_id).await?;
            report.upserted + report.removed
        }
        None => 0,
    };

    Ok(SyncSummary {
        folders_changed,
        messages_changed,
    })
}

/// Gleicht die Mails eines Ordners ab und meldet die Zahl der Änderungen.
#[tauri::command]
pub async fn sync_folder(state: State<'_, AppState>, folder_id: String) -> CommandResult<usize> {
    let _sync = state.sync_lock.lock().await;
    let session = state.session().await?;
    let account_id = session.account_id().to_owned();
    if !db::folder_exists(&state.db, &account_id, &folder_id).await? {
        return Err(CommandError::new(ErrorKind::Other, "Ordner nicht gefunden"));
    }
    let report =
        sync::sync_messages(&state.db, &state.graph(&session), &account_id, &folder_id).await?;
    Ok(report.upserted + report.removed)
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
pub async fn mail_folders(state: State<'_, AppState>) -> CommandResult<Vec<FolderSummary>> {
    let session = state.session().await?;
    let entries = db::list_folder_entries(&state.db, session.account_id()).await?;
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
    id: String,
    conversation_id: Option<String>,
    subject: Option<String>,
    from_name: Option<String>,
    from_address: Option<String>,
    received_at: Option<String>,
    is_read: bool,
    has_attachments: bool,
    is_flagged: bool,
    preview: Option<String>,
}

/// Neueste Mails eines Ordners aus der lokalen Datenbank.
#[tauri::command]
pub async fn folder_messages(
    state: State<'_, AppState>,
    folder_id: String,
    limit: u32,
) -> CommandResult<Vec<MessageSummary>> {
    let session = state.session().await?;
    let messages = db::list_messages(
        &state.db,
        session.account_id(),
        &folder_id,
        limit.min(MAX_FOLDER_MESSAGES).into(),
    )
    .await?;
    Ok(messages
        .into_iter()
        .map(|m| MessageSummary {
            id: m.id,
            conversation_id: m.conversation_id,
            subject: m.subject,
            from_name: m.from.as_ref().and_then(|f| f.name.clone()),
            from_address: m.from.and_then(|f| f.address),
            received_at: m.received_at,
            is_read: m.is_read.unwrap_or(true),
            has_attachments: m.has_attachments.unwrap_or(false),
            is_flagged: m.flag_status.as_deref() == Some("flagged"),
            preview: m.body_preview,
        })
        .collect())
}
