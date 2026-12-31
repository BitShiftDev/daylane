//! Anmeldung bei einem nachgebauten Google (wiremock), mit erfundenen Daten.

use std::sync::Arc;

use serde_json::json;
use wiremock::matchers::{body_string_contains, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::store::MemoryStore;
use super::tests_support::http_client;
use super::*;
use crate::texts::tests_support::in_english;

const CLIENT_ID: &str = "1234567890-beispiel.apps.googleusercontent.com";
const SCOPES: &str = "openid email profile \
     https://www.googleapis.com/auth/gmail.modify \
     https://www.googleapis.com/auth/calendar.events \
     https://www.googleapis.com/auth/calendar.calendarlist.readonly \
     https://www.googleapis.com/auth/calendar.freebusy \
     https://www.googleapis.com/auth/contacts";
/// Google nennt `email` und `profile` in der Antwort bei ihrem langen Namen.
const WITHOUT_CALENDAR: &str = "https://www.googleapis.com/auth/gmail.modify \
     https://www.googleapis.com/auth/contacts openid \
     https://www.googleapis.com/auth/userinfo.email \
     https://www.googleapis.com/auth/userinfo.profile";
const WITHOUT_GMAIL: &str = "openid https://www.googleapis.com/auth/userinfo.email \
     https://www.googleapis.com/auth/calendar.events";

fn config(server: &MockServer, secret: Option<&str>) -> GoogleConfig {
    let base = Url::parse(&server.uri()).unwrap();
    let mut config = GoogleConfig::new(CLIENT_ID, secret).unwrap();
    config.authorize_url = base.join("auth").unwrap();
    config.token_url = base.join("token").unwrap();
    config.user_info_url = base.join("userinfo").unwrap();
    config
}

/// Google mit dem Konto `sub`; die Antwort auf den Code nennt `scope`.
async fn google(sub: &str, scope: Option<&str>) -> MockServer {
    let server = MockServer::start().await;
    let mut tokens = json!({
        "token_type": "Bearer",
        "expires_in": 3599,
        "access_token": "at-1",
        "refresh_token": "rt-1",
    });
    if let Some(scope) = scope {
        tokens["scope"] = scope.into();
    }
    Mock::given(method("POST"))
        .and(path("/token"))
        .and(body_string_contains("grant_type=authorization_code"))
        .respond_with(ResponseTemplate::new(200).set_body_json(tokens))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/userinfo"))
        .and(header("authorization", "Bearer at-1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "sub": sub,
            "name": "Jana Beispiel",
            "email": "jana@example.org",
            "email_verified": true,
        })))
        .mount(&server)
        .await;
    server
}

/// Meldet sich an; der Browser kehrt sofort mit `reply` zurück. Liefert dazu die
/// Parameter der Anmeldeseite.
async fn sign_in_with(
    config: &GoogleConfig,
    store: &Arc<MemoryStore>,
    expected: Option<&Account>,
    reply: &'static str,
) -> (
    Result<SignedIn<GoogleConfig, MemoryStore>, AuthError>,
    Vec<(String, String)>,
) {
    let mut params = Vec::new();
    let open = |url: &str| {
        let url = Url::parse(url).unwrap();
        params = url.query_pairs().into_owned().collect();
        let param = |name: &str| url.query_pairs().find(|(k, _)| k == name).unwrap().1;
        let (redirect, state) = (param("redirect_uri"), param("state"));
        let back = format!("{redirect}/?{reply}&state={state}");
        tokio::spawn(async move { http_client().get(back).send().await.unwrap() });
        Ok(())
    };
    let (http, timeout) = (http_client(), Duration::from_secs(10));
    let result = sign_in(config, &http, store.clone(), expected, open, timeout).await;
    (result, params)
}

/// `name=wert` je Feld; Zufälliges steht als `*` da.
fn fields(params: impl IntoIterator<Item = (String, String)>) -> Vec<String> {
    params
        .into_iter()
        .map(|(k, v)| match k.as_str() {
            "state" | "code_challenge" | "code_verifier" => format!("{k}=*"),
            "redirect_uri" => {
                let port = v.strip_prefix("http://127.0.0.1:").expect(&v);
                port.parse::<u16>().unwrap();
                format!("{k}=*")
            }
            _ => format!("{k}={v}"),
        })
        .collect()
}

/// Felder der Token-Anfragen in der Reihenfolge, in der sie ankamen.
async fn token_requests(server: &MockServer) -> Vec<Vec<String>> {
    let requests = server.received_requests().await.unwrap();
    requests
        .iter()
        .filter(|r| r.url.path() == "/token")
        .map(|r| fields(url::form_urlencoded::parse(&r.body).into_owned()))
        .collect()
}

#[test]
fn addresses_are_those_of_google() {
    let config = GoogleConfig::new(CLIENT_ID, None).unwrap();
    assert_eq!(
        config.authorize_endpoint().as_str(),
        "https://accounts.google.com/o/oauth2/v2/auth"
    );
    assert_eq!(
        config.token_endpoint().as_str(),
        "https://oauth2.googleapis.com/token"
    );
    assert_eq!(
        config.user_info_url.as_str(),
        "https://openidconnect.googleapis.com/v1/userinfo"
    );
    assert_eq!(config.scopes(), SCOPES);
}

#[tokio::test]
async fn sign_in_sends_what_google_expects() {
    for secret in [None, Some("erfunden")] {
        let server = google("42", Some(SCOPES)).await;
        Mock::given(method("POST"))
            .and(path("/token"))
            .and(body_string_contains("grant_type=refresh_token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "expires_in": 3599,
                "access_token": "at-2",
                "scope": SCOPES,
            })))
            .mount(&server)
            .await;
        let store = Arc::new(MemoryStore::default());
        let (result, page) =
            sign_in_with(&config(&server, secret), &store, None, "code=4%2Fc").await;
        let signed_in = result.unwrap();

        let account = &signed_in.account;
        assert_eq!(account.id, "google-42");
        assert_eq!(account.email, "jana@example.org");
        assert_eq!(account.display_name.as_deref(), Some("Jana Beispiel"));
        assert_eq!(signed_in.scopes, SCOPES);
        assert_eq!(store.load("google-42").unwrap().as_deref(), Some("rt-1"));
        assert_eq!(
            fields(page),
            [
                format!("client_id={CLIENT_ID}").as_str(),
                "response_type=code",
                "response_mode=query",
                "redirect_uri=*",
                &format!("scope={SCOPES}"),
                "state=*",
                "code_challenge=*",
                "code_challenge_method=S256",
                "access_type=offline",
                "prompt=select_account consent",
            ]
        );

        // Beim Erneuern kommt kein Refresh-Token; das alte gilt weiter.
        let session = signed_in.session;
        assert_eq!(session.access_token().await.unwrap(), "at-1");
        for _ in 0..2 {
            let token = session.access_token().await.unwrap();
            session.invalidate(&token).await;
            assert_eq!(session.access_token().await.unwrap(), "at-2");
        }
        assert_eq!(store.load("google-42").unwrap().as_deref(), Some("rt-1"));

        let with_secret = |mut fields: Vec<String>| {
            fields.insert(0, format!("client_id={CLIENT_ID}"));
            fields.extend(secret.map(|s| format!("client_secret={s}")));
            fields
        };
        let refresh = with_secret(vec![
            "grant_type=refresh_token".into(),
            "refresh_token=rt-1".into(),
        ]);
        let exchange = with_secret(vec![
            "grant_type=authorization_code".into(),
            "code=4/c".into(),
            "redirect_uri=*".into(),
            "code_verifier=*".into(),
        ]);
        assert_eq!(
            token_requests(&server).await,
            [exchange, refresh.clone(), refresh]
        );
    }
}

#[tokio::test]
async fn calendar_and_contacts_are_optional_but_gmail_is_not() {
    let server = google("42", Some(WITHOUT_CALENDAR)).await;
    let store = Arc::new(MemoryStore::default());
    let (result, _) = sign_in_with(&config(&server, None), &store, None, "code=c").await;
    assert_eq!(result.unwrap().scopes, WITHOUT_CALENDAR);

    // Ohne Angabe gilt, was angefragt war.
    let server = google("42", None).await;
    let (result, _) = sign_in_with(&config(&server, None), &store, None, "code=c").await;
    assert_eq!(result.unwrap().scopes, SCOPES);

    let server = google("42", Some(WITHOUT_GMAIL)).await;
    let store = Arc::new(MemoryStore::default());
    let (result, _) = sign_in_with(&config(&server, None), &store, None, "code=c").await;
    let error = result.err().unwrap();
    assert!(matches!(error, AuthError::GmailNotAllowed), "{error:?}");
    assert!(error.to_string().contains("Häkchen für Gmail"), "{error}");
    assert!(store.0.lock().unwrap().is_empty());
}

#[tokio::test]
async fn refusals_have_their_own_messages() {
    let server = google("42", None).await;
    let store = Arc::new(MemoryStore::default());
    let config = config(&server, None);
    let refused = async |reply| {
        let (result, _) = sign_in_with(&config, &store, None, reply).await;
        result.err().unwrap()
    };
    let denied = refused("error=access_denied").await;
    assert!(matches!(denied, AuthError::GoogleDenied), "{denied:?}");
    let blocked = refused("error=admin_policy_enforced").await;
    assert!(
        matches!(blocked, AuthError::GoogleBlockedByAdmin),
        "{blocked:?}"
    );
    let other = refused("error=org_internal").await;
    assert!(matches!(&other, AuthError::Denied { error, .. } if error == "org_internal"));
    assert!(store.0.lock().unwrap().is_empty());
    assert!(server.received_requests().await.unwrap().is_empty());

    assert!(denied.to_string().starts_with("Du hast die Anmeldung"));
    assert!(blocked.to_string().starts_with("Deine Organisation"));
    let _english = in_english();
    assert!(denied.to_string().starts_with("You cancelled"));
    assert!(blocked.to_string().starts_with("Your organisation"));
}

#[tokio::test]
async fn signing_in_again_accepts_only_the_same_account() {
    let server = google("42", None).await;
    let config = config(&server, None);
    let store = Arc::new(MemoryStore::default());
    store.save("google-7", "rt-alt").unwrap();
    let known = |id: &str| Account {
        id: id.into(),
        email: "alt@example.org".into(),
        display_name: None,
    };

    let other = known("google-7");
    let (result, page) = sign_in_with(&config, &store, Some(&other), "code=c").await;
    let error = result.err().unwrap();
    assert!(
        matches!(&error, AuthError::OtherAccount { expected, found }
            if expected == "alt@example.org" && found == "jana@example.org"),
        "{error:?}"
    );
    assert_eq!(store.load("google-7").unwrap().as_deref(), Some("rt-alt"));
    assert_eq!(store.load("google-42").unwrap(), None);
    let page = fields(page);
    assert_eq!(
        page[page.len() - 3..],
        [
            "access_type=offline",
            "login_hint=alt@example.org",
            "prompt=consent"
        ]
    );

    // Dieselbe ID mit neuer Adresse ist dasselbe Konto.
    let same = known("google-42");
    let (result, _) = sign_in_with(&config, &store, Some(&same), "code=c").await;
    assert_eq!(result.unwrap().account.email, "jana@example.org");
}

#[tokio::test]
async fn only_an_invalid_grant_ends_the_sign_in() {
    for (error, expired) in [("invalid_grant", true), ("invalid_client", false)] {
        let server = MockServer::start().await;
        Mock::given(path("/token"))
            .respond_with(ResponseTemplate::new(400).set_body_json(json!({
                "error": error,
                "error_description": "Token has been expired or revoked.",
            })))
            .mount(&server)
            .await;
        let store = Arc::new(MemoryStore::default());
        store.save("google-42", "rt-1").unwrap();
        let config = config(&server, None);
        let session = Session::restore(config, http_client(), store, "google-42".into());
        let result = session.access_token().await;
        assert_eq!(
            matches!(result, Err(AuthError::ReauthRequired)),
            expired,
            "{error}"
        );
        assert_eq!(matches!(result, Err(AuthError::Denied { .. })), !expired);
    }
}

#[tokio::test]
async fn unusable_answers_store_nothing() {
    let server = MockServer::start().await;
    Mock::given(path("/userinfo"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "sub": "42" })))
        .mount(&server)
        .await;
    Mock::given(path("/token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "expires_in": 3599, "access_token": "at-1",
        })))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(path("/token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "expires_in": 3599, "access_token": "at-1", "refresh_token": "rt-1",
        })))
        .mount(&server)
        .await;
    let store = Arc::new(MemoryStore::default());
    let config = config(&server, None);
    for (reason, not) in [
        ("kein Refresh-Token erhalten", "offline_access"),
        ("Profil ohne Mailadresse", "Refresh-Token"),
    ] {
        let (result, _) = sign_in_with(&config, &store, None, "code=c").await;
        let message = result.err().unwrap().to_string();
        assert!(message.contains(reason), "{message}");
        assert!(!message.contains(not), "{message}");
    }
    assert!(store.0.lock().unwrap().is_empty());
}
