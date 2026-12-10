//! Graph-Client gegen einen nachgebauten Graph-Server (wiremock) mit den
//! Testdaten aus `fixtures/graph`. Die Links darin zeigen auf den Testserver.

use std::sync::Mutex;
use std::time::Duration;

use wiremock::matchers::{body_json, header, headers, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::*;
use crate::auth::AuthError;
use crate::auth::tests_support::http_client;
use crate::db;
use crate::sync;

const ACCOUNT: &str = "acc-1";

/// Gibt Tokens der Reihe nach aus; `invalidate` schaltet zum nächsten.
struct Tokens(Mutex<Vec<&'static str>>);

impl Tokens {
    fn new(tokens: &[&'static str]) -> Self {
        Self(Mutex::new(tokens.to_vec()))
    }
}

impl AccessTokens for Tokens {
    async fn access_token(&self) -> Result<String, AuthError> {
        self.0
            .lock()
            .unwrap()
            .first()
            .map(|t| t.to_string())
            .ok_or(AuthError::ReauthRequired)
    }
    async fn invalidate(&self, token: &str) {
        let mut tokens = self.0.lock().unwrap();
        if tokens.first() == Some(&token) {
            tokens.remove(0);
        }
    }
}

fn fixture(server: &MockServer, name: &str) -> ResponseTemplate {
    let text = std::fs::read_to_string(format!(
        "{}/fixtures/graph/{name}.json",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
    .replace("https://graph.microsoft.com", &server.uri());
    ResponseTemplate::new(200).set_body_raw(text, "application/json")
}

fn client(server: &MockServer, tokens: &[&'static str]) -> GraphClient<Tokens> {
    let base = Url::parse(&format!("{}/v1.0/", server.uri())).unwrap();
    GraphClient::new(http_client(), base, Tokens::new(tokens))
}

#[tokio::test]
async fn syncs_folders_and_inbox_end_to_end() {
    let server = MockServer::start().await;
    let delta = "/v1.0/me/mailFolders('inbox')/messages/delta";
    Mock::given(method("GET"))
        .and(path("/v1.0/me/mailFolders/delta"))
        .and(header("authorization", "Bearer t-1"))
        .respond_with(fixture(&server, "folders_initial"))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1.0/me/mailFolders/inbox/messages/delta"))
        .respond_with(fixture(&server, "inbox_initial_1"))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(delta))
        .and(query_param("$skiptoken", "inbox-p2"))
        .respond_with(fixture(&server, "inbox_initial_2"))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(delta))
        .and(query_param("$deltatoken", "inbox-1"))
        .respond_with(fixture(&server, "inbox_delta_1"))
        .expect(1)
        .mount(&server)
        .await;

    let db = db::open_in_memory().await;
    db::upsert_account(&db, ACCOUNT, "alex.neumann@example.org", None)
        .await
        .unwrap();
    let graph = client(&server, &["t-1"]);

    let folders = sync::sync_mail_folders(&db, &graph, ACCOUNT).await.unwrap();
    assert_eq!(folders.upserted, 5);

    let first = sync::sync_messages(&db, &graph, ACCOUNT, "inbox")
        .await
        .unwrap();
    assert_eq!((first.upserted, first.full), (3, true));

    // Zweiter Lauf mit gespeichertem Delta-Link: msg-2 weg, msg-4 neu.
    let second = sync::sync_messages(&db, &graph, ACCOUNT, "inbox")
        .await
        .unwrap();
    assert!(!second.full);
    let mut ids: Vec<String> = db::list_messages(&db, ACCOUNT, "inbox", 10)
        .await
        .unwrap()
        .into_iter()
        .map(|m| m.id)
        .collect();
    ids.sort();
    assert_eq!(ids, ["msg-1", "msg-3", "msg-4"]);

    // Jede Anfrage bittet um unveränderliche IDs.
    let requests = server.received_requests().await.unwrap();
    for request in &requests {
        let prefer: Vec<&str> = request
            .headers
            .get_all("prefer")
            .iter()
            .filter_map(|v| v.to_str().ok())
            .collect();
        assert!(
            prefer.contains(&r#"IdType="ImmutableId""#),
            "{}",
            request.url
        );
    }

    // Erste Anfrage fragt nur die nötigen Felder ab.
    let initial = requests
        .iter()
        .find(|r| r.url.path() == "/v1.0/me/mailFolders/inbox/messages/delta")
        .unwrap();
    let select = initial
        .url
        .query_pairs()
        .find(|(k, _)| k == "$select")
        .unwrap()
        .1;
    assert!(select.contains("receivedDateTime") && !select.contains("body,"));
}

#[tokio::test]
async fn retries_once_with_new_token_after_401() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(header("authorization", "Bearer abgelaufen"))
        .respond_with(ResponseTemplate::new(401).set_body_string(
            r#"{"error":{"code":"InvalidAuthenticationToken","message":"Access token has expired."}}"#,
        ))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(header("authorization", "Bearer frisch"))
        .respond_with(fixture(&server, "folders_initial"))
        .expect(1)
        .mount(&server)
        .await;

    let page = client(&server, &["abgelaufen", "frisch"])
        .mail_folders_delta(None)
        .await
        .unwrap();
    assert_eq!(page.changes.len(), 5);
}

#[tokio::test]
async fn second_401_is_reported() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(401))
        .expect(2)
        .mount(&server)
        .await;

    let err = client(&server, &["a", "b", "c"])
        .mail_folders_delta(None)
        .await
        .unwrap_err();
    assert!(
        matches!(err, ProviderError::Http { status: 401, .. }),
        "{err:?}"
    );
}

#[tokio::test]
async fn never_sends_token_to_foreign_link() {
    let server = MockServer::start().await;
    let err = client(&server, &["geheim"])
        .messages_delta(
            "inbox",
            Some("https://evil.example/v1.0/me/mailFolders/inbox/messages/delta?$deltatoken=x"),
        )
        .await
        .unwrap_err();
    assert!(matches!(err, ProviderError::InvalidResponse(_)), "{err:?}");
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn throttling_reports_retry_after() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(429).insert_header("Retry-After", "3"))
        .mount(&server)
        .await;

    match client(&server, &["t"]).mail_folders_delta(None).await {
        Err(ProviderError::Throttled { retry_after }) => {
            assert_eq!(retry_after, Duration::from_secs(3))
        }
        other => panic!("erwartet Throttled, war {:?}", other.map(|_| ())),
    }
}

#[tokio::test]
async fn missing_token_surfaces_as_auth_error() {
    let server = MockServer::start().await;
    let err = client(&server, &[])
        .mail_folders_delta(None)
        .await
        .unwrap_err();
    assert!(matches!(
        err,
        ProviderError::Auth(AuthError::ReauthRequired)
    ));
}

#[tokio::test]
async fn resolves_well_known_folder() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1.0/me/mailFolders/inbox"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({ "id": "AAMk-inbox" })),
        )
        .mount(&server)
        .await;
    let id = client(&server, &["t"])
        .well_known_folder_id("inbox")
        .await
        .unwrap();
    assert_eq!(id.as_deref(), Some("AAMk-inbox"));
}

#[tokio::test]
async fn missing_well_known_folder_is_none() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1.0/me/mailFolders/archive"))
        .respond_with(ResponseTemplate::new(404).set_body_json(serde_json::json!({
            "error": { "code": "ErrorFolderNotFound", "message": "The specified folder could not be found." }
        })))
        .mount(&server)
        .await;
    let id = client(&server, &["t"])
        .well_known_folder_id("archive")
        .await
        .unwrap();
    assert_eq!(id, None);
}

#[tokio::test]
async fn fetches_message_body_with_select() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1.0/me/messages/msg-1"))
        .and(query_param("$select", "body"))
        .and(headers(
            "Prefer",
            vec![r#"IdType="ImmutableId""#, "odata.maxpagesize=50"],
        ))
        .respond_with(fixture(&server, "body_msg1_html"))
        .mount(&server)
        .await;
    let body = client(&server, &["t"])
        .message_body("msg-1")
        .await
        .unwrap()
        .expect("Text vorhanden");
    assert_eq!(body.content_type, crate::model::BodyType::Html);
    assert!(body.content.contains("<script>"), "kommt unbereinigt an");
}

#[tokio::test]
async fn missing_message_body_is_none() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1.0/me/messages/weg"))
        .respond_with(ResponseTemplate::new(404).set_body_json(serde_json::json!({
            "error": { "code": "ErrorItemNotFound", "message": "The specified object was not found in the store." }
        })))
        .mount(&server)
        .await;
    let body = client(&server, &["t"]).message_body("weg").await.unwrap();
    assert_eq!(body, None);
}

fn not_found() -> ResponseTemplate {
    ResponseTemplate::new(404).set_body_json(serde_json::json!({
        "error": { "code": "ErrorItemNotFound", "message": "The specified object was not found in the store." }
    }))
}

fn marker_json(marker: &str) -> serde_json::Value {
    serde_json::json!({ "id": MARKER_PROPERTY, "value": marker })
}

#[tokio::test]
async fn creates_new_draft_with_marker() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1.0/me/messages"))
        .and(header("Prefer", r#"IdType="ImmutableId""#))
        .and(body_json(serde_json::json!({
            "singleValueExtendedProperties": [marker_json("out-1")]
        })))
        .respond_with(
            ResponseTemplate::new(201)
                .set_body_json(serde_json::json!({ "id": "draft-1", "isDraft": true })),
        )
        .expect(1)
        .mount(&server)
        .await;
    let id = client(&server, &["t"])
        .create_draft(ComposeKind::New, None, "out-1")
        .await
        .unwrap();
    assert_eq!(id, "draft-1");
}

#[tokio::test]
async fn creates_reply_all_and_forward_from_source() {
    let server = MockServer::start().await;
    for (action, id) in [("createReplyAll", "r-1"), ("createForward", "f-1")] {
        Mock::given(method("POST"))
            .and(path(format!("/v1.0/me/messages/msg-1/{action}")))
            .respond_with(ResponseTemplate::new(201).set_body_json(serde_json::json!({ "id": id })))
            .expect(1)
            .mount(&server)
            .await;
    }
    let graph = client(&server, &["t"]);
    let reply = graph
        .create_draft(ComposeKind::ReplyAll, Some("msg-1"), "out-1")
        .await
        .unwrap();
    let forward = graph
        .create_draft(ComposeKind::Forward, Some("msg-1"), "out-2")
        .await
        .unwrap();
    assert_eq!((reply.as_str(), forward.as_str()), ("r-1", "f-1"));
}

#[tokio::test]
async fn finds_drafts_by_marker() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1.0/me/messages"))
        .and(query_param(
            "$filter",
            format!(
                "singleValueExtendedProperties/Any(ep: ep/id eq '{MARKER_PROPERTY}' and ep/value eq 'out-1')"
            ),
        ))
        .and(query_param("$select", "id,isDraft"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "value": [{ "id": "sent-1", "isDraft": false }]
        })))
        .mount(&server)
        .await;
    let found = client(&server, &["t"])
        .find_by_marker("out-1")
        .await
        .unwrap();
    assert_eq!(
        found,
        vec![RemoteDraft {
            id: "sent-1".into(),
            is_draft: false
        }]
    );
}

#[tokio::test]
async fn updates_draft_with_full_content_and_reports_missing_draft() {
    let server = MockServer::start().await;
    let content = DraftContent {
        subject: "AW: Termin".into(),
        to: vec![crate::model::Recipient {
            name: None,
            address: Some("anna@example.org".into()),
        }],
        cc: vec![],
        bcc: vec![],
        body_html: "<p>Passt</p>".into(),
    };
    Mock::given(method("PATCH"))
        .and(path("/v1.0/me/messages/draft-1"))
        .and(body_json(json::draft_payload(
            &content,
            &marker_json("out-1"),
        )))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({ "id": "draft-1" })),
        )
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("PATCH"))
        .and(path("/v1.0/me/messages/weg"))
        .respond_with(not_found())
        .mount(&server)
        .await;
    let graph = client(&server, &["t"]);
    assert!(
        graph
            .update_draft("draft-1", &content, "out-1")
            .await
            .unwrap()
    );
    assert!(!graph.update_draft("weg", &content, "out-1").await.unwrap());
}

#[tokio::test]
async fn sends_draft_and_renews_token_once() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1.0/me/messages/draft-1/send"))
        .and(header("authorization", "Bearer alt"))
        .respond_with(ResponseTemplate::new(401))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1.0/me/messages/draft-1/send"))
        .and(header("authorization", "Bearer neu"))
        .and(header("content-length", "0"))
        .respond_with(ResponseTemplate::new(202))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1.0/me/messages/weg/send"))
        .respond_with(not_found())
        .mount(&server)
        .await;
    let graph = client(&server, &["alt", "neu"]);
    assert!(graph.send_draft("draft-1").await.unwrap());
    assert!(!graph.send_draft("weg").await.unwrap());
}

#[tokio::test]
async fn deleting_missing_message_is_fine() {
    let server = MockServer::start().await;
    Mock::given(method("DELETE"))
        .and(path("/v1.0/me/messages/weg"))
        .respond_with(not_found())
        .expect(1)
        .mount(&server)
        .await;
    client(&server, &["t"]).delete_message("weg").await.unwrap();
}
