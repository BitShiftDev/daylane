//! Ein Google-Konto: seine Anmeldung und der Zugang zu Google damit.

use std::sync::{Arc, RwLock};

use super::GoogleClient;
use crate::auth::{
    AccessTokens, AuthError, AuthProvider, GoogleConfig, GoogleGrant, KeyringStore, Session,
};

/// Sitzung mit dem Refresh-Token im Schlüsselbund.
pub type KeyringSession = Session<GoogleConfig, KeyringStore>;

/// Eine Sitzung und das, womit sich das Konto angemeldet hat.
#[derive(Clone)]
pub struct Login {
    session: Arc<KeyringSession>,
    grant: GoogleGrant,
}

impl Login {
    pub fn new(session: KeyringSession, grant: GoogleGrant) -> Self {
        Self {
            session: Arc::new(session),
            grant,
        }
    }

    pub fn grant(&self) -> &GoogleGrant {
        &self.grant
    }

    /// Ein gültiges Access-Token. Ist inzwischen eine andere Client-ID
    /// eingerichtet, hilft nur eine neue Anmeldung; das alte Refresh-Token
    /// ginge sonst an eine App, der es nicht gehört.
    pub async fn access_token(&self) -> Result<String, AuthError> {
        if self.grant.client_id != self.session.config().client_id() {
            return Err(AuthError::ReauthRequired);
        }
        self.session.access_token().await
    }
}

/// Die Anmeldung eines Kontos; Kopien teilen sie sich.
#[derive(Clone)]
pub struct GoogleSession(Arc<RwLock<Login>>);

impl GoogleSession {
    pub fn new(login: Login) -> Self {
        Self(Arc::new(RwLock::new(login)))
    }

    /// Die geltende Anmeldung.
    pub fn current(&self) -> Login {
        self.0.read().expect("Sperre nicht vergiftet").clone()
    }

    /// Übernimmt eine neue Anmeldung desselben Kontos.
    pub fn renew(&self, login: Login) {
        *self.0.write().expect("Sperre nicht vergiftet") = login;
    }

    /// Zugang zum Postfach.
    pub fn client(&self) -> GoogleClient {
        GoogleClient::new(self.current())
    }

    /// Entfernt das Refresh-Token aus dem Schlüsselbund. Bei Google bleibt die
    /// Zustimmung bestehen: Ein Widerruf gälte auch für jeden anderen Rechner,
    /// auf dem dieses Konto Daylane benutzt.
    pub async fn forget(&self) -> Result<(), AuthError> {
        self.current().session.forget().await
    }
}
