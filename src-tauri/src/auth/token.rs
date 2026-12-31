//! Token-Endpunkt: Code gegen Tokens tauschen und Tokens erneuern.
//!
//! Tokens sind für Daylane undurchsichtig. Bei privaten Microsoft-Konten lässt
//! sich das Access-Token nicht lesen, deshalb wird es nie ausgewertet.

use std::time::{Duration, Instant};

use serde::Deserialize;

use super::AuthError;
use super::provider::AuthProvider;
use crate::texts;

/// Access-Token gilt etwas kürzer als angegeben, damit es nicht unterwegs abläuft.
const EXPIRY_MARGIN: Duration = Duration::from_secs(5 * 60);

pub struct Tokens {
    pub access_token: String,
    /// Microsoft liefert bei jedem Erneuern ein neues, Google meist keins; dann
    /// gilt das alte weiter.
    pub refresh_token: Option<String>,
    pub expires_at: Instant,
    /// Erteilte Berechtigungen, durch Leerzeichen getrennt. Fehlt die Angabe,
    /// sind es die angefragten (RFC 6749, 5.1).
    pub scope: Option<String>,
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: u64,
    scope: Option<String>,
}

#[derive(Deserialize)]
struct ErrorResponse {
    error: String,
    #[serde(default)]
    error_description: String,
}

pub async fn exchange_code(
    http: &reqwest::Client,
    config: &impl AuthProvider,
    code: &str,
    verifier: &str,
    redirect_uri: &str,
    scopes: &str,
) -> Result<Tokens, AuthError> {
    let form = vec![
        ("grant_type", "authorization_code"),
        ("code", code),
        ("redirect_uri", redirect_uri),
        ("code_verifier", verifier),
    ];
    post(http, config, form, scopes).await
}

pub async fn refresh(
    http: &reqwest::Client,
    config: &impl AuthProvider,
    refresh_token: &str,
    scopes: &str,
) -> Result<Tokens, AuthError> {
    let form = vec![
        ("grant_type", "refresh_token"),
        ("refresh_token", refresh_token),
    ];
    post(http, config, form, scopes).await.map_err(|e| match e {
        AuthError::Denied { ref error, .. } if config.needs_new_sign_in(error) => {
            AuthError::ReauthRequired
        }
        other => other,
    })
}

/// Schickt `form` an den Token-Endpunkt, ergänzt um das, was jede Anfrage braucht.
async fn post(
    http: &reqwest::Client,
    config: &impl AuthProvider,
    mut form: Vec<(&str, &str)>,
    scopes: &str,
) -> Result<Tokens, AuthError> {
    form.insert(0, ("client_id", config.client_id()));
    if let Some(secret) = config.client_secret() {
        form.push(("client_secret", secret));
    }
    if config.scopes_in_token_requests() {
        form.push(("scope", scopes));
    }
    let response = http
        .post(config.token_endpoint())
        .form(&form)
        .send()
        .await
        .map_err(|e| AuthError::Network(e.without_url().to_string()))?;
    let status = response.status();
    let body = response
        .text()
        .await
        .map_err(|e| AuthError::Network(e.without_url().to_string()))?;

    if status.is_success() {
        let token: TokenResponse = serde_json::from_str(&body)
            .map_err(|e| AuthError::InvalidResponse(texts::auth::token_response(&e.to_string())))?;
        let lifetime = Duration::from_secs(token.expires_in).saturating_sub(EXPIRY_MARGIN);
        return Ok(Tokens {
            access_token: token.access_token,
            refresh_token: token.refresh_token,
            expires_at: Instant::now() + lifetime,
            scope: token.scope,
        });
    }
    match serde_json::from_str::<ErrorResponse>(&body) {
        Ok(err) => Err(AuthError::Denied {
            error: err.error,
            // Die erste Zeile genügt; danach folgen Trace- und Korrelations-IDs.
            description: err
                .error_description
                .lines()
                .next()
                .unwrap_or("")
                .to_owned(),
        }),
        Err(_) => Err(AuthError::InvalidResponse(format!("HTTP {status}"))),
    }
}
