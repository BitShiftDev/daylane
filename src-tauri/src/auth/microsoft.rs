//! Anmeldung bei Microsoft: was Entra anders macht als andere Anbieter, und die
//! Zustimmung zu zusätzlichen Berechtigungen ([`Extra`]).

use std::sync::Arc;
use std::time::{Duration, Instant};

use url::Url;

use super::config::{Extra, MicrosoftConfig, PEOPLE_SCOPE, SCOPES};
use super::provider::AuthProvider;
use super::store::SecretStore;
use super::token::Tokens;
use super::{AccessTokens, AuthError, Session, authorize};
use crate::graph;
use crate::model::Account;
use crate::provider::ProviderError;
use crate::texts;

impl AuthProvider for MicrosoftConfig {
    fn client_id(&self) -> &str {
        &self.client_id
    }

    /// Daylane ist bei Entra ein öffentlicher Client.
    fn client_secret(&self) -> Option<&str> {
        None
    }

    fn authorize_endpoint(&self) -> Url {
        self.endpoint("authorize")
    }

    fn token_endpoint(&self) -> Url {
        self.endpoint("token")
    }

    /// Muss zur Registrierung passen: Entra erlaubt bei `http://localhost` jeden Port.
    fn redirect_host(&self) -> &'static str {
        "localhost"
    }

    fn scopes(&self) -> String {
        if self.people {
            format!("{SCOPES} {PEOPLE_SCOPE}")
        } else {
            SCOPES.to_owned()
        }
    }

    fn scopes_in_token_requests(&self) -> bool {
        true
    }

    /// Steht das Konto fest, wäre die Kontoauswahl nur ein Schritt mehr.
    fn authorize_params(&self, expected: Option<&Account>) -> Vec<(&'static str, String)> {
        vec![match expected {
            Some(account) => ("login_hint", account.email.clone()),
            None => ("prompt", "select_account".to_owned()),
        }]
    }

    async fn account(
        &self,
        http: &reqwest::Client,
        tokens: &Tokens,
    ) -> Result<Account, ProviderError> {
        graph::http::me(http, &self.graph_base, &tokens.access_token).await
    }

    /// Erkennt an der Fehlernummer, dass die Zustimmung der IT fehlt.
    fn explain_denial(&self, e: AuthError) -> AuthError {
        match e {
            AuthError::Denied { description, .. }
                if error_code(&description).is_some_and(|c| ADMIN_CONSENT_CODES.contains(&c)) =>
            {
                AuthError::AdminConsentRequired(description)
            }
            other => other,
        }
    }

    fn missing_refresh_token(&self) -> &'static str {
        texts::auth::no_refresh_token_from_microsoft()
    }

    /// Widerrufen, abgelaufen, Passwort geändert, neue Zustimmung nötig oder
    /// andere Client-ID.
    fn needs_new_sign_in(&self, error: &str) -> bool {
        matches!(
            error,
            "invalid_grant"
                | "interaction_required"
                | "consent_required"
                | "login_required"
                | "invalid_client"
                | "unauthorized_client"
        )
    }
}

/// Fehlernummern, mit denen Microsoft sagt, dass ein Admin zustimmen muss
/// (`AADSTS…`): gesperrte Zustimmung (90093), Zustimmung nur durch Admins
/// (90094), dasselbe mit Antrag an die IT (90095), dasselbe für Apps, die
/// Microsoft als riskant einstuft (900941, 900981), und gar keine Zustimmung
/// (65001).
/// <https://learn.microsoft.com/entra/identity-platform/reference-error-codes>
const ADMIN_CONSENT_CODES: &[&str] = &["90093", "90094", "90095", "900941", "900981", "65001"];

/// `90094` aus „AADSTS90094: …“.
fn error_code(description: &str) -> Option<&str> {
    let (_, rest) = description.split_once("AADSTS")?;
    let end = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    Some(&rest[..end])
}

impl MicrosoftConfig {
    /// Wie `scopes`, dazu die Berechtigungen für `extra`.
    fn scopes_with(&self, extra: Extra) -> String {
        format!("{} {}", self.scopes(), extra.scopes())
    }
}

impl<S: SecretStore> Session<MicrosoftConfig, S> {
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
        cache.extra.insert(extra.scopes(), granted.access);
        Ok(())
    }
}

/// Tokens einer Sitzung, auf Wunsch solche, die zusätzlich für `extra` gelten.
/// Beide sind getrennt, damit eine fehlende Zustimmung den übrigen Abgleich
/// nicht anhält: Dann meldet nur diese Quelle `ConsentRequired`.
pub struct SessionTokens<S: SecretStore> {
    pub session: Arc<Session<MicrosoftConfig, S>>,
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
        if let Some((token, expires_at)) = cache.extra.get(extra.scopes())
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
        cache.extra.insert(extra.scopes(), access.clone());
        Ok(access.0)
    }

    async fn invalidate(&self, token: &str) {
        self.session.invalidate(token).await;
        let mut cache = self.session.cache.lock().await;
        cache.extra.retain(|_, (t, _)| t != token);
    }
}
