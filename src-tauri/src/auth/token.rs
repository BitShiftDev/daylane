//! Token-Endpunkt: Code gegen Tokens tauschen und Tokens erneuern.
//!
//! Tokens sind für Daylane undurchsichtig. Bei privaten Microsoft-Konten lässt
//! sich das Access-Token nicht lesen, deshalb wird es nie ausgewertet.

use std::time::{Duration, Instant};

use serde::Deserialize;

use super::AuthError;
use super::config::AuthConfig;

/// Access-Token gilt etwas kürzer als angegeben, damit es nicht unterwegs abläuft.
const EXPIRY_MARGIN: Duration = Duration::from_secs(5 * 60);

pub struct Tokens {
    pub access_token: String,
    /// Microsoft liefert bei jedem Erneuern ein neues; fehlt es, gilt das alte weiter.
    pub refresh_token: Option<String>,
    pub expires_at: Instant,
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: u64,
}

#[derive(Deserialize)]
struct ErrorResponse {
    error: String,
    #[serde(default)]
    error_description: String,
}

pub async fn exchange_code(
    http: &reqwest::Client,
    config: &AuthConfig,
    code: &str,
    verifier: &str,
    redirect_uri: &str,
) -> Result<Tokens, AuthError> {
    let scopes = config.scopes();
    post(
        http,
        config,
        &[
            ("client_id", config.client_id.as_str()),
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", redirect_uri),
            ("code_verifier", verifier),
            ("scope", scopes.as_str()),
        ],
    )
    .await
}

pub async fn refresh(
    http: &reqwest::Client,
    config: &AuthConfig,
    refresh_token: &str,
) -> Result<Tokens, AuthError> {
    let scopes = config.scopes();
    post(
        http,
        config,
        &[
            ("client_id", config.client_id.as_str()),
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token),
            ("scope", scopes.as_str()),
        ],
    )
    .await
    .map_err(|e| match e {
        // Widerrufen, abgelaufen, Passwort geändert, neue Zustimmung nötig oder
        // andere Client-ID: Nur eine neue Anmeldung hilft.
        AuthError::Denied { ref error, .. }
            if matches!(
                error.as_str(),
                "invalid_grant"
                    | "interaction_required"
                    | "consent_required"
                    | "login_required"
                    | "invalid_client"
                    | "unauthorized_client"
            ) =>
        {
            AuthError::ReauthRequired
        }
        other => other,
    })
}

async fn post(
    http: &reqwest::Client,
    config: &AuthConfig,
    form: &[(&str, &str)],
) -> Result<Tokens, AuthError> {
    let response = http
        .post(config.token_endpoint())
        .form(form)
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
            .map_err(|e| AuthError::InvalidResponse(format!("Token-Antwort: {e}")))?;
        let lifetime = Duration::from_secs(token.expires_in).saturating_sub(EXPIRY_MARGIN);
        return Ok(Tokens {
            access_token: token.access_token,
            refresh_token: token.refresh_token,
            expires_at: Instant::now() + lifetime,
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
