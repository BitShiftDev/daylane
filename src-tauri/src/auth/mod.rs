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

use std::collections::HashMap;
use std::future::Future;
use std::sync::Arc;
use std::time::{Duration, Instant};

use url::Url;

pub use config::{AuthConfig, ConfigError, Extra, Registration};
pub use store::{KeyringStore, SecretStore};

use crate::graph;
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
    /// Tokens, die zusätzlich für eine weitere Berechtigung gelten.
    extra: HashMap<Extra, (String, Instant)>,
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

    /// Holt im Browser die Zustimmung zu `extra` ein, für das Konto dieser
    /// Sitzung mit der Adresse `email`. Lehnt jemand ab, bleibt die Anmeldung,
    /// wie sie ist.
    pub async fn allow(
        &self,
        extra: Extra,
        email: &str,
        open_browser: impl FnOnce(&str) -> Result<(), AuthError>,
        timeout: Duration,
    ) -> Result<(), AuthError> {
        let expected = Account {
            id: self.account_id.clone(),
            email: email.to_owned(),
            display_name: None,
        };
        let granted = authorize(
            &self.config,
            &self.http,
            &self.config.scopes_with(extra),
            Some(&expected),
            open_browser,
            timeout,
        )
        .await?;
        let mut cache = self.cache.lock().await;
        self.save_refresh_token(&granted.refresh_token).await?;
        cache.refresh = Some(granted.refresh_token);
        cache.extra.insert(extra, granted.access);
        Ok(())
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

impl<S: SecretStore> AccessTokens for Session<S> {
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

/// Tokens einer Sitzung, auf Wunsch solche, die zusätzlich für `extra` gelten.
/// Beide sind getrennt, damit eine fehlende Zustimmung den übrigen Abgleich
/// nicht anhält: Dann meldet nur diese Quelle `ConsentRequired`.
pub struct SessionTokens<S: SecretStore> {
    pub session: Arc<Session<S>>,
    pub extra: Option<Extra>,
}

impl<S: SecretStore> AccessTokens for SessionTokens<S> {
    async fn access_token(&self) -> Result<String, AuthError> {
        // Zuerst das gewöhnliche Token: Ist die Anmeldung selbst abgelaufen,
        // zeigt sich das hier, und der Fehler danach heißt „nicht zugestimmt“.
        let plain = self.session.access_token().await?;
        let Some(extra) = self.extra else {
            return Ok(plain);
        };

        let mut cache = self.session.cache.lock().await;
        if let Some((token, expires_at)) = cache.extra.get(&extra)
            && Instant::now() < *expires_at
        {
            return Ok(token.clone());
        }
        let scopes = self.session.config.scopes_with(extra);
        let access = self
            .session
            .renew(&mut cache, &scopes)
            .await
            .map_err(|e| match e {
                AuthError::ReauthRequired => AuthError::ConsentRequired,
                other => other,
            })?;
        cache.extra.insert(extra, access.clone());
        Ok(access.0)
    }

    async fn invalidate(&self, token: &str) {
        self.session.invalidate(token).await;
        let mut cache = self.session.cache.lock().await;
        cache.extra.retain(|_, (t, _)| t != token);
    }
}

/// Meldet ein Konto an. `open_browser` öffnet die übergebene Adresse im
/// Systembrowser. Mit `expected` darf es nur dieses Konto sein; meldet sich ein
/// anderes an, bleibt alles, wie es ist.
pub async fn sign_in<S: SecretStore>(
    config: &AuthConfig,
    http: &reqwest::Client,
    store: Arc<S>,
    expected: Option<&Account>,
    open_browser: impl FnOnce(&str) -> Result<(), AuthError>,
    timeout: Duration,
) -> Result<(Account, Session<S>), AuthError> {
    let Granted {
        account,
        access,
        refresh_token,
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
    Ok((account, session))
}

/// Was eine Runde durch den Browser ergibt; gespeichert ist davon noch nichts.
struct Granted {
    account: Account,
    access: (String, Instant),
    refresh_token: String,
}

/// Authorization Code Flow mit PKCE für `scopes`. Ohne `expected` zeigt
/// Microsoft die Kontoauswahl; mit ihm steht das Konto fest, und die Auswahl
/// wäre nur ein Schritt mehr.
async fn authorize(
    config: &AuthConfig,
    http: &reqwest::Client,
    scopes: &str,
    expected: Option<&Account>,
    open_browser: impl FnOnce(&str) -> Result<(), AuthError>,
    timeout: Duration,
) -> Result<Granted, AuthError> {
    let loopback = Loopback::bind().await?;
    let redirect_uri = loopback.redirect_uri();
    let pkce = Pkce::generate();
    let state = random_token();

    let mut url = authorize_url(config, &redirect_uri, &pkce.challenge, &state, scopes);
    match expected {
        Some(account) => url
            .query_pairs_mut()
            .append_pair("login_hint", &account.email),
        None => url
            .query_pairs_mut()
            .append_pair("prompt", "select_account"),
    };
    open_browser(url.as_str())?;
    let code = loopback
        .wait(&state, timeout)
        .await
        .map_err(explain_denial)?;

    let tokens = token::exchange_code(http, config, &code, &pkce.verifier, &redirect_uri, scopes)
        .await
        .map_err(explain_denial)?;
    let refresh_token = tokens
        .refresh_token
        .ok_or_else(|| AuthError::InvalidResponse(texts::auth::no_refresh_token().into()))?;
    let account = graph::http::me(http, &config.graph_base, &tokens.access_token)
        .await
        .map_err(|e| match e {
            ProviderError::Auth(auth) => auth,
            other => {
                AuthError::InvalidResponse(texts::auth::profile_unavailable(&other.to_string()))
            }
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
    })
}

/// Fehlernummern, mit denen Microsoft sagt, dass ein Admin zustimmen muss
/// (`AADSTS…`): gesperrte Zustimmung (90093), Zustimmung nur durch Admins
/// (90094), dasselbe mit Antrag an die IT (90095), dasselbe für Apps, die
/// Microsoft als riskant einstuft (900941, 900981), und gar keine Zustimmung
/// (65001).
/// <https://learn.microsoft.com/entra/identity-platform/reference-error-codes>
const ADMIN_CONSENT_CODES: &[&str] = &["90093", "90094", "90095", "900941", "900981", "65001"];

/// Erkennt an der Fehlernummer, dass die Zustimmung der IT fehlt.
fn explain_denial(e: AuthError) -> AuthError {
    match e {
        AuthError::Denied { description, .. }
            if error_code(&description).is_some_and(|c| ADMIN_CONSENT_CODES.contains(&c)) =>
        {
            AuthError::AdminConsentRequired(description)
        }
        other => other,
    }
}

/// `90094` aus „AADSTS90094: …“.
fn error_code(description: &str) -> Option<&str> {
    let (_, rest) = description.split_once("AADSTS")?;
    let end = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    Some(&rest[..end])
}

fn authorize_url(
    config: &AuthConfig,
    redirect_uri: &str,
    challenge: &str,
    state: &str,
    scopes: &str,
) -> Url {
    let mut url = config.authorize_endpoint();
    url.query_pairs_mut()
        .append_pair("client_id", &config.client_id)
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
