//! Anmeldung im Systembrowser: Authorization Code Flow mit PKCE, Rückleitung an
//! einen kurzlebigen Port auf diesem Rechner. Was je Anbieter anders ist, steht
//! hinter [`AuthProvider`], für Microsoft in `microsoft.rs`, für Google in `google.rs`.
//!
//! Ablauf von [`sign_in`]:
//! 1. Port öffnen, PKCE-Paar und `state` erzeugen, Anmeldeseite im Browser öffnen.
//! 2. Auf die Rückleitung mit passendem `state` warten.
//! 3. Code gegen Tokens tauschen, Konto beim Anbieter bestimmen.
//! 4. Refresh-Token im Schlüsselbund ablegen.
//!
//! Danach liefert eine [`Session`] gültige Access-Tokens und erneuert sie bei Bedarf.

pub mod config;
mod google;
mod loopback;
mod microsoft;
pub mod pkce;
mod provider;
pub mod store;
mod token;

#[cfg(test)]
mod google_tests;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::future::Future;
use std::sync::Arc;
use std::time::{Duration, Instant};

use url::Url;

pub use config::{ConfigError, Extra, MicrosoftConfig, Registration};
pub use google::{GoogleConfig, GoogleGrant};
pub use microsoft::SessionTokens;
pub use provider::AuthProvider;
pub use store::{KeyringStore, SecretStore};

use crate::model::Account;
use crate::provider::ProviderError;
use crate::texts;
use loopback::Loopback;
use pkce::{Pkce, random_token};

/// So lange wartet die App auf die Rückkehr aus dem Browser.
pub const SIGN_IN_TIMEOUT: Duration = Duration::from_secs(5 * 60);

#[derive(Debug, thiserror::Error)]
pub enum AuthError {
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error("{}", texts::auth::denied(.description, .error))]
    Denied { error: String, description: String },
    #[error("{}", texts::auth::timed_out(*.0))]
    TimedOut(u64),
    #[error("{}", texts::auth::reauth_required())]
    ReauthRequired,
    /// Die Anmeldung gilt, aber einer Berechtigung hat noch niemand zugestimmt.
    #[error("{}", texts::auth::consent_required())]
    ConsentRequired,
    /// Zustimmen dürfen in dieser Organisation nur Admins. Enthält, was
    /// Microsoft dazu sagt.
    #[error("{}", texts::auth::admin_consent_required(.0))]
    AdminConsentRequired(String),
    /// Jemand hat die Anmeldung bei Google abgebrochen oder abgelehnt.
    #[error("{}", texts::auth::google_denied())]
    GoogleDenied,
    /// Die Organisation lässt Daylane nicht an ihre Google-Konten.
    #[error("{}", texts::auth::google_blocked_by_admin())]
    GoogleBlockedByAdmin,
    /// Der Zugriff auf Gmail ist abgewählt; ohne ihn gibt es kein Konto.
    #[error("{}", texts::auth::gmail_not_allowed())]
    GmailNotAllowed,
    #[error("{}", texts::auth::other_account(.expected, .found))]
    OtherAccount { expected: String, found: String },
    #[error("{}", texts::auth::network(.0))]
    Network(String),
    #[error("{}", texts::auth::invalid_response(.0))]
    InvalidResponse(String),
    #[error("{}", texts::auth::keyring_unavailable(.0))]
    Keyring(String),
    #[error("{}", texts::auth::local_port(.0))]
    Io(String),
    #[error("{}", texts::auth::browser_failed(.0))]
    Browser(String),
}

/// Quelle gültiger Access-Tokens für den Zugang zum Anbieter.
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

/// Anmeldestand eines Kontos beim Anbieter `P`.
pub struct Session<P: AuthProvider, S: SecretStore> {
    config: P,
    http: reqwest::Client,
    store: Arc<S>,
    account_id: String,
    cache: tokio::sync::Mutex<Cache>,
}

#[derive(Default)]
struct Cache {
    access: Option<(String, Instant)>,
    /// Tokens, die zusätzlich für weitere Berechtigungen gelten, nach diesen.
    extra: HashMap<&'static str, (String, Instant)>,
    /// Erst beim ersten Bedarf aus dem Schlüsselbund geladen.
    refresh: Option<String>,
}

impl<P: AuthProvider, S: SecretStore> Session<P, S> {
    /// Sitzung für ein bereits angemeldetes Konto, etwa nach einem Neustart.
    pub fn restore(config: P, http: reqwest::Client, store: Arc<S>, account_id: String) -> Self {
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

    pub fn config(&self) -> &P {
        &self.config
    }

    pub fn http(&self) -> &reqwest::Client {
        &self.http
    }

    /// Holt mit dem Refresh-Token ein Access-Token für `scopes` und legt ein
    /// neues Refresh-Token gleich ab.
    async fn renew(&self, cache: &mut Cache, scopes: &str) -> Result<(String, Instant), AuthError> {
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

        let tokens = token::refresh(&self.http, &self.config, &refresh_token, scopes).await?;
        let refresh_token = match tokens.refresh_token {
            Some(rotated) if rotated != refresh_token => {
                self.save_refresh_token(&rotated).await?;
                rotated
            }
            _ => refresh_token,
        };
        cache.refresh = Some(refresh_token);
        Ok((tokens.access_token, tokens.expires_at))
    }

    async fn save_refresh_token(&self, token: &str) -> Result<(), AuthError> {
        let store = self.store.clone();
        let id = self.account_id.clone();
        let token = token.to_owned();
        blocking(move || store.save(&id, &token)).await
    }

    /// Entfernt das Refresh-Token aus dem Schlüsselbund.
    pub async fn forget(&self) -> Result<(), AuthError> {
        *self.cache.lock().await = Cache::default();
        let store = self.store.clone();
        let id = self.account_id.clone();
        blocking(move || store.delete(&id)).await
    }
}

impl<P: AuthProvider, S: SecretStore> AccessTokens for Session<P, S> {
    async fn access_token(&self) -> Result<String, AuthError> {
        // Die Sperre gilt auch während des Erneuerns, damit nur ein Erneuern läuft.
        let mut cache = self.cache.lock().await;
        if let Some((token, expires_at)) = &cache.access
            && Instant::now() < *expires_at
        {
            return Ok(token.clone());
        }

        let access = self.renew(&mut cache, &self.config.scopes()).await?;
        cache.access = Some(access.clone());
        Ok(access.0)
    }

    async fn invalidate(&self, token: &str) {
        let mut cache = self.cache.lock().await;
        if cache.access.as_ref().is_some_and(|(t, _)| t == token) {
            cache.access = None;
        }
    }
}

/// Eine gelungene Anmeldung. Das Refresh-Token liegt schon im Schlüsselbund.
pub struct SignedIn<P: AuthProvider, S: SecretStore> {
    pub account: Account,
    pub session: Session<P, S>,
    /// Erteilte Berechtigungen, durch Leerzeichen getrennt.
    pub scopes: String,
}

/// Ob `scope` unter den erteilten Berechtigungen `granted` ist.
fn has_scope(granted: &str, scope: &str) -> bool {
    granted.split_whitespace().any(|s| s == scope)
}

/// Meldet ein Konto an. `open_browser` öffnet die übergebene Adresse im
/// Systembrowser. Mit `expected` darf es nur dieses Konto sein; meldet sich ein
/// anderes an, bleibt alles, wie es ist.
pub async fn sign_in<P: AuthProvider, S: SecretStore>(
    config: &P,
    http: &reqwest::Client,
    store: Arc<S>,
    expected: Option<&Account>,
    open_browser: impl FnOnce(&str) -> Result<(), AuthError>,
    timeout: Duration,
) -> Result<SignedIn<P, S>, AuthError> {
    let Granted {
        account,
        access,
        refresh_token,
        scopes,
    } = authorize(
        config,
        http,
        &config.scopes(),
        expected,
        open_browser,
        timeout,
    )
    .await?;

    let session = Session::restore(config.clone(), http.clone(), store, account.id.clone());
    session.save_refresh_token(&refresh_token).await?;
    *session.cache.lock().await = Cache {
        access: Some(access),
        extra: HashMap::new(),
        refresh: Some(refresh_token),
    };
    Ok(SignedIn {
        account,
        session,
        scopes,
    })
}

/// Was eine Runde durch den Browser ergibt; gespeichert ist davon noch nichts.
struct Granted {
    account: Account,
    access: (String, Instant),
    refresh_token: String,
    scopes: String,
}

/// Authorization Code Flow mit PKCE für `scopes`. Mit `expected` steht das
/// Konto fest, sonst wählt man es im Browser.
async fn authorize<P: AuthProvider>(
    config: &P,
    http: &reqwest::Client,
    scopes: &str,
    expected: Option<&Account>,
    open_browser: impl FnOnce(&str) -> Result<(), AuthError>,
    timeout: Duration,
) -> Result<Granted, AuthError> {
    let loopback = Loopback::bind().await?;
    let redirect_uri = loopback.redirect_uri(config.redirect_host());
    let pkce = Pkce::generate();
    let state = random_token();

    let mut url = authorize_url(config, &redirect_uri, &pkce.challenge, &state, scopes);
    url.query_pairs_mut()
        .extend_pairs(config.authorize_params(expected));
    open_browser(url.as_str())?;
    let code = loopback
        .wait(&state, timeout)
        .await
        .map_err(|e| config.explain_denial(e))?;

    let tokens = token::exchange_code(http, config, &code, &pkce.verifier, &redirect_uri, scopes)
        .await
        .map_err(|e| config.explain_denial(e))?;
    let refresh_token = tokens
        .refresh_token
        .clone()
        .ok_or_else(|| AuthError::InvalidResponse(config.missing_refresh_token().into()))?;
    let account = config.account(http, &tokens).await.map_err(|e| match e {
        ProviderError::Auth(auth) => auth,
        other => AuthError::InvalidResponse(texts::auth::profile_unavailable(&other.to_string())),
    })?;
    if let Some(expected) = expected
        && expected.id != account.id
    {
        return Err(AuthError::OtherAccount {
            expected: expected.email.clone(),
            found: account.email,
        });
    }
    Ok(Granted {
        account,
        access: (tokens.access_token, tokens.expires_at),
        refresh_token,
        scopes: tokens.scope.unwrap_or_else(|| scopes.to_owned()),
    })
}

fn authorize_url(
    config: &impl AuthProvider,
    redirect_uri: &str,
    challenge: &str,
    state: &str,
    scopes: &str,
) -> Url {
    let mut url = config.authorize_endpoint();
    url.query_pairs_mut()
        .append_pair("client_id", config.client_id())
        .append_pair("response_type", "code")
        .append_pair("response_mode", "query")
        .append_pair("redirect_uri", redirect_uri)
        .append_pair("scope", scopes)
        .append_pair("state", state)
        .append_pair("code_challenge", challenge)
        .append_pair("code_challenge_method", "S256");
    url
}

/// Führt einen blockierenden Schlüsselbund-Zugriff außerhalb des async-Threads aus.
pub(crate) async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, AuthError> + Send + 'static,
) -> Result<T, AuthError> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| AuthError::Keyring(e.to_string()))?
}

/// HTTP-Client der App: nur HTTPS, begrenzte Wartezeiten, keine Weiterleitungen,
/// damit das Bearer-Token nie an eine andere Adresse geht.
pub fn http_client() -> reqwest::Client {
    let builder = client_builder()
        // Downloads haben eine längere Frist; hängt die Leitung, enden auch sie.
        .read_timeout(Duration::from_secs(60));
    built(builder)
}

/// Wie [`http_client`], aber für große Inhalte, die Daylane am Stück hochlädt. Solange sie
/// unterwegs sind, kommt nichts zurück, und die Frist zwischen zwei Antworten bräche auf einer
/// langsamen Leitung jeden Versuch ab. Eine tote Leitung beendet das Betriebssystem: unter Linux
/// und Android nach der Frist, die reqwest ihm dafür nennt (`tcp_user_timeout`), unter Windows und
/// macOS nach seiner eigenen.
pub fn upload_client() -> reqwest::Client {
    built(client_builder())
}

fn client_builder() -> reqwest::ClientBuilder {
    reqwest::Client::builder()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(60))
        .user_agent(concat!("Daylane/", env!("CARGO_PKG_VERSION")))
}

fn built(builder: reqwest::ClientBuilder) -> reqwest::Client {
    builder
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
