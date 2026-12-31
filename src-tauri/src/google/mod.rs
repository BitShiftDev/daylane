//! Zugang zu Google. Bisher ist das nur die Anmeldung: Mails, Termine und
//! Kontakte zeigt ein Google-Konto noch nicht, sein Postfach bleibt leer.
//!
//! Wie die Anmeldung selbst abläuft, steht in [`crate::auth`].

pub mod account;
mod client;

pub use client::GoogleClient;

use serde::Deserialize;
use url::Url;

use crate::model::Account;
use crate::provider::ProviderError;
use crate::texts;

/// Vor der ID, die Google einem Konto gibt; so gerät sie nie mit der eines
/// anderen Anbieters durcheinander.
const ID_PREFIX: &str = "google-";

/// Fragt nach dem Konto, dem `access_token` gehört. Seine ID kommt aus `sub`,
/// denn die Mailadresse kann sich ändern.
pub async fn user_info(
    http: &reqwest::Client,
    url: &Url,
    access_token: &str,
) -> Result<Account, ProviderError> {
    #[derive(Deserialize)]
    struct UserInfo {
        sub: String,
        email: Option<String>,
        name: Option<String>,
    }
    let network = |e: reqwest::Error| ProviderError::Network(e.without_url().to_string());
    let request = http.get(url.clone()).bearer_auth(access_token);
    let response = request.send().await.map_err(network)?;
    let status = response.status();
    if !status.is_success() {
        return Err(ProviderError::Rejected(format!("HTTP {status}")));
    }
    let info: UserInfo = serde_json::from_str(&response.text().await.map_err(network)?)
        .map_err(|e| ProviderError::InvalidResponse(e.to_string()))?;
    let email = info.email.filter(|e| !e.is_empty()).ok_or_else(|| {
        ProviderError::InvalidResponse(texts::provider::profile_without_address().into())
    })?;
    Ok(Account {
        id: format!("{ID_PREFIX}{}", info.sub),
        email,
        display_name: info.name.filter(|n| !n.is_empty()),
    })
}
