//! Anmeldung bei Microsoft: Authorization Code Flow mit PKCE im Systembrowser,
//! Rückleitung an einen kurzlebigen Port auf `localhost`.
//!
//! Ablauf von [`sign_in`]:
//! 1. Port öffnen, PKCE-Paar und `state` erzeugen, Anmeldeseite im Browser öffnen.
//! 2. Auf die Rückleitung mit passendem `state` warten.
//! 3. Code gegen Tokens tauschen, Konto über Graph `/me` bestimmen.
//! 4. Refresh-Token im Schlüsselbund ablegen.
//!
//! Danach liefert eine [`Session`] gültige Access-Tokens und erneuert sie bei Bedarf.

pub mod config;
mod loopback;
pub mod pkce;
pub mod store;
mod token;

#[cfg(test)]
mod tests;

use std::future::Future;
use std::sync::Arc;
use std::time::{Duration, Instant};

use url::Url;

pub use config::{AuthConfig, ConfigError};
pub use store::{KeyringStore, SecretStore};

use crate::graph;
use crate::model::Account;
use loopback::Loopback;
use pkce::{Pkce, random_token};

/// So lange wartet die App auf die Rückkehr aus dem Browser.
pub const SIGN_IN_TIMEOUT: Duration = Duration::from_secs(5 * 60);

#[derive(Debug, thiserror::Error)]
pub enum AuthError {
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error("Anmeldung abgelehnt: {description} ({error})")]
    Denied { error: String, description: String },
    #[error("Keine Rückmeldung aus dem Browser innerhalb von {0} Minuten")]
    TimedOut(u64),
    #[error("Anmeldung abgelaufen, bitte neu anmelden")]
    ReauthRequired,
    #[error("Netzwerkfehler: {0}")]
    Network(String),
    #[error("Unerwartete Antwort: {0}")]
    InvalidResponse(String),
    #[error("Schlüsselbund nicht verfügbar: {0}")]
    Keyring(String),
    #[error("Lokaler Port für die Rückleitung: {0}")]
    Io(String),
    #[error("Browser konnte nicht geöffnet werden: {0}")]
    Browser(String),
}

/// Quelle gültiger Access-Tokens für den Graph-Client.
pub trait AccessTokens: Send + Sync {
    fn access_token(&self) -> impl Future<Output = Result<String, AuthError>> + Send;
    /// Der Server hat `token` abgelehnt (401): beim nächsten Mal ein neues holen.
    fn invalidate(&self, token: &str) -> impl Future<Output = ()> + Send;
}

impl<T: AccessTokens> AccessTokens for Arc<T> {
    fn access_token(&self) -> impl Future<Output = Result<String, AuthError>> + Send {
        (**self).access_token()
    }
    fn invalidate(&self, token: &str) -> impl Future<Output = ()> + Send {
        (**self).invalidate(token)
    }
}

/// Anmeldestand eines Kontos.
pub struct Session<S: SecretStore> {
    config: AuthConfig,
    http: reqwest::Client,
    store: Arc<S>,
    account_id: String,
    cache: tokio::sync::Mutex<Cache>,
}

#[derive(Default)]
struct Cache {
    access: Option<(String, Instant)>,
    /// Erst beim ersten Bedarf aus dem Schlüsselbund geladen.
    refresh: Option<String>,
}

impl<S: SecretStore> Session<S> {
    /// Sitzung für ein bereits angemeldetes Konto, etwa nach einem Neustart.
    pub fn restore(
        config: AuthConfig,
        http: reqwest::Client,
        store: Arc<S>,
        account_id: String,
    ) -> Self {
        Self {
            config,
            http,
            store,
            account_id,
            cache: tokio::sync::Mutex::default(),
        }
    }

    pub fn account_id(&self) -> &str {
        &self.account_id
    }

    pub fn config(&self) -> &AuthConfig {
        &self.config
    }

    pub fn http(&self) -> &reqwest::Client {
        &self.http
    }

    /// Entfernt das Refresh-Token aus dem Schlüsselbund.
    pub async fn forget(&self) -> Result<(), AuthError> {
        *self.cache.lock().await = Cache::default();
        let store = self.store.clone();
        let id = self.account_id.clone();
        blocking(move || store.delete(&id)).await
    }
}

impl<S: SecretStore> AccessTokens for Session<S> {
    async fn access_token(&self) -> Result<String, AuthError> {
        // Die Sperre gilt auch während des Erneuerns, damit nur ein Erneuern läuft.
        let mut cache = self.cache.lock().await;
        if let Some((token, expires_at)) = &cache.access
            && Instant::now() < *expires_at
        {
            return Ok(token.clone());
        }

        let refresh_token = match cache.refresh.clone() {
            Some(token) => token,
            None => {
                let store = self.store.clone();
                let id = self.account_id.clone();
                blocking(move || store.load(&id))
                    .await?
                    .ok_or(AuthError::ReauthRequired)?
            }
        };

        let tokens = token::refresh(&self.http, &self.config, &refresh_token).await?;
        let refresh_token = match tokens.refresh_token {
            Some(rotated) if rotated != refresh_token => {
                let store = self.store.clone();
                let id = self.account_id.clone();
                let saved = rotated.clone();
                blocking(move || store.save(&id, &saved)).await?;
                rotated
            }
            _ => refresh_token,
        };
        cache.refresh = Some(refresh_token);
        cache.access = Some((tokens.access_token.clone(), tokens.expires_at));
        Ok(tokens.access_token)
    }

    async fn invalidate(&self, token: &str) {
        let mut cache = self.cache.lock().await;
        if cache.access.as_ref().is_some_and(|(t, _)| t == token) {
            cache.access = None;
        }
    }
}

/// Meldet ein Konto an. `open_browser` öffnet die übergebene Adresse im Systembrowser.
pub async fn sign_in<S: SecretStore>(
    config: &AuthConfig,
    http: &reqwest::Client,
    store: Arc<S>,
    open_browser: impl FnOnce(&str) -> Result<(), AuthError>,
    timeout: Duration,
) -> Result<(Account, Session<S>), AuthError> {
    let loopback = Loopback::bind().await?;
    let redirect_uri = loopback.redirect_uri();
    let pkce = Pkce::generate();
    let state = random_token();

    open_browser(authorize_url(config, &redirect_uri, &pkce.challenge, &state).as_str())?;
    let code = loopback.wait(&state, timeout).await?;

    let tokens = token::exchange_code(http, config, &code, &pkce.verifier, &redirect_uri).await?;
    let refresh_token = tokens.refresh_token.clone().ok_or_else(|| {
        AuthError::InvalidResponse("kein Refresh-Token erhalten (fehlt offline_access?)".into())
    })?;
    let account = graph::http::me(http, &config.graph_base, &tokens.access_token)
        .await
        .map_err(|e| match e {
            graph::ProviderError::Auth(auth) => auth,
            other => AuthError::InvalidResponse(format!("Profil nicht abrufbar: {other}")),
        })?;

    let saved_store = store.clone();
    let id = account.id.clone();
    let saved = refresh_token.clone();
    blocking(move || saved_store.save(&id, &saved)).await?;

    let session = Session {
        config: config.clone(),
        http: http.clone(),
        store,
        account_id: account.id.clone(),
        cache: tokio::sync::Mutex::new(Cache {
            access: Some((tokens.access_token, tokens.expires_at)),
            refresh: Some(refresh_token),
        }),
    };
    Ok((account, session))
}

fn authorize_url(config: &AuthConfig, redirect_uri: &str, challenge: &str, state: &str) -> Url {
    let mut url = config.authorize_endpoint();
    url.query_pairs_mut()
        .append_pair("client_id", &config.client_id)
        .append_pair("response_type", "code")
        .append_pair("response_mode", "query")
        .append_pair("redirect_uri", redirect_uri)
        .append_pair("scope", &config.scopes())
        .append_pair("state", state)
        .append_pair("code_challenge", challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("prompt", "select_account");
    url
}

/// Führt einen blockierenden Schlüsselbund-Zugriff außerhalb des async-Threads aus.
async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, AuthError> + Send + 'static,
) -> Result<T, AuthError> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| AuthError::Keyring(e.to_string()))?
}

/// HTTP-Client der App: nur HTTPS, begrenzte Wartezeiten, keine Weiterleitungen,
/// damit das Bearer-Token nie an eine andere Adresse geht.
pub fn http_client() -> reqwest::Client {
    reqwest::Client::builder()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(60))
        // Downloads haben eine längere Frist; hängt die Leitung, enden auch sie.
        .read_timeout(Duration::from_secs(60))
        .user_agent(concat!("Daylane/", env!("CARGO_PKG_VERSION")))
        .build()
        .expect("HTTP-Client mit festen Einstellungen")
}

#[cfg(test)]
pub(crate) mod tests_support {
    /// Client für Tests gegen lokale Server: ohne Proxy und ohne HTTPS-Pflicht.
    pub fn http_client() -> reqwest::Client {
        reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap()
    }
}
