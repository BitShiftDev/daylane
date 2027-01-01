//! Zugang zu Google. Aus Gmail kommen Labels, Ordner, die Mails samt dem, was sich daran
//! ändert, und die Treffer einer Suche. Gelesen, markiert und den Platz einer Mail kann Daylane
//! dort ändern, eigene Labels vergeben und verwalten, dazu Entwürfe speichern und Mails senden.
//! Termine und Kontakte gibt es noch nicht.
//!
//! Wie die Anmeldung selbst abläuft, steht in [`crate::auth`].

pub mod account;
mod actions;
mod budget;
mod changes;
mod client;
mod comparison;
mod content;
mod drafts;
mod error;
mod http;
pub mod labels;
mod messages;
mod places;
mod search;
mod sending;
mod source;
#[cfg(test)]
pub(crate) mod test_server;
mod upload;

pub(crate) use actions::with_changes;
pub use client::GoogleClient;
pub(crate) use places::{Place, UNREAD, show_labels};

use serde::Deserialize;
use url::Url;

use crate::model::Account;
use crate::provider::ProviderError;
use crate::texts;

/// Vor der ID, die Google einem Konto gibt; so gerät sie nie mit der eines
/// anderen Anbieters durcheinander.
const ID_PREFIX: &str = "google-";

/// Die Datenbank ließ sich gerade nicht lesen oder schreiben.
fn stored(e: sqlx::Error) -> ProviderError {
    ProviderError::Unavailable(e.to_string())
}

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
