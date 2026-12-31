//! Anmeldung und Token-Erneuerung gegen einen nachgebauten Anmeldeserver (wiremock).
//! Der „Browser“ ist eine Funktion, die die Anmeldeseite prüft und wie Entra zurückleitet.

use std::sync::{Arc, Mutex};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use sha2::{Digest, Sha256};
use wiremock::matchers::{body_string_contains, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::store::MemoryStore;
use super::tests_support::http_client;
use super::*;

const CLIENT_ID: &str = "0b6f2c1e-1d2a-4c3b-9e8f-123456789abc";
const TOKEN_PATH: &str = "/common/oauth2/v2.0/token";

fn config(server: &MockServer) -> MicrosoftConfig {
    let mut config = MicrosoftConfig::new(CLIENT_ID, None).unwrap();
    config.login_base = Url::parse(&server.uri()).unwrap();
    config.graph_base = Url::parse(&format!("{}/v1.0/", server.uri())).unwrap();
    config
}

fn token_json(access: &str, refresh: &str) -> serde_json::Value {
    serde_json::json!({
        "token_type": "Bearer",
        "scope": config::SCOPES,
        "expires_in": 3600,
        "access_token": access,
        "refresh_token": refresh,
    })
}

/// Was der nachgebaute Browser auf der Anmeldeseite gesehen hat.
#[derive(Default, Debug)]
struct Seen {
    params: Vec<(String, String)>,
}

impl Seen {
    fn get(&self, key: &str) -> &str {
        self.params
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
            .unwrap_or_else(|| panic!("Parameter {key} fehlt"))
    }
}

/// Browser, der sofort mit `reply` (z. B. `code=abc`) zurückleitet.
fn browser(
    reply: &'static str,
    seen: Arc<Mutex<Seen>>,
) -> impl FnOnce(&str) -> Result<(), AuthError> {
    move |authorize_url: &str| {
        let url = Url::parse(authorize_url).unwrap();
        assert_eq!(url.path(), "/common/oauth2/v2.0/authorize");
        let params: Vec<(String, String)> = url.query_pairs().into_owned().collect();
        let state = params.iter().find(|(k, _)| k == "state").unwrap().1.clone();
        let redirect = params
            .iter()
            .find(|(k, _)| k == "redirect_uri")
            .unwrap()
            .1
            .replace("localhost", "127.0.0.1");
        seen.lock().unwrap().params = params;
        tokio::spawn(async move {
            http_client()
                .get(format!("{redirect}/?{reply}&state={state}"))
                .send()
                .await
                .unwrap();
        });
        Ok(())
    }
}

#[tokio::test]
async fn sign_in_completes_pkce_flow_and_stores_refresh_token() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(TOKEN_PATH))
        .and(body_string_contains("grant_type=authorization_code"))
        .and(body_string_contains("code=code-123"))
        .respond_with(ResponseTemplate::new(200).set_body_json(token_json("at-1", "rt-1")))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1.0/me"))
        .and(header("authorization", "Bearer at-1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "id": "user-1",
            "displayName": "Alex Neumann",
            "mail": null,
            "userPrincipalName": "alex.neumann@outlook.com",
        })))
        .mount(&server)
        .await;

    let store = Arc::new(MemoryStore::default());
    let seen = Arc::new(Mutex::new(Seen::default()));
    let SignedIn {
        account,
        session,
        scopes,
    } = sign_in(
        &config(&server),
        &http_client(),
        store.clone(),
        None,
        browser("code=code-123", seen.clone()),
        Duration::from_secs(10),
    )
    .await
    .unwrap();

    assert_eq!(account.id, "user-1");
    assert_eq!(scopes, config::SCOPES);
    assert_eq!(
        account.email, "alex.neumann@outlook.com",
        "ohne mail gilt der UPN"
    );
    assert_eq!(store.load("user-1").unwrap().as_deref(), Some("rt-1"));
    assert_eq!(session.access_token().await.unwrap(), "at-1");

    // Anmeldeseite: richtige Parameter, PKCE mit S256.
    let seen = std::mem::take(&mut *seen.lock().unwrap());
    assert_eq!(seen.get("client_id"), CLIENT_ID);
    assert_eq!(seen.get("response_type"), "code");
    assert_eq!(seen.get("code_challenge_method"), "S256");
    // Die Abwesenheitsnotiz braucht mehr; bei der Anmeldung fragt das niemand an.
    assert_eq!(seen.get("scope"), config::SCOPES);
    assert_eq!(seen.get("prompt"), "select_account");
    assert!(seen.get("redirect_uri").starts_with("http://localhost:"));

    // Token-Anfrage: Verifier passt zur Challenge, Redirect stimmt überein.
    let requests = server.received_requests().await.unwrap();
    let token_request = requests
        .iter()
        .find(|r| r.url.path() == TOKEN_PATH)
        .unwrap();
    let form: Vec<(String, String)> = url::form_urlencoded::parse(&token_request.body)
        .into_owned()
        .collect();
    let field = |k: &str| form.iter().find(|(key, _)| key == k).unwrap().1.clone();
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(field("code_verifier").as_bytes()));
    assert_eq!(challenge, seen.get("code_challenge"));
    assert_eq!(field("redirect_uri"), seen.get("redirect_uri"));
    assert_eq!(field("client_id"), CLIENT_ID);
    assert!(
        token_request.headers.get("origin").is_none(),
        "Desktop-Clients dürfen kein Origin senden"
    );
}

#[tokio::test]
async fn sign_in_reports_denial_and_stores_nothing() {
    let server = MockServer::start().await;
    let store = Arc::new(MemoryStore::default());
    let result = sign_in(
        &config(&server),
        &http_client(),
        store.clone(),
        None,
        browser(
            "error=access_denied&error_description=The%20user%20cancelled",
            Arc::default(),
        ),
        Duration::from_secs(10),
    )
    .await;

    match result {
        Err(AuthError::Denied { error, .. }) => assert_eq!(error, "access_denied"),
        Err(other) => panic!("erwartet Denied, war {other:?}"),
        Ok(_) => panic!("erwartet Denied, war erfolgreich"),
    }
    assert!(store.0.lock().unwrap().is_empty());
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn sign_in_fails_cleanly_when_browser_cannot_open() {
    let server = MockServer::start().await;
    let result = sign_in(
        &config(&server),
        &http_client(),
        Arc::new(MemoryStore::default()),
        None,
        |_: &str| Err(AuthError::Browser("kein Browser".into())),
        Duration::from_secs(10),
    )
    .await;
    assert!(matches!(result, Err(AuthError::Browser(_))));
}

fn restored(
    server: &MockServer,
    refresh_token: Option<&str>,
) -> (Session<MicrosoftConfig, MemoryStore>, Arc<MemoryStore>) {
    let store = Arc::new(MemoryStore::default());
    if let Some(token) = refresh_token {
        store.save("user-1", token).unwrap();
    }
    let session = Session::restore(
        config(server),
        http_client(),
        store.clone(),
        "user-1".into(),
    );
    (session, store)
}

#[tokio::test]
async fn restored_session_refreshes_once_and_keeps_rotated_token() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(TOKEN_PATH))
        .and(body_string_contains("grant_type=refresh_token"))
        .and(body_string_contains("refresh_token=rt-alt"))
        .respond_with(ResponseTemplate::new(200).set_body_json(token_json("at-2", "rt-neu")))
        .expect(1)
        .mount(&server)
        .await;

    let (session, store) = restored(&server, Some("rt-alt"));
    assert_eq!(session.access_token().await.unwrap(), "at-2");
    assert_eq!(
        session.access_token().await.unwrap(),
        "at-2",
        "aus dem Speicher"
    );
    assert_eq!(store.load("user-1").unwrap().as_deref(), Some("rt-neu"));
}

#[tokio::test]
async fn rejected_token_is_refreshed_again() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(TOKEN_PATH))
        .respond_with(ResponseTemplate::new(200).set_body_json(token_json("at-2", "rt-2")))
        .expect(2)
        .mount(&server)
        .await;

    let (session, _) = restored(&server, Some("rt-1"));
    let token = session.access_token().await.unwrap();
    session.invalidate("anderes-token").await;
    assert_eq!(
        session.access_token().await.unwrap(),
        token,
        "fremdes Token ändert nichts"
    );
    session.invalidate(&token).await;
    session.access_token().await.unwrap();
}

#[tokio::test]
async fn expired_refresh_token_requires_new_sign_in() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(TOKEN_PATH))
        .respond_with(ResponseTemplate::new(400).set_body_json(serde_json::json!({
            "error": "invalid_grant",
            "error_description": "AADSTS70008: The refresh token has expired.\r\nTrace ID: 1\r\nCorrelation ID: 2",
        })))
        .mount(&server)
        .await;

    let (session, _) = restored(&server, Some("rt-alt"));
    assert!(matches!(
        session.access_token().await,
        Err(AuthError::ReauthRequired)
    ));
}

#[tokio::test]
async fn missing_refresh_token_requires_new_sign_in() {
    let server = MockServer::start().await;
    let (session, _) = restored(&server, None);
    assert!(matches!(
        session.access_token().await,
        Err(AuthError::ReauthRequired)
    ));
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn forget_removes_refresh_token() {
    let server = MockServer::start().await;
    let (session, store) = restored(&server, Some("rt-1"));
    session.forget().await.unwrap();
    assert_eq!(store.load("user-1").unwrap(), None);
}

#[tokio::test]
async fn other_token_errors_keep_their_description() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(TOKEN_PATH))
        .respond_with(ResponseTemplate::new(400).set_body_json(serde_json::json!({
            "error": "invalid_scope",
            "error_description": "AADSTS70011: The provided value for scope is not valid.\r\nTrace ID: 1",
        })))
        .mount(&server)
        .await;

    let (session, _) = restored(&server, Some("rt-1"));
    match session.access_token().await {
        Err(AuthError::Denied { error, description }) => {
            assert_eq!(error, "invalid_scope");
            assert_eq!(
                description,
                "AADSTS70011: The provided value for scope is not valid."
            );
        }
        other => panic!("erwartet Denied, war {:?}", other.map(|_| ())),
    }
}

async fn mount_account(server: &MockServer, id: &str) {
    Mock::given(method("GET"))
        .and(path("/v1.0/me"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "id": id,
            "displayName": null,
            "mail": "alex.neumann@example.org",
            "userPrincipalName": "alex.neumann@example.org",
        })))
        .mount(server)
        .await;
}

fn mailbox_settings(
    session: Arc<Session<MicrosoftConfig, MemoryStore>>,
) -> SessionTokens<MemoryStore> {
    SessionTokens {
        session,
        extra: Some(Extra::MailboxSettings),
    }
}

fn mailbox_scope_requested() -> impl wiremock::Match {
    body_string_contains(config::MAILBOX_SETTINGS_SCOPE)
}

#[tokio::test]
async fn missing_consent_leaves_the_session_usable() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(TOKEN_PATH))
        .and(mailbox_scope_requested())
        .respond_with(ResponseTemplate::new(400).set_body_json(serde_json::json!({
            "error": "invalid_grant",
            "error_description": "AADSTS65001: The user or administrator has not consented.",
        })))
        .with_priority(1)
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path(TOKEN_PATH))
        .respond_with(ResponseTemplate::new(200).set_body_json(token_json("at-1", "rt-2")))
        .expect(1)
        .mount(&server)
        .await;

    let (session, store) = restored(&server, Some("rt-1"));
    let session = Arc::new(session);
    let result = mailbox_settings(session.clone()).access_token().await;
    assert!(matches!(result, Err(AuthError::ConsentRequired)));
    assert_eq!(session.access_token().await.unwrap(), "at-1");
    assert_eq!(store.load("user-1").unwrap().as_deref(), Some("rt-2"));
}

#[tokio::test]
async fn expired_session_is_not_mistaken_for_missing_consent() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(TOKEN_PATH))
        .respond_with(ResponseTemplate::new(400).set_body_json(serde_json::json!({
            "error": "invalid_grant",
        })))
        .mount(&server)
        .await;
    let (session, _) = restored(&server, Some("rt-1"));
    let result = mailbox_settings(Arc::new(session)).access_token().await;
    assert!(matches!(result, Err(AuthError::ReauthRequired)));
}

#[tokio::test]
async fn consent_adds_the_scope_for_the_same_account() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(TOKEN_PATH))
        .and(body_string_contains("grant_type=authorization_code"))
        .and(mailbox_scope_requested())
        .respond_with(ResponseTemplate::new(200).set_body_json(token_json("at-mbx", "rt-2")))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path(TOKEN_PATH))
        .and(body_string_contains("grant_type=refresh_token"))
        .and(body_string_contains("refresh_token=rt-2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(token_json("at-1", "rt-2")))
        .mount(&server)
        .await;
    mount_account(&server, "user-1").await;

    let (session, store) = restored(&server, Some("rt-1"));
    let seen = Arc::new(Mutex::new(Seen::default()));
    session
        .allow(
            Extra::MailboxSettings,
            "alex.neumann@example.org",
            browser("code=c", seen.clone()),
            Duration::from_secs(10),
        )
        .await
        .unwrap();

    let seen = std::mem::take(&mut *seen.lock().unwrap());
    assert_eq!(seen.get("login_hint"), "alex.neumann@example.org");
    assert_eq!(
        seen.get("scope"),
        format!("{} {}", config::SCOPES, config::MAILBOX_SETTINGS_SCOPE)
    );
    assert_eq!(store.load("user-1").unwrap().as_deref(), Some("rt-2"));
    let tokens = mailbox_settings(Arc::new(session));
    assert_eq!(tokens.access_token().await.unwrap(), "at-mbx");
}

#[tokio::test]
async fn consent_of_another_account_changes_nothing() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(TOKEN_PATH))
        .respond_with(ResponseTemplate::new(200).set_body_json(token_json("at-x", "rt-x")))
        .mount(&server)
        .await;
    mount_account(&server, "user-2").await;

    let (session, store) = restored(&server, Some("rt-1"));
    let result = session
        .allow(
            Extra::MailboxSettings,
            "alex.neumann@example.org",
            browser("code=c", Arc::default()),
            Duration::from_secs(10),
        )
        .await;
    assert!(matches!(result, Err(AuthError::OtherAccount { .. })));
    assert_eq!(store.load("user-1").unwrap().as_deref(), Some("rt-1"));
    assert_eq!(store.load("user-2").unwrap(), None);
}

/// Meldet mit einem nachgebauten Browser an, der sofort `reply` zurückgibt.
async fn sign_in_with(
    server: &MockServer,
    store: Arc<MemoryStore>,
    expected: Option<&Account>,
    reply: &'static str,
    seen: Arc<Mutex<Seen>>,
) -> Result<Account, AuthError> {
    let timeout = Duration::from_secs(10);
    let open = browser(reply, seen);
    sign_in(
        &config(server),
        &http_client(),
        store,
        expected,
        open,
        timeout,
    )
    .await
    .map(|signed_in| signed_in.account)
}

#[tokio::test]
async fn signing_in_again_accepts_only_the_same_account() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(TOKEN_PATH))
        .respond_with(ResponseTemplate::new(200).set_body_json(token_json("at-x", "rt-x")))
        .mount(&server)
        .await;
    mount_account(&server, "user-2").await;
    let expected = |id: &str| Account {
        id: id.into(),
        email: "jana@example.org".into(),
        display_name: None,
    };
    let store = Arc::new(MemoryStore::default());
    store.save("user-1", "rt-1").unwrap();
    let seen = Arc::new(Mutex::new(Seen::default()));

    let other = expected("user-1");
    let result = sign_in_with(&server, store.clone(), Some(&other), "code=c", seen.clone()).await;
    assert!(
        matches!(&result, Err(AuthError::OtherAccount { expected, .. }) if expected == "jana@example.org"),
        "{result:?}"
    );
    assert_eq!(store.load("user-1").unwrap().as_deref(), Some("rt-1"));
    assert_eq!(store.load("user-2").unwrap(), None);
    let params = std::mem::take(&mut seen.lock().unwrap().params);
    assert!(params.contains(&("login_hint".into(), "jana@example.org".into())));
    assert!(!params.iter().any(|(k, _)| k == "prompt"));

    let same = expected("user-2");
    let account = sign_in_with(&server, store.clone(), Some(&same), "code=c", seen)
        .await
        .unwrap();
    assert_eq!(account.id, "user-2");
    assert_eq!(store.load("user-2").unwrap().as_deref(), Some("rt-x"));
}

#[tokio::test]
async fn missing_admin_consent_is_told_apart_from_a_refusal() {
    let server = MockServer::start().await;
    let result = |reply| sign_in_with(&server, Arc::default(), None, reply, Arc::default());

    // So kommt es aus Entra zurück: mit Trace-ID in den nächsten Zeilen.
    let blocked = "error=access_denied&error_description=\
                   AADSTS90094%3A%20Admin%20consent%20is%20required.%0D%0ATrace%20ID%3A%201";
    match result(blocked).await {
        Err(AuthError::AdminConsentRequired(reason)) => {
            assert_eq!(reason, "AADSTS90094: Admin consent is required.");
        }
        other => panic!("erwartet AdminConsentRequired, war {other:?}"),
    }
    for reply in [
        "error=access_denied&error_description=AADSTS65004%3A%20User%20declined%20to%20consent",
        "error=access_denied&error_description=AADSTS900944",
        "error=access_denied",
    ] {
        let result = result(reply).await;
        assert!(matches!(result, Err(AuthError::Denied { .. })), "{reply}");
    }

    // Auch beim Einlösen des Codes.
    Mock::given(method("POST"))
        .and(path(TOKEN_PATH))
        .respond_with(ResponseTemplate::new(400).set_body_json(serde_json::json!({
            "error": "invalid_grant",
            "error_description": "AADSTS65001: The user or administrator has not consented.",
        })))
        .mount(&server)
        .await;
    let result = result("code=c").await;
    assert!(matches!(result, Err(AuthError::AdminConsentRequired(_))));
}

/// Felder der Token-Anfragen in der Reihenfolge, in der sie ankamen.
async fn token_requests(server: &MockServer) -> Vec<Vec<(String, String)>> {
    let requests = server.received_requests().await.unwrap();
    requests
        .iter()
        .filter(|r| r.url.path() == TOKEN_PATH)
        .map(|r| url::form_urlencoded::parse(&r.body).into_owned().collect())
        .collect()
}

/// Entra bekommt genau diese Felder in dieser Reihenfolge. Zufälliges steht
/// als `*` da; ob es zusammenpasst, prüfen andere Tests.
#[tokio::test]
async fn requests_to_microsoft_are_fixed() {
    const SCOPES: &str =
        "offline_access User.Read Mail.ReadWrite Mail.Send Calendars.ReadWrite Contacts.ReadWrite";
    const WITH_SETTINGS: &str = "offline_access User.Read Mail.ReadWrite Mail.Send \
                                 Calendars.ReadWrite Contacts.ReadWrite MailboxSettings.ReadWrite";
    let fields = |params: &[(String, String)]| -> Vec<String> {
        let random = ["redirect_uri", "state", "code_challenge", "code_verifier"];
        params
            .iter()
            .map(|(k, v)| {
                let v = if random.contains(&k.as_str()) { "*" } else { v };
                format!("{k}={v}")
            })
            .collect()
    };
    let authorize = |scopes: &str, last: &str| {
        vec![
            format!("client_id={CLIENT_ID}"),
            "response_type=code".into(),
            "response_mode=query".into(),
            "redirect_uri=*".into(),
            format!("scope={scopes}"),
            "state=*".into(),
            "code_challenge=*".into(),
            "code_challenge_method=S256".into(),
            last.into(),
        ]
    };
    let exchange = |scopes: &str| {
        vec![
            format!("client_id={CLIENT_ID}"),
            "grant_type=authorization_code".into(),
            "code=c".into(),
            "redirect_uri=*".into(),
            "code_verifier=*".into(),
            format!("scope={scopes}"),
        ]
    };
    let refresh = |scopes: &str| {
        vec![
            format!("client_id={CLIENT_ID}"),
            "grant_type=refresh_token".into(),
            "refresh_token=rt-1".into(),
            format!("scope={scopes}"),
        ]
    };

    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(TOKEN_PATH))
        .respond_with(ResponseTemplate::new(200).set_body_json(token_json("at-1", "rt-1")))
        .mount(&server)
        .await;
    mount_account(&server, "user-1").await;
    let known = Account {
        id: "user-1".into(),
        email: "alex.neumann@example.org".into(),
        display_name: None,
    };
    let hint = "login_hint=alex.neumann@example.org";
    let seen = Arc::new(Mutex::new(Seen::default()));
    let page = || fields(&seen.lock().unwrap().params);

    sign_in_with(&server, Arc::default(), None, "code=c", seen.clone())
        .await
        .unwrap();
    assert_eq!(page(), authorize(SCOPES, "prompt=select_account"));

    let store = Arc::default();
    sign_in_with(&server, store, Some(&known), "code=c", seen.clone())
        .await
        .unwrap();
    assert_eq!(page(), authorize(SCOPES, hint));

    let (session, _) = restored(&server, Some("rt-1"));
    session.access_token().await.unwrap();
    let tokens = mailbox_settings(Arc::new(session));
    tokens.access_token().await.unwrap();

    let open = browser("code=c", seen.clone());
    let timeout = Duration::from_secs(10);
    tokens
        .session
        .allow(Extra::MailboxSettings, &known.email, open, timeout)
        .await
        .unwrap();
    assert_eq!(page(), authorize(WITH_SETTINGS, hint));

    let sent: Vec<_> = token_requests(&server).await;
    let sent: Vec<_> = sent.iter().map(|form| fields(form)).collect();
    assert_eq!(
        sent,
        [
            exchange(SCOPES),
            exchange(SCOPES),
            refresh(SCOPES),
            refresh(WITH_SETTINGS),
            exchange(WITH_SETTINGS),
        ]
    );
}

/// Ein Anbieter, der alles anders macht als Entra: mit Client-Secret, anderem
/// Host, eigenen Parametern und ohne Berechtigungen in den Token-Anfragen.
/// Ohne die Berechtigung `mail` nimmt er niemanden an.
#[derive(Clone)]
struct OtherProvider {
    base: Url,
}

impl AuthProvider for OtherProvider {
    fn client_id(&self) -> &str {
        "andere-app"
    }
    fn client_secret(&self) -> Option<&str> {
        Some("erfunden")
    }
    fn authorize_endpoint(&self) -> Url {
        self.base.join("anmelden").unwrap()
    }
    fn token_endpoint(&self) -> Url {
        self.base.join("tokens").unwrap()
    }
    fn redirect_host(&self) -> &'static str {
        "127.0.0.1"
    }
    fn scopes(&self) -> String {
        "mail kalender".into()
    }
    fn scopes_in_token_requests(&self) -> bool {
        false
    }
    fn authorize_params(&self, _: Option<&Account>) -> Vec<(&'static str, String)> {
        vec![("prompt", "consent".into()), ("extra", "1".into())]
    }
    async fn account(
        &self,
        _: &reqwest::Client,
        tokens: &token::Tokens,
    ) -> Result<Account, ProviderError> {
        let scope = tokens.scope.clone().unwrap_or_else(|| self.scopes());
        if !scope.split(' ').any(|s| s == "mail") {
            return Err(AuthError::ConsentRequired.into());
        }
        Ok(Account {
            id: "other-1".into(),
            email: "jana@example.org".into(),
            display_name: None,
        })
    }
    fn explain_denial(&self, _: AuthError) -> AuthError {
        AuthError::AdminConsentRequired("gedeutet".into())
    }
    fn needs_new_sign_in(&self, error: &str) -> bool {
        error == "weg"
    }
}

/// Meldet sich bei `OtherProvider` an; die Token-Antwort nennt `scope`.
async fn sign_in_elsewhere(
    server: &MockServer,
    scope: Option<&str>,
    reply: &'static str,
) -> (
    Result<Session<OtherProvider, MemoryStore>, AuthError>,
    Arc<MemoryStore>,
    Url,
) {
    let mut body = token_json("at-1", "rt-1");
    body["scope"] = scope.into();
    Mock::given(method("POST"))
        .and(path("/tokens"))
        .and(body_string_contains("grant_type=authorization_code"))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount(server)
        .await;
    let provider = OtherProvider {
        base: Url::parse(&server.uri()).unwrap(),
    };
    let store = Arc::new(MemoryStore::default());
    let mut page = None;
    let open = |url: &str| {
        let url = page.insert(Url::parse(url).unwrap());
        let param = |name: &str| url.query_pairs().find(|(k, _)| k == name).unwrap().1;
        let back = format!(
            "{}/?{reply}&state={}",
            param("redirect_uri"),
            param("state")
        );
        tokio::spawn(async move { http_client().get(back).send().await.unwrap() });
        Ok(())
    };
    let timeout = Duration::from_secs(10);
    let result = sign_in(
        &provider,
        &http_client(),
        store.clone(),
        None,
        open,
        timeout,
    )
    .await;
    (
        result.map(|signed_in| signed_in.session),
        store,
        page.unwrap(),
    )
}

#[tokio::test]
async fn another_provider_brings_its_own_requests() {
    let server = MockServer::start().await;
    let (session, store, page) = sign_in_elsewhere(&server, None, "code=c").await;
    let session = session.unwrap();
    assert_eq!(store.load("other-1").unwrap().as_deref(), Some("rt-1"));

    assert_eq!(page.path(), "/anmelden");
    let param = |name: &str| page.query_pairs().find(|(k, _)| k == name).unwrap().1;
    assert_eq!(param("client_id"), "andere-app");
    assert_eq!(param("scope"), "mail kalender");
    assert_eq!(param("prompt"), "consent");
    assert_eq!(param("extra"), "1");
    assert!(param("redirect_uri").starts_with("http://127.0.0.1:"));
    assert!(!page.as_str().contains("erfunden"), "Secret im Browser");

    Mock::given(method("POST"))
        .and(path("/tokens"))
        .and(body_string_contains("grant_type=refresh_token"))
        .respond_with(
            ResponseTemplate::new(400).set_body_json(serde_json::json!({ "error": "weg" })),
        )
        .mount(&server)
        .await;
    session.invalidate("at-1").await;
    assert!(matches!(
        session.access_token().await,
        Err(AuthError::ReauthRequired)
    ));

    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 2);
    for request in &requests {
        let body = std::str::from_utf8(&request.body).unwrap();
        assert!(body.contains("client_secret=erfunden"), "{body}");
        assert!(!body.contains("scope="), "{body}");
    }
}

#[tokio::test]
async fn provider_judges_granted_scopes_and_denials() {
    let server = MockServer::start().await;
    let (granted, ..) = sign_in_elsewhere(&server, Some("mail"), "code=c").await;
    assert!(granted.is_ok());

    let server = MockServer::start().await;
    let (missing, store, _) = sign_in_elsewhere(&server, Some("kalender"), "code=c").await;
    assert!(matches!(missing, Err(AuthError::ConsentRequired)));
    assert!(store.0.lock().unwrap().is_empty());

    let (denied, ..) = sign_in_elsewhere(&server, None, "error=access_denied").await;
    assert!(matches!(denied, Err(AuthError::AdminConsentRequired(r)) if r == "gedeutet"));
}
