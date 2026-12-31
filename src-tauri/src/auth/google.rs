//! Anmeldung bei Google: Einrichtung, Berechtigungen und was Google anders macht
//! als andere Anbieter.
//!
//! Client-ID und Client-Secret stehen nicht im Quelltext, und Release-Pakete
//! bringen keine mit. Quelle, in dieser Reihenfolge:
//! 1. Umgebungsvariablen `DAYLANE_GOOGLE_CLIENT_ID` und `DAYLANE_GOOGLE_CLIENT_SECRET`
//! 2. `config.json`: `{ "google": { "clientId": "…", "clientSecret": "…" } }`
//! 3. Dieselben Umgebungsvariablen zur Bauzeit
//!
//! Das Secret gehört zu seiner Client-ID und kommt deshalb aus derselben Quelle.
//! Nur eins aus der Umgebung geht immer vor.

use std::path::Path;

use serde::Deserialize;
use url::Url;

use super::config::{ConfigError, from_env, read_config_file};
use super::provider::AuthProvider;
use super::token::Tokens;
use super::{AuthError, has_scope};
use crate::google;
use crate::model::Account;
use crate::provider::ProviderError;

const AUTHORIZE_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const USER_INFO_URL: &str = "https://openidconnect.googleapis.com/v1/userinfo";
const GMAIL_URL: &str = "https://gmail.googleapis.com/";
const CLIENT_ID_SUFFIX: &str = ".apps.googleusercontent.com";

/// Mails lesen, ändern und senden. Ohne sie gibt es kein Konto.
const GMAIL_SCOPE: &str = "https://www.googleapis.com/auth/gmail.modify";

/// Alle auf einmal, denn Desktop-Apps dürfen bei Google später keine dazuholen.
const SCOPES: [&str; 8] = [
    "openid",
    "email",
    "profile",
    GMAIL_SCOPE,
    "https://www.googleapis.com/auth/calendar.events",
    "https://www.googleapis.com/auth/calendar.calendarlist.readonly",
    "https://www.googleapis.com/auth/calendar.freebusy",
    "https://www.googleapis.com/auth/contacts",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GoogleConfig {
    pub client_id: String,
    pub client_secret: Option<String>,
    /// Adressen von Google. Nur Tests setzen hier etwas anderes ein.
    pub authorize_url: Url,
    pub token_url: Url,
    pub user_info_url: Url,
    pub gmail_url: Url,
}

/// Womit sich ein Konto angemeldet hat und was es dabei erlaubt hat.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GoogleGrant {
    /// Das Refresh-Token gilt nur für diese Client-ID.
    pub client_id: String,
    /// Erteilte Berechtigungen, durch Leerzeichen getrennt.
    pub scopes: String,
}

/// Was `config.json` zu Google enthält. Der Rest der Datei gehört Microsoft;
/// was daran nicht stimmt, stört hier nicht.
#[derive(Deserialize, Default)]
struct FileConfig {
    #[serde(default)]
    google: Client,
}

/// Client-ID und Secret aus einer Quelle.
#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Client {
    client_id: Option<String>,
    client_secret: Option<String>,
}

impl GoogleConfig {
    pub fn new(client_id: &str, client_secret: Option<&str>) -> Result<Self, ConfigError> {
        let client_id = client_id.trim();
        if !is_client_id(client_id) {
            return Err(ConfigError::InvalidGoogleClientId(client_id.to_owned()));
        }
        let client_secret = client_secret.map(str::trim).filter(|s| !s.is_empty());
        let fixed = |url| Url::parse(url).expect("feste Adresse");
        Ok(Self {
            client_id: client_id.to_owned(),
            client_secret: client_secret.map(str::to_owned),
            authorize_url: fixed(AUTHORIZE_URL),
            token_url: fixed(TOKEN_URL),
            user_info_url: fixed(USER_INFO_URL),
            gmail_url: fixed(GMAIL_URL),
        })
    }

    /// Liest die Einrichtung aus Umgebung und `config.json` in `config_dir`.
    pub fn load(config_dir: &Path) -> Result<Self, ConfigError> {
        let env = Client {
            client_id: from_env("DAYLANE_GOOGLE_CLIENT_ID"),
            client_secret: from_env("DAYLANE_GOOGLE_CLIENT_SECRET"),
        };
        let built_in = Client {
            client_id: option_env!("DAYLANE_GOOGLE_CLIENT_ID").map(str::to_owned),
            client_secret: option_env!("DAYLANE_GOOGLE_CLIENT_SECRET").map(str::to_owned),
        };
        Self::load_with(config_dir, env, built_in)
    }

    fn load_with(config_dir: &Path, env: Client, built_in: Client) -> Result<Self, ConfigError> {
        let secret = env.client_secret.clone();
        let file = read_config_file::<FileConfig>(config_dir)?.google;
        let client = [env, file, built_in]
            .into_iter()
            .find_map(|client| {
                let id = client.client_id.filter(|id| !id.trim().is_empty())?;
                Some((id, secret.clone().or(client.client_secret)))
            })
            .ok_or(ConfigError::GoogleMissing)?;
        Self::new(&client.0, client.1.as_deref())
    }
}

/// `….apps.googleusercontent.com`; so fällt auf, wenn dort das Secret steht.
fn is_client_id(s: &str) -> bool {
    s.strip_suffix(CLIENT_ID_SUFFIX).is_some_and(|name| {
        !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    })
}

impl AuthProvider for GoogleConfig {
    fn client_id(&self) -> &str {
        &self.client_id
    }

    /// Laut Google freiwillig; der Token-Endpunkt verlangt es bei Desktop-Apps
    /// trotzdem oft.
    fn client_secret(&self) -> Option<&str> {
        self.client_secret.as_deref()
    }

    fn authorize_endpoint(&self) -> Url {
        self.authorize_url.clone()
    }

    fn token_endpoint(&self) -> Url {
        self.token_url.clone()
    }

    /// `localhost` lehnt Google nicht ab, empfiehlt aber die Adresse.
    fn redirect_host(&self) -> &'static str {
        "127.0.0.1"
    }

    fn scopes(&self) -> String {
        SCOPES.join(" ")
    }

    /// Wer einzelne Berechtigungen abwählt, bekäme beim Erneuern sonst einen
    /// Fehler wegen der übrigen.
    fn scopes_in_token_requests(&self) -> bool {
        false
    }

    /// Mit `consent` kommt jedes Mal ein Refresh-Token, und Google fragt auch
    /// nach Berechtigungen, die beim letzten Mal abgewählt waren.
    fn authorize_params(&self, expected: Option<&Account>) -> Vec<(&'static str, String)> {
        let mut params = vec![("access_type", "offline".to_owned())];
        match expected {
            Some(account) => {
                params.push(("login_hint", account.email.clone()));
                params.push(("prompt", "consent".to_owned()));
            }
            None => params.push(("prompt", "select_account consent".to_owned())),
        }
        params
    }

    async fn account(
        &self,
        http: &reqwest::Client,
        tokens: &Tokens,
    ) -> Result<Account, ProviderError> {
        // Ohne die Angabe gilt, was angefragt war.
        if let Some(granted) = &tokens.scope
            && !has_scope(granted, GMAIL_SCOPE)
        {
            return Err(AuthError::GmailNotAllowed.into());
        }
        google::user_info(http, &self.user_info_url, &tokens.access_token).await
    }

    fn explain_denial(&self, e: AuthError) -> AuthError {
        match e {
            AuthError::Denied { error, .. } if error == "access_denied" => AuthError::GoogleDenied,
            AuthError::Denied { error, .. } if error == "admin_policy_enforced" => {
                AuthError::GoogleBlockedByAdmin
            }
            other => other,
        }
    }

    /// Widerrufen, abgelaufen oder Passwort geändert.
    fn needs_new_sign_in(&self, error: &str) -> bool {
        error == "invalid_grant"
    }
}

#[cfg(test)]
mod tests {
    use super::super::config::{CONFIG_FILE, MicrosoftConfig};
    use super::*;

    const ID: &str = "1234567890-beispiel.apps.googleusercontent.com";
    const OTHER_ID: &str = "9876543210-anders.apps.googleusercontent.com";

    fn client(id: Option<&str>, secret: Option<&str>) -> Client {
        Client {
            client_id: id.map(str::to_owned),
            client_secret: secret.map(str::to_owned),
        }
    }

    #[test]
    fn accepts_only_client_ids_of_google() {
        let config = GoogleConfig::new(&format!(" {ID} "), Some(" ")).unwrap();
        assert_eq!(
            (config.client_id.as_str(), config.client_secret),
            (ID, None)
        );
        assert_eq!(config.gmail_url.as_str(), "https://gmail.googleapis.com/");
        for id in [
            "",
            "erfundenes-secret",
            CLIENT_ID_SUFFIX,
            "a/b.apps.googleusercontent.com",
            "0b6f2c1e-1d2a-4c3b-9e8f-123456789abc",
        ] {
            assert!(
                matches!(
                    GoogleConfig::new(id, None),
                    Err(ConfigError::InvalidGoogleClientId(_))
                ),
                "{id} hätte abgelehnt werden müssen"
            );
        }
    }

    #[test]
    fn setup_comes_from_environment_file_or_build() {
        let dir = std::env::temp_dir().join(format!("daylane-google-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let load = |env, built_in| {
            GoogleConfig::load_with(&dir, env, built_in).map(|c| (c.client_id, c.client_secret))
        };
        let none = || client(None, None);
        let write = |text: &str| std::fs::write(dir.join(CONFIG_FILE), text).unwrap();
        let of = |id: &str, secret: Option<&str>| Ok((id.to_owned(), secret.map(str::to_owned)));

        assert_eq!(load(none(), none()), Err(ConfigError::GoogleMissing));
        // Eine nicht gesetzte Variable kommt beim Bauen als leerer Wert an.
        let empty = client(Some(""), Some(""));
        assert_eq!(load(none(), empty), Err(ConfigError::GoogleMissing));
        let built_in = || client(Some(OTHER_ID), Some("gebaut"));
        assert_eq!(load(none(), built_in()), of(OTHER_ID, Some("gebaut")));

        write(&format!(r#"{{"google": {{"clientId": "{ID}"}}}}"#));
        assert_eq!(load(none(), built_in()), of(ID, None), "fremdes Secret");
        let env = client(None, Some("umgebung"));
        assert_eq!(load(env, built_in()), of(ID, Some("umgebung")));

        write(&format!(
            r#"{{"google": {{"clientId": "{ID}", "clientSecret": "datei"}}}}"#
        ));
        assert_eq!(load(none(), none()), of(ID, Some("datei")));
        let env = client(Some(OTHER_ID), None);
        assert_eq!(load(env, none()), of(OTHER_ID, None));

        // Was beim einen Anbieter nicht stimmt, stört den anderen nicht.
        write(&format!(
            r#"{{"clientID": "?", "google": {{"clientId": "{ID}"}}}}"#
        ));
        assert_eq!(load(none(), none()), of(ID, None));
        write(r#"{"google": {"clientID": "?"}}"#);
        assert!(matches!(
            load(none(), none()),
            Err(ConfigError::Unreadable(_))
        ));
        if std::env::var_os("DAYLANE_CLIENT_ID").is_none() {
            let microsoft = "0b6f2c1e-1d2a-4c3b-9e8f-123456789abc";
            write(&format!(
                r#"{{"clientId": "{microsoft}", "google": {{"clientID": "?"}}}}"#
            ));
            assert_eq!(MicrosoftConfig::load(&dir).unwrap().client_id, microsoft);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
