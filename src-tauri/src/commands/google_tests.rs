//! Google-Konten neben Microsoft-Konten: anmelden, neu starten, abmelden. Google
//! ist nachgebaut (wiremock), die Daten sind erfunden.

use serde_json::json;
use tauri::Manager;
use tauri::test::MockRuntime;
use url::Url;
use wiremock::matchers::{body_string_contains, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::accounts_tests::{Pair, app_state, content, keyring, snapshot};
use super::*;
use crate::auth::{GoogleConfig, SecretStore, tests_support::http_client};
use crate::db::Db;
use crate::google::test_server::Gmail;

const CLIENT_ID: &str = "1234567890-beispiel.apps.googleusercontent.com";
const OTHER_CLIENT_ID: &str = "9876543210-anders.apps.googleusercontent.com";
const SCOPES: &str = "openid https://www.googleapis.com/auth/gmail.modify";

/// Google und daneben die beiden Microsoft-Konten aus `Pair`.
pub(super) struct Setup {
    pub(super) pair: Pair,
    pub(super) google: MockServer,
    pub(super) gmail: Gmail,
    /// ID des Google-Kontos; je Test eine andere, denn der Schlüsselbund gilt
    /// für alle zugleich.
    pub(super) id: String,
}

fn config(google: &MockServer, client_id: &str) -> GoogleConfig {
    let base = Url::parse(&google.uri()).unwrap();
    let mut config = GoogleConfig::new(client_id, None).unwrap();
    config.authorize_url = base.join("auth").unwrap();
    config.token_url = base.join("token").unwrap();
    config.user_info_url = base.join("userinfo").unwrap();
    config.gmail_url = base;
    config
}

impl Setup {
    pub(super) async fn new(test: &str) -> Self {
        let google = MockServer::start().await;
        let tokens = json!({
            "expires_in": 3599,
            "access_token": "at-google",
            "refresh_token": "rt-google",
            "scope": SCOPES,
        });
        Mock::given(method("POST"))
            .and(path("/token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(tokens))
            .mount(&google)
            .await;
        Self::account(&google, test, "jana@example.org").await;
        let gmail = Gmail::start(&google).await;
        let mut pair = Pair::new(test, |_, _| ResponseTemplate::new(500)).await;
        pair.state.google = Ok(config(&google, CLIENT_ID));
        Self {
            pair,
            google,
            gmail,
            id: format!("google-{test}"),
        }
    }

    /// Ab jetzt ist im Browser das Konto `sub` angemeldet.
    pub(super) async fn account(google: &MockServer, sub: &str, email: &str) {
        let info = json!({ "sub": sub, "email": email, "name": "Jana Beispiel" });
        Mock::given(path("/userinfo"))
            .respond_with(ResponseTemplate::new(200).set_body_json(info))
            .up_to_n_times(1)
            .mount(google)
            .await;
    }

    async fn sign_in(
        &self,
        known: Option<&str>,
    ) -> CommandResult<(Account, Option<Arc<AccountState>>)> {
        let google = ProviderKind::Google;
        self.pair.state.sign_in(known, google, None, browser).await
    }

    /// Meldet das Google-Konto an.
    pub(super) async fn added(&self) -> Arc<AccountState> {
        self.sign_in(None).await.unwrap().1.unwrap()
    }

    /// Dasselbe Konto nach einem Neustart.
    pub(super) async fn after_restart(&self) -> Arc<AccountState> {
        let state = self
            .restarted(false, Ok(config(&self.google, CLIENT_ID)))
            .await;
        state.account(&self.id).unwrap()
    }

    /// Der Zustand nach einem Neustart mit derselben Datenbank.
    async fn restarted(
        &self,
        microsoft: bool,
        google: Result<GoogleConfig, ConfigError>,
    ) -> AppState {
        let db = self.pair.state.db.clone();
        self.started_with(db, microsoft, google).await
    }

    /// Alle Konten, wenn Daylane über `db` auf dieselbe Datei zugreift.
    pub(super) async fn through(&self, db: Db) -> AppState {
        let google = Ok(config(&self.google, CLIENT_ID));
        self.started_with(db, true, google).await
    }

    async fn started_with(
        &self,
        db: Db,
        microsoft: bool,
        google: Result<GoogleConfig, ConfigError>,
    ) -> AppState {
        let mut state = app_state(&self.pair.server, db).await;
        state.accounts = Default::default();
        state.google = google;
        if !microsoft {
            state.microsoft = Err(ConfigError::Missing);
        }
        state.restore_accounts().await.unwrap();
        state
    }

    pub(super) async fn token_requests(&self) -> usize {
        let requests = self.google.received_requests().await.unwrap();
        requests.iter().filter(|r| r.url.path() == "/token").count()
    }
}

/// Browser, in dem jemand sofort zustimmt.
fn browser(url: &str) -> Result<(), AuthError> {
    let url = Url::parse(url).unwrap();
    let param = |name: &str| url.query_pairs().find(|(k, _)| k == name).unwrap().1;
    let (redirect, state) = (param("redirect_uri"), param("state"));
    let back = format!("{redirect}/?code=c&state={state}");
    tokio::spawn(async move { http_client().get(back).send().await.unwrap() });
    Ok(())
}

fn ids(state: &AppState) -> Vec<String> {
    let accounts = state.accounts.all();
    accounts.iter().map(|a| a.id().to_owned()).collect()
}

async fn stored(db: &Db, id: &str) -> Option<db::StoredAccount> {
    let accounts = db::list_accounts(db).await.unwrap();
    accounts.into_iter().find(|a| a.account.id == id)
}

async fn status(state: AppState) -> serde_json::Value {
    let app: tauri::App<MockRuntime> = tauri::test::mock_app();
    app.manage(state);
    let status = auth_status(app.state::<AppState>()).await.unwrap();
    serde_json::to_value(status).unwrap()
}

#[tokio::test]
async fn google_account_joins_with_an_empty_mailbox() {
    let setup = Setup::new("dabei").await;
    let state = &setup.pair.state;
    let (account, added) = setup.sign_in(None).await.unwrap();
    let added = added.unwrap();
    assert_eq!(account.id, setup.id);
    assert_eq!(
        ids(state),
        [
            setup.pair.a.as_str(),
            setup.pair.b.as_str(),
            setup.id.as_str()
        ]
    );
    assert_eq!(added.provider(), ProviderKind::Google);
    let expected = Capabilities {
        changes_mail: true,
        labels: true,
        ..Capabilities::default()
    };
    assert_eq!(added.capabilities(), expected);
    assert!(added.registration().is_none() && added.mail_server().is_none());
    assert!(added.microsoft_session().is_err() && added.imap_session().is_err());
    let known = stored(&state.db, &setup.id).await.unwrap();
    assert_eq!(known.provider, ProviderKind::Google);
    let grant = GoogleGrant {
        client_id: CLIENT_ID.into(),
        scopes: SCOPES.into(),
    };
    assert_eq!(known.google, Some(grant));

    let sync = added.sync_mail_now().await.unwrap();
    assert_eq!(sync.summary.messages_changed, 0);
    assert!(!sync.is_partial);

    // Senden lehnt es ab, statt es immer wieder zu versuchen.
    let mail = content("Hallo");
    db::insert_outbox(
        &state.db,
        &setup.id,
        "o-9",
        ComposeKind::New,
        None,
        &mail,
        None,
    )
    .await
    .unwrap();
    added.process_outbox_now().await.unwrap();
    let entry = db::get_outbox(&state.db, &setup.id, "o-9").await.unwrap();
    let entry = entry.unwrap();
    assert_eq!(entry.status, db::OutboxStatus::Failed);
    assert_eq!(entry.last_error.unwrap(), texts::provider::unsupported());
    setup.pair.close().await;
}

#[tokio::test]
async fn signing_in_again_keeps_the_account_and_rejects_others() {
    let setup = Setup::new("erneut").await;
    let state = &setup.pair.state;
    let (_, added) = setup.sign_in(None).await.unwrap();
    let before = snapshot(&state.db, &setup.id).await;

    Setup::account(&setup.google, "fremd", "fremd@example.org").await;
    let error = setup.sign_in(Some(&setup.id)).await.err().unwrap();
    assert_eq!(error.kind, ErrorKind::OtherAccount);
    assert_eq!(snapshot(&state.db, &setup.id).await, before);
    assert_eq!(keyring().load("google-fremd").unwrap(), None);
    assert_eq!(ids(state).len(), 3);

    Setup::account(&setup.google, "erneut", "neu@example.org").await;
    let (account, new) = setup.sign_in(Some(&setup.id)).await.unwrap();
    assert!(new.is_none());
    assert_eq!(account.email, "neu@example.org");
    let same = state.account(&setup.id).unwrap();
    assert!(Arc::ptr_eq(&same, &added.unwrap()));

    // Ein Microsoft-Konto bleibt bei Microsoft, auch wenn Google genannt ist.
    let asked = setup.token_requests().await;
    let open = |url: &str| {
        assert!(url.contains("/common/oauth2/v2.0/authorize"), "{url}");
        Err(AuthError::Browser("geschlossen".into()))
    };
    let google = ProviderKind::Google;
    let known = Some(setup.pair.a.as_str());
    assert!(state.sign_in(known, google, None, open).await.is_err());
    assert_eq!(setup.token_requests().await, asked);
    setup.pair.close().await;
}

#[tokio::test]
async fn only_what_can_sign_in_there_reaches_the_browser() {
    let mut setup = Setup::new("ablehnen").await;
    let never = |_: &str| -> Result<(), AuthError> { panic!("Browser geöffnet") };
    let own = OwnRegistration {
        client_id: "11111111-2222-3333-4444-555555555555".into(),
        tenant: None,
    };
    let state = &setup.pair.state;
    let google = ProviderKind::Google;
    assert!(
        state
            .sign_in(None, google, Some(&own), never)
            .await
            .is_err()
    );
    let imap = ProviderKind::Imap;
    assert!(state.sign_in(None, imap, None, never).await.is_err());

    setup.pair.state.google = Err(ConfigError::GoogleMissing);
    let error = setup.sign_in(None).await.err().unwrap();
    assert_eq!(error.kind, ErrorKind::NotConfigured);
    assert_eq!(
        error.message,
        "Die Anmeldung bei Google ist nicht eingerichtet"
    );
    setup.pair.close().await;
}

#[tokio::test]
async fn each_provider_restarts_without_the_other() {
    let setup = Setup::new("allein").await;
    setup.sign_in(None).await.unwrap();
    let google = || Ok(config(&setup.google, CLIENT_ID));

    let without_microsoft = setup.restarted(false, google()).await;
    assert_eq!(ids(&without_microsoft), [setup.id.as_str()]);
    let restored = without_microsoft.account(&setup.id).unwrap();
    restored.sync_mail_now().await.unwrap();
    let shown = status(without_microsoft).await;
    assert_eq!(shown["configured"], false);
    assert_eq!(shown["googleConfigured"], true);
    assert_eq!(shown["googleProblem"], json!(null));
    assert_eq!(shown["accounts"][0]["provider"], "google");

    let missing = Err(ConfigError::GoogleMissing);
    let without_google = setup.restarted(true, missing).await;
    assert_eq!(
        ids(&without_google),
        [setup.pair.a.as_str(), setup.pair.b.as_str()]
    );
    let shown = status(without_google).await;
    assert_eq!(shown["configured"], true);
    assert_eq!(shown["googleConfigured"], false);
    assert_eq!(shown["googleProblem"], json!(null));
    assert_eq!(shown["accounts"][0]["provider"], "microsoft");

    let broken = Err(ConfigError::InvalidGoogleClientId("x".into()));
    let shown = status(setup.restarted(true, broken).await).await;
    assert_eq!(shown["problem"], json!(null));
    assert_eq!(shown["googleProblem"], "Keine Client-ID von Google: x");
    setup.pair.close().await;
}

#[tokio::test]
async fn another_client_id_ends_the_sign_in() {
    let setup = Setup::new("andere-id").await;
    setup.sign_in(None).await.unwrap();
    let asked = setup.token_requests().await;
    let state = setup
        .restarted(true, Ok(config(&setup.google, OTHER_CLIENT_ID)))
        .await;
    let account = state.account(&setup.id).unwrap();
    let error = account.sync_mail_now().await.err().unwrap();
    assert_eq!(error.kind, ErrorKind::ReauthRequired);
    assert_eq!(
        setup.token_requests().await,
        asked,
        "altes Token verschickt"
    );

    // Eine neue Anmeldung hilft.
    Setup::account(&setup.google, "andere-id", "jana@example.org").await;
    let (known, google) = (Some(setup.id.as_str()), ProviderKind::Google);
    state.sign_in(known, google, None, browser).await.unwrap();
    account.sync_mail_now().await.unwrap();
    let grant = stored(&state.db, &setup.id).await.unwrap().google.unwrap();
    assert_eq!(grant.client_id, OTHER_CLIENT_ID);
    setup.pair.close().await;
}

#[tokio::test]
async fn expired_sign_in_shows_up_in_the_sync() {
    let setup = Setup::new("vorbei").await;
    setup.sign_in(None).await.unwrap();
    Mock::given(path("/token"))
        .and(body_string_contains("grant_type=refresh_token"))
        .respond_with(ResponseTemplate::new(400).set_body_json(json!({ "error": "invalid_grant" })))
        .with_priority(1)
        .mount(&setup.google)
        .await;
    let state = setup
        .restarted(true, Ok(config(&setup.google, CLIENT_ID)))
        .await;
    let account = state.account(&setup.id).unwrap();
    let error = account.sync_mail_now().await.err().unwrap();
    assert_eq!(error.kind, ErrorKind::ReauthRequired);
    setup.pair.close().await;
}

#[tokio::test]
async fn signing_out_removes_only_that_account_and_revokes_nothing() {
    let setup = Setup::new("weg").await;
    let state = &setup.pair.state;
    setup.sign_in(None).await.unwrap();
    assert!(keyring().load(&setup.id).unwrap().is_some());
    let others = async || {
        [
            snapshot(&state.db, &setup.pair.a).await,
            snapshot(&state.db, &setup.pair.b).await,
        ]
    };
    let before = others().await;
    let asked = setup.google.received_requests().await.unwrap().len();

    state.dismiss(&setup.id).await.unwrap();

    assert_eq!(keyring().load(&setup.id).unwrap(), None);
    assert_eq!(stored(&state.db, &setup.id).await, None);
    assert_eq!(ids(state), [setup.pair.a.as_str(), setup.pair.b.as_str()]);
    assert_eq!(others().await, before);
    assert!(keyring().load(&setup.pair.a).unwrap().is_some());
    let now = setup.google.received_requests().await.unwrap().len();
    assert_eq!(now, asked, "Anfrage an Google beim Abmelden");
    setup.pair.close().await;
}
