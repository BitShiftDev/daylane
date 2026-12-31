//! Einstellungen für die Anmeldung bei Microsoft: Client-ID und Tenant der
//! App-Registrierung.
//!
//! Im Quelltext steht beides nicht. Für die Entwicklung genügt eine eigene
//! Registrierung für „beliebige Entra-Tenants und private Konten“; später kann die
//! Firmen-IT diese per Admin-Zustimmung freigeben oder eine eigene eintragen.
//! Release-Pakete bringen eine Client-ID mit, die beim Bauen gesetzt wird.
//!
//! Quelle, in dieser Reihenfolge:
//! 1. Umgebungsvariablen `DAYLANE_CLIENT_ID` und `DAYLANE_TENANT`
//! 2. `config.json` im Konfigurationsordner der App:
//!    `{ "clientId": "…", "tenant": "common" }`
//! 3. Nur für die Client-ID: `DAYLANE_CLIENT_ID` zur Bauzeit
//!
//! Verlangt eine Organisation eine eigene App-Registrierung, lässt sie sich beim
//! Hinzufügen eines Kontos eintragen ([`MicrosoftConfig::with_own_registration`]).
//!
//! Jedes Konto merkt sich die Registrierung, mit der es angemeldet wurde, denn
//! sein Refresh-Token gilt nur für sie ([`MicrosoftConfig::for_account`]). Die
//! eingebaute Client-ID darf sich deshalb ändern, ohne dass sich jemand neu
//! anmelden muss. Was in Umgebung oder `config.json` steht, gilt für alle Konten.
//!
//! Optional: `"people": true` (oder `DAYLANE_PEOPLE=1`) fragt zusätzlich
//! `People.Read` an, damit Adressvorschläge auch `/me/people` nutzen. Ohne
//! den Schalter bleibt die Anfrage bei den Berechtigungen aus dem Projektplan.
//!
//! Der Abschnitt `google` derselben Datei gehört zur Anmeldung bei Google
//! (`google.rs`); beide Anbieter sind unabhängig voneinander eingerichtet.

use std::path::Path;

use serde::Deserialize;
use serde::de::{DeserializeOwned, IgnoredAny};
use url::Url;

use crate::texts;

pub const CONFIG_FILE: &str = "config.json";
const DEFAULT_TENANT: &str = "common";
const LOGIN_HOST: &str = "https://login.microsoftonline.com";
const GRAPH_BASE: &str = "https://graph.microsoft.com/v1.0/";

/// Berechtigungen laut Projektplan. Ohne Präfix gelten sie für Microsoft Graph.
pub const SCOPES: &str =
    "offline_access User.Read Mail.ReadWrite Mail.Send Calendars.ReadWrite Contacts.ReadWrite";

/// Zusätzliche Berechtigung für Vorschläge aus `/me/people`, nur mit Schalter.
pub const PEOPLE_SCOPE: &str = "People.Read";

/// Berechtigung für die Abwesenheitsnotiz.
pub const MAILBOX_SETTINGS_SCOPE: &str = "MailboxSettings.ReadWrite";

/// Berechtigungen für geteilte Postfächer. Es gibt sie nur für Geschäfts- und
/// Schulkonten.
pub const SHARED_MAILBOX_SCOPES: &str = "Mail.ReadWrite.Shared Mail.Send.Shared";

/// Was die Anmeldung nicht anfragt, sondern erst, wer die Funktion nutzt
/// (`Session::allow`): Muss in einer Organisation die IT zustimmen, betrifft
/// das nur diese Funktion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Extra {
    /// Abwesenheitsnotiz.
    MailboxSettings,
    /// Geteilte Postfächer.
    SharedMailboxes,
}

impl Extra {
    pub(super) fn scopes(self) -> &'static str {
        match self {
            Extra::MailboxSettings => MAILBOX_SETTINGS_SCOPE,
            Extra::SharedMailboxes => SHARED_MAILBOX_SCOPES,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MicrosoftConfig {
    pub client_id: String,
    pub tenant: String,
    /// Anmeldeserver ohne Tenant. Nur Tests setzen hier etwas anderes ein.
    pub login_base: Url,
    /// Graph-Basisadresse mit abschließendem `/`. Nur Tests setzen hier etwas anderes ein.
    pub graph_base: Url,
    /// Vorschläge aus `/me/people`; fragt dafür `People.Read` an.
    pub people: bool,
    /// Was davon in Umgebung oder `config.json` steht, statt der Vorgabe zu folgen.
    set: Set,
    /// Client-ID und Tenant hat jemand für dieses eine Konto eingetragen.
    own: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Set {
    client_id: bool,
    tenant: bool,
}

/// App-Registrierung, mit der sich ein Konto angemeldet hat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Registration {
    pub client_id: String,
    pub tenant: String,
    /// Jemand hat sie für dieses Konto selbst eingetragen.
    pub own: bool,
}

#[derive(Debug, Clone, thiserror::Error, PartialEq, Eq)]
pub enum ConfigError {
    #[error("{}", texts::auth::client_id_missing())]
    Missing,
    #[error("{}", texts::auth::config_unreadable(.0))]
    Unreadable(String),
    #[error("{}", texts::auth::client_id_invalid(.0))]
    InvalidClientId(String),
    #[error("{}", texts::auth::tenant_invalid(.0))]
    InvalidTenant(String),
    #[error("{}", texts::auth::client_id_fixed())]
    FixedClientId,
    #[error("{}", texts::auth::google_missing())]
    GoogleMissing,
    #[error("{}", texts::auth::google_client_id_invalid(.0))]
    InvalidGoogleClientId(String),
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct FileConfig {
    client_id: Option<String>,
    tenant: Option<String>,
    people: Option<bool>,
    /// Diesen Abschnitt liest [`super::google`]; hier darf er nur nicht als
    /// unbekannt gelten.
    #[serde(rename = "google")]
    _google: Option<IgnoredAny>,
}

/// Liest `config.json` in `config_dir`; ohne Datei gilt die Vorgabe.
pub(super) fn read_config_file<T: DeserializeOwned + Default>(
    config_dir: &Path,
) -> Result<T, ConfigError> {
    match std::fs::read_to_string(config_dir.join(CONFIG_FILE)) {
        Ok(text) => serde_json::from_str(&text).map_err(|e| ConfigError::Unreadable(e.to_string())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(T::default()),
        Err(e) => Err(ConfigError::Unreadable(e.to_string())),
    }
}

/// Umgebungsvariable `name`; eine leere zählt nicht.
pub(super) fn from_env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.trim().is_empty())
}

impl MicrosoftConfig {
    pub fn new(client_id: &str, tenant: Option<&str>) -> Result<Self, ConfigError> {
        let client_id = client_id.trim();
        if !is_guid(client_id) {
            return Err(ConfigError::InvalidClientId(client_id.to_owned()));
        }
        let tenant = tenant.map(str::trim).filter(|t| !t.is_empty());
        let tenant = tenant.unwrap_or(DEFAULT_TENANT);
        if !is_valid_tenant(tenant) {
            return Err(ConfigError::InvalidTenant(tenant.to_owned()));
        }
        Ok(Self {
            client_id: client_id.to_ascii_lowercase(),
            tenant: tenant.to_owned(),
            login_base: Url::parse(LOGIN_HOST).expect("feste Adresse"),
            graph_base: Url::parse(GRAPH_BASE).expect("feste Adresse"),
            people: false,
            set: Set::default(),
            own: false,
        })
    }

    pub fn registration(&self) -> Registration {
        Registration {
            client_id: self.client_id.clone(),
            tenant: self.tenant.clone(),
            own: self.own,
        }
    }

    /// Ob ein Konto eine eigene App-Registrierung mitbringen darf. Steht die
    /// Client-ID in Umgebung oder `config.json`, ist das eine Vorgabe für alle.
    pub fn allows_own_registration(&self) -> bool {
        !self.set.client_id
    }

    /// Der Tenant, auf den Umgebung oder `config.json` alle Konten festlegt.
    pub fn fixed_tenant(&self) -> Option<&str> {
        self.set.tenant.then_some(self.tenant.as_str())
    }

    /// Einrichtung für die Anmeldung eines Kontos mit eigener App-Registrierung.
    pub fn with_own_registration(
        &self,
        client_id: &str,
        tenant: Option<&str>,
    ) -> Result<Self, ConfigError> {
        if !self.allows_own_registration() {
            return Err(ConfigError::FixedClientId);
        }
        let own = Self::new(client_id, self.fixed_tenant().or(tenant))?;
        Ok(Self {
            client_id: own.client_id,
            tenant: own.tenant,
            own: true,
            ..self.clone()
        })
    }

    /// Einrichtung für ein Konto, das sich mit `registration` angemeldet hat.
    /// Eingerichtete Werte gehen vor; Unbrauchbares aus der Datenbank zählt nicht.
    pub fn for_account(&self, registration: &Registration) -> Self {
        if self.set.client_id {
            return self.clone();
        }
        let tenant = if self.set.tenant {
            &self.tenant
        } else {
            &registration.tenant
        };
        match Self::new(&registration.client_id, Some(tenant)) {
            Ok(own) => Self {
                client_id: own.client_id,
                tenant: own.tenant,
                own: registration.own,
                ..self.clone()
            },
            Err(_) => self.clone(),
        }
    }

    /// Liest die Einstellungen aus Umgebung und `config.json` in `config_dir`.
    pub fn load(config_dir: &Path) -> Result<Self, ConfigError> {
        Self::load_with(config_dir, option_env!("DAYLANE_CLIENT_ID"))
    }

    fn load_with(config_dir: &Path, built_in: Option<&str>) -> Result<Self, ConfigError> {
        let file = read_config_file::<FileConfig>(config_dir)?;
        let client_id = from_env("DAYLANE_CLIENT_ID").or(file.client_id);
        let tenant = from_env("DAYLANE_TENANT").or(file.tenant);
        let set = Set {
            client_id: client_id.is_some(),
            tenant: tenant.as_deref().is_some_and(|t| !t.trim().is_empty()),
        };
        let client_id = client_id
            // Ohne gesetzte Repository-Variable übergibt der Workflow einen leeren Wert.
            .or_else(|| built_in.filter(|v| !v.trim().is_empty()).map(str::to_owned))
            .ok_or(ConfigError::Missing)?;
        let people = match from_env("DAYLANE_PEOPLE") {
            Some(v) => matches!(v.trim(), "1" | "true" | "yes" | "ja"),
            None => file.people.unwrap_or(false),
        };
        Ok(Self {
            people,
            set,
            ..Self::new(&client_id, tenant.as_deref())?
        })
    }

    /// Endpunkt des Anmeldeservers: `authorize` oder `token`.
    pub(super) fn endpoint(&self, name: &str) -> Url {
        let mut url = self.login_base.clone();
        url.path_segments_mut()
            .expect("Anmeldeserver ist eine http(s)-Adresse")
            .pop_if_empty()
            .extend([self.tenant.as_str(), "oauth2", "v2.0", name]);
        url
    }
}

fn is_guid(s: &str) -> bool {
    let groups: Vec<&str> = s.split('-').collect();
    groups.len() == 5
        && groups
            .iter()
            .zip([8, 4, 4, 4, 12])
            .all(|(g, len)| g.len() == len && g.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// `common`, `organizations`, `consumers`, eine Tenant-GUID oder ein Domainname.
/// Nur Zeichen, die in einem Pfadsegment nichts anrichten können.
fn is_valid_tenant(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 253
        && !s.starts_with(['.', '-'])
        && !s.contains("..")
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::AuthProvider;

    const ID: &str = "0b6f2c1e-1d2a-4c3b-9e8f-123456789abc";

    #[test]
    fn defaults_to_common_tenant() {
        let config = MicrosoftConfig::new(ID, None).unwrap();
        assert_eq!(config.tenant, "common");
        assert_eq!(
            config.authorize_endpoint().as_str(),
            "https://login.microsoftonline.com/common/oauth2/v2.0/authorize"
        );
        assert_eq!(
            config.token_endpoint().as_str(),
            "https://login.microsoftonline.com/common/oauth2/v2.0/token"
        );
    }

    #[test]
    fn accepts_tenant_guid_and_domain() {
        for tenant in ["organizations", ID, "contoso.onmicrosoft.com"] {
            assert_eq!(
                MicrosoftConfig::new(ID, Some(tenant)).unwrap().tenant,
                tenant
            );
        }
    }

    #[test]
    fn rejects_bad_values() {
        assert!(matches!(
            MicrosoftConfig::new("meine-app", None),
            Err(ConfigError::InvalidClientId(_))
        ));
        for tenant in ["../evil", "a/b", "x?y=1", "a b", ".."] {
            assert!(
                matches!(
                    MicrosoftConfig::new(ID, Some(tenant)),
                    Err(ConfigError::InvalidTenant(_))
                ),
                "{tenant} hätte abgelehnt werden müssen"
            );
        }
    }

    #[test]
    fn account_keeps_its_registration_unless_one_is_set() {
        const OLD: &str = "11111111-2222-3333-4444-555555555555";
        let own = Registration {
            client_id: OLD.into(),
            tenant: "example.org".into(),
            own: true,
        };
        let mut config = MicrosoftConfig::new(ID, None).unwrap();
        config.people = true;
        let resolved = |config: &MicrosoftConfig| {
            let c = config.for_account(&own);
            assert!(c.people);
            (c.client_id, c.tenant)
        };
        assert_eq!(resolved(&config), (OLD.into(), "example.org".into()));

        // Eine Organisation gibt nur ihren Tenant vor.
        config.set.tenant = true;
        config.tenant = "contoso.example".into();
        assert_eq!(resolved(&config), (OLD.into(), "contoso.example".into()));

        config.set.client_id = true;
        assert_eq!(resolved(&config), (ID.into(), "contoso.example".into()));

        let config = MicrosoftConfig::new(ID, None).unwrap();
        let broken = Registration {
            tenant: "../evil".into(),
            ..own
        };
        assert_eq!(config.for_account(&broken), config);
    }

    #[test]
    fn own_registration_respects_what_is_fixed() {
        const OWN: &str = "11111111-2222-3333-4444-555555555555";
        let mut config = MicrosoftConfig::new(ID, None).unwrap();
        config.people = true;
        let own = config
            .with_own_registration(&format!(" {OWN} "), Some("example.org"))
            .unwrap();
        assert!(own.people);
        let expected = Registration {
            client_id: OWN.into(),
            tenant: "example.org".into(),
            own: true,
        };
        assert_eq!(own.registration(), expected);
        assert_eq!(config.for_account(&expected).registration(), expected);
        let everyone = config.with_own_registration(OWN, None).unwrap();
        assert_eq!(everyone.tenant, "common");
        assert!(matches!(
            config.with_own_registration("meine-app", None),
            Err(ConfigError::InvalidClientId(_))
        ));
        assert!(matches!(
            config.with_own_registration(OWN, Some("a/b")),
            Err(ConfigError::InvalidTenant(_))
        ));

        // Den Tenant gibt die Organisation vor, auch für eigene Registrierungen.
        config.set.tenant = true;
        config.tenant = "contoso.example".into();
        assert_eq!(config.fixed_tenant(), Some("contoso.example"));
        let bound = config.with_own_registration(OWN, Some("example.org"));
        assert_eq!(bound.unwrap().tenant, "contoso.example");

        config.set.client_id = true;
        assert!(!config.allows_own_registration());
        assert_eq!(
            config.with_own_registration(OWN, None),
            Err(ConfigError::FixedClientId)
        );
    }

    #[test]
    fn reads_file_and_reports_missing_id() {
        let dir = std::env::temp_dir().join(format!("daylane-config-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(CONFIG_FILE);

        // Umgebungsvariablen haben Vorrang; der Test gilt nur, wenn sie nicht gesetzt sind.
        if std::env::var_os("DAYLANE_CLIENT_ID").is_none() {
            for built_in in [None, Some("")] {
                assert_eq!(
                    MicrosoftConfig::load_with(&dir, built_in),
                    Err(ConfigError::Missing)
                );
            }
            let built_in = "11111111-2222-3333-4444-555555555555";
            let config = MicrosoftConfig::load_with(&dir, Some(built_in)).unwrap();
            assert_eq!(config.client_id, built_in);
            assert_eq!(config.set, Set::default());

            std::fs::write(
                &path,
                format!(r#"{{"clientId": "{ID}", "tenant": "consumers"}}"#),
            )
            .unwrap();
            let config = MicrosoftConfig::load(&dir).unwrap();
            assert_eq!(
                (config.client_id.as_str(), config.tenant.as_str()),
                (ID, "consumers")
            );
            assert!(config.set.client_id && config.set.tenant);

            assert!(!config.people);
            assert_eq!(config.scopes(), SCOPES);

            // Die Datei hat Vorrang vor der eingebauten ID.
            let config = MicrosoftConfig::load_with(&dir, Some(built_in)).unwrap();
            assert_eq!(config.client_id, ID);

            if std::env::var_os("DAYLANE_PEOPLE").is_none() {
                std::fs::write(&path, format!(r#"{{"clientId": "{ID}", "people": true}}"#))
                    .unwrap();
                let config = MicrosoftConfig::load(&dir).unwrap();
                assert!(config.people);
                assert_eq!(config.scopes(), format!("{SCOPES} People.Read"));
            }

            std::fs::write(&path, r#"{"clientID": "x"}"#).unwrap();
            assert!(matches!(
                MicrosoftConfig::load(&dir),
                Err(ConfigError::Unreadable(_))
            ));
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
