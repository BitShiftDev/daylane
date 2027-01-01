//! Ein Google-Konto: seine Anmeldung und der Zugang zu Google damit.

use std::sync::{Arc, Mutex, RwLock};

use tokio::sync::Mutex as AsyncMutex;
use url::Url;

use super::GoogleClient;
use super::budget::Budget;
use super::client::Progress;
use super::content::Recent;
use crate::auth::{
    AccessTokens, AuthError, AuthProvider, GoogleConfig, GoogleGrant, KeyringStore, Session,
};
use crate::db::Db;

/// Sitzung mit dem Refresh-Token im Schlüsselbund.
pub type KeyringSession = Session<GoogleConfig, KeyringStore>;

/// Eine Sitzung und das, womit sich das Konto angemeldet hat.
#[derive(Clone)]
pub struct Login {
    session: Arc<KeyringSession>,
    uploads: reqwest::Client,
    grant: GoogleGrant,
}

impl Login {
    /// Über `uploads` gehen fertige Mails hinaus, siehe [`crate::auth::upload_client`].
    pub fn new(session: KeyringSession, uploads: reqwest::Client, grant: GoogleGrant) -> Self {
        Self {
            session: Arc::new(session),
            uploads,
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

    /// Google hat dieses Token abgelehnt; beim nächsten Mal gibt es ein neues.
    pub(super) async fn invalidate(&self, token: &str) {
        self.session.invalidate(token).await;
    }

    pub(super) fn http(&self) -> &reqwest::Client {
        self.session.http()
    }

    pub(super) fn uploads(&self) -> &reqwest::Client {
        &self.uploads
    }

    pub(super) fn gmail_url(&self) -> &Url {
        &self.session.config().gmail_url
    }
}

/// Die Anmeldung eines Kontos; Kopien teilen sie sich.
#[derive(Clone)]
pub struct GoogleSession {
    db: Db,
    account_id: String,
    login: Arc<RwLock<Login>>,
    /// Bleibt bei einer neuen Anmeldung: Google zählt je Nutzer.
    budget: Arc<Budget>,
    progress: Arc<Mutex<Progress>>,
    recent: Arc<Recent>,
    label_lock: Arc<AsyncMutex<()>>,
}

impl GoogleSession {
    pub fn new(db: Db, account_id: String, login: Login) -> Self {
        Self {
            db,
            account_id,
            login: Arc::new(RwLock::new(login)),
            budget: Arc::default(),
            progress: Arc::default(),
            recent: Arc::default(),
            label_lock: Arc::default(),
        }
    }

    /// Die geltende Anmeldung.
    pub fn current(&self) -> Login {
        self.login.read().expect("Sperre nicht vergiftet").clone()
    }

    /// Übernimmt eine neue Anmeldung desselben Kontos.
    pub fn renew(&self, login: Login) {
        *self.login.write().expect("Sperre nicht vergiftet") = login;
    }

    /// Zugang zum Postfach.
    pub fn client(&self) -> GoogleClient {
        GoogleClient {
            db: self.db.clone(),
            account_id: self.account_id.clone(),
            login: self.current(),
            budget: self.budget.clone(),
            progress: self.progress.clone(),
            recent: self.recent.clone(),
            label_lock: self.label_lock.clone(),
        }
    }

    /// Entfernt das Refresh-Token aus dem Schlüsselbund. Bei Google bleibt die
    /// Zustimmung bestehen: Ein Widerruf gälte auch für jeden anderen Rechner,
    /// auf dem dieses Konto Daylane benutzt.
    pub async fn forget(&self) -> Result<(), AuthError> {
        self.current().session.forget().await
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use tokio::time::Instant;

    use super::*;
    use crate::auth::tests_support::http_client;
    use crate::db::open_in_memory;
    use crate::provider::MailProvider;

    const CLIENT_ID: &str = "1234567890-beispiel.apps.googleusercontent.com";

    fn login(id: &str) -> Login {
        let config = GoogleConfig::new(CLIENT_ID, None).unwrap();
        let store = Arc::new(KeyringStore);
        let session = Session::restore(config, http_client(), store, id.to_owned());
        let grant = GoogleGrant {
            client_id: CLIENT_ID.to_owned(),
            scopes: String::new(),
        };
        Login::new(session, http_client(), grant)
    }

    #[tokio::test]
    async fn clients_of_one_account_share_its_limit() {
        let db = open_in_memory().await;
        let session = |id: &str| GoogleSession::new(db.clone(), id.to_owned(), login(id));
        let (first, second) = (session("google-1"), session("google-2"));
        tokio::time::pause();
        let start = Instant::now();
        first.client().budget.spend(6_000).await;
        second.client().budget.spend(6_000).await;
        assert_eq!(start.elapsed(), Duration::ZERO);
        // Auch nach einer neuen Anmeldung.
        first.renew(login("google-1"));
        first.client().budget.spend(1).await;
        assert_eq!(start.elapsed().as_secs(), 60);
    }

    /// Nachholen und Vergleich fangen erst an, wenn danach noch etwas für andere übrig ist.
    #[tokio::test]
    async fn work_in_the_background_waits_for_room() {
        let db = open_in_memory().await;
        let client = GoogleSession::new(db, "google-1".to_owned(), login("google-1")).client();
        tokio::time::pause();
        let start = Instant::now();
        client.ready_for_older_messages().await;
        assert_eq!(start.elapsed(), Duration::ZERO);
        client.budget.spend(4_000).await;
        // Für einen Klick reicht es noch, für einen Abschnitt nicht.
        client.budget.spend(1_000).await;
        assert_eq!(start.elapsed(), Duration::ZERO);
        client.ready_for_older_messages().await;
        assert_eq!(start.elapsed().as_secs(), 60);
        // Auch Texte vorab lassen etwas übrig.
        client.budget.spend(4_740).await;
        client.ready_to_prefetch().await;
        assert_eq!(start.elapsed().as_secs(), 60);
        client.budget.spend(20).await;
        client.ready_to_prefetch().await;
        assert_eq!(start.elapsed().as_secs(), 120);
    }
}
