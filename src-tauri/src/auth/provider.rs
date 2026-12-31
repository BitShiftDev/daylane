//! Was bei der Anmeldung je Anbieter anders ist. Browser-Runde, PKCE, `state`,
//! Rückleitung, Token-Tausch und Sitzung sind für alle gleich, siehe [`super`].

use std::future::Future;

use url::Url;

use super::AuthError;
use super::token::Tokens;
use crate::model::Account;
use crate::provider::ProviderError;
use crate::texts;

/// Einrichtung eines Anbieters, bei dem man sich im Browser anmeldet.
pub trait AuthProvider: Clone + Send + Sync + 'static {
    fn client_id(&self) -> &str;

    /// Geht beim Tauschen und Erneuern mit, falls gesetzt. Geheim ist es in
    /// einer Desktop-App nicht; manche Anbieter verlangen es trotzdem.
    fn client_secret(&self) -> Option<&str>;

    fn authorize_endpoint(&self) -> Url;

    fn token_endpoint(&self) -> Url;

    /// Host der Rückleitung, wie ihn der Anbieter für Desktop-Apps erwartet:
    /// `localhost` oder `127.0.0.1`.
    fn redirect_host(&self) -> &'static str;

    /// Berechtigungen, die Anmeldung und Erneuern anfragen.
    fn scopes(&self) -> String;

    /// Ob auch die Token-Anfragen die Berechtigungen nennen. Sonst gelten die
    /// aus der Zustimmung.
    fn scopes_in_token_requests(&self) -> bool;

    /// Was die Anmeldeadresse zusätzlich braucht: ohne `expected` die
    /// Kontoauswahl, mit ihm den Hinweis auf dieses Konto.
    fn authorize_params(&self, expected: Option<&Account>) -> Vec<(&'static str, String)>;

    /// Bestimmt das Konto, dem `tokens` gehören. Reichen die erteilten
    /// Berechtigungen nicht, scheitert die Anmeldung hier, bevor etwas
    /// gespeichert ist.
    fn account(
        &self,
        http: &reqwest::Client,
        tokens: &Tokens,
    ) -> impl Future<Output = Result<Account, ProviderError>> + Send;

    /// Deutet einen Fehler der Browser-Runde oder beim Einlösen des Codes.
    fn explain_denial(&self, e: AuthError) -> AuthError;

    /// Warum die Anmeldung scheitert, wenn kein Refresh-Token kommt.
    fn missing_refresh_token(&self) -> &'static str {
        texts::auth::no_refresh_token()
    }

    /// Ob nach `error` beim Erneuern nur eine neue Anmeldung hilft.
    fn needs_new_sign_in(&self, error: &str) -> bool;
}
