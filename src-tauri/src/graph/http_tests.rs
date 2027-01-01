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
    assert!(matches!(err, ProviderError::Unauthorized(_)), "{err:?}");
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

/// Eine Mail, wie Graph sie nach PATCH, `move` oder GET zurückgibt.
fn graph_message(id: &str, folder: &str, is_read: bool, flag: &str) -> serde_json::Value {
    serde_json::json!({
        "id": id,
        "parentFolderId": folder,
        "conversationId": "conv-1",
        "subject": "Angebot",
        "isRead": is_read,
        "flag": { "flagStatus": flag },
        "receivedDateTime": "2026-12-10T08:00:00Z"
    })
}

#[tokio::test]
async fn marks_mail_read_and_flagged_with_only_the_changed_fields() {
    let server = MockServer::start().await;
    Mock::given(method("PATCH"))
        .and(path("/v1.0/me/messages/msg-1"))
        .and(body_json(serde_json::json!({ "isRead": true })))
        .respond_with(ResponseTemplate::new(200).set_body_json(graph_message(
            "msg-1",
            "inbox-id",
            true,
            "notFlagged",
        )))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("PATCH"))
        .and(path("/v1.0/me/messages/msg-1"))
        .and(body_json(
            serde_json::json!({ "flag": { "flagStatus": "flagged" } }),
        ))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(graph_message("msg-1", "inbox-id", true, "flagged")),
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

    let read = graph
        .update_message(
            "msg-1",
            &MessageFlags {
                is_read: Some(true),
                ..MessageFlags::default()
            },
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        (read.folder_id.as_str(), read.is_read),
        ("inbox-id", Some(true))
    );

    let flagged = graph
        .update_message(
            "msg-1",
            &MessageFlags {
                flagged: Some(true),
                ..MessageFlags::default()
            },
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(flagged.flag_status.as_deref(), Some("flagged"));

    let gone = graph
        .update_message("weg", &MessageFlags::default())
        .await
        .unwrap();
    assert_eq!(gone, None);
}

#[tokio::test]
async fn moves_mail_and_returns_it_in_the_destination() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1.0/me/messages/msg-1/move"))
        .and(body_json(
            serde_json::json!({ "destinationId": "archive-id" }),
        ))
        .and(header("prefer", r#"IdType="ImmutableId""#))
        .respond_with(ResponseTemplate::new(201).set_body_json(graph_message(
            "msg-1",
            "archive-id",
            true,
            "notFlagged",
        )))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1.0/me/messages/weg/move"))
        .respond_with(not_found())
        .mount(&server)
        .await;
    let graph = client(&server, &["t"]);

    let moved = graph
        .move_message("msg-1", "archive-id")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        (moved.id.as_str(), moved.folder_id.as_str()),
        ("msg-1", "archive-id")
    );
    assert_eq!(graph.move_message("weg", "archive-id").await.unwrap(), None);
}

#[tokio::test]
async fn changes_mail_folders() {
    fn folder(id: &str, parent: &str, name: &str) -> serde_json::Value {
        serde_json::json!({ "id": id, "parentFolderId": parent, "displayName": name })
    }
    let server = MockServer::start().await;
    let answers = [
        (
            "POST",
            "/v1.0/me/mailFolders",
            serde_json::json!({ "displayName": "Rechnungen" }),
            folder("f-1", "root", "Rechnungen"),
        ),
        (
            "POST",
            "/v1.0/me/mailFolders/f-1/childFolders",
            serde_json::json!({ "displayName": "2026" }),
            folder("f-2", "f-1", "2026"),
        ),
        (
            "PATCH",
            "/v1.0/me/mailFolders/f-1",
            serde_json::json!({ "displayName": "Belege" }),
            folder("f-1", "root", "Belege"),
        ),
        (
            "POST",
            "/v1.0/me/mailFolders/f-1/move",
            serde_json::json!({ "destinationId": "trash" }),
            folder("f-1", "trash", "Belege"),
        ),
    ];
    for (verb, at, body, answer) in answers {
        Mock::given(method(verb))
            .and(path(at))
            .and(body_json(body))
            .respond_with(ResponseTemplate::new(200).set_body_json(answer))
            .expect(1)
            .mount(&server)
            .await;
    }
    Mock::given(method("DELETE"))
        .and(path("/v1.0/me/mailFolders/f-1"))
        .respond_with(ResponseTemplate::new(204))
        .expect(1)
        .mount(&server)
        .await;
    let graph = client(&server, &["t"]);
    let place = |f: Option<MailFolder>| {
        let f = f.unwrap();
        (f.id, f.parent_id.unwrap(), f.display_name.unwrap())
    };
    let expected = |id: &str, parent: &str, name: &str| (id.into(), parent.into(), name.into());

    let top = graph.create_mail_folder(None, "Rechnungen").await.unwrap();
    assert_eq!(place(top), expected("f-1", "root", "Rechnungen"));
    let below = graph.create_mail_folder(Some("f-1"), "2026").await.unwrap();
    assert_eq!(place(below), expected("f-2", "f-1", "2026"));
    let renamed = graph.rename_mail_folder("f-1", "Belege").await.unwrap();
    assert_eq!(place(renamed), expected("f-1", "root", "Belege"));
    let moved = graph.move_mail_folder("f-1", "trash").await.unwrap();
    assert_eq!(place(moved), expected("f-1", "trash", "Belege"));
    graph.delete_mail_folder("f-1").await.unwrap();
}

#[tokio::test]
async fn a_missing_mail_folder_is_no_error() {
    let server = MockServer::start().await;
    Mock::given(wiremock::matchers::any())
        .respond_with(not_found())
        .mount(&server)
        .await;
    let graph = client(&server, &["t"]);

    assert_eq!(
        graph.create_mail_folder(Some("weg"), "Neu").await.unwrap(),
        None
    );
    assert_eq!(graph.rename_mail_folder("weg", "Neu").await.unwrap(), None);
    assert_eq!(graph.move_mail_folder("weg", "trash").await.unwrap(), None);
    graph.delete_mail_folder("weg").await.unwrap();
}

#[tokio::test]
async fn fetches_single_mail_with_its_folder() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1.0/me/messages/msg-1"))
        .and(query_param("$select", SEARCH_FIELDS))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(graph_message("msg-1", "inbox-id", false, "flagged")),
        )
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1.0/me/messages/weg"))
        .respond_with(not_found())
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1.0/me/messages/ohne-ordner"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({ "id": "ohne-ordner" })),
        )
        .mount(&server)
        .await;
    let graph = client(&server, &["t"]);

    let mail = graph.get_message("msg-1").await.unwrap().unwrap();
    assert_eq!(mail.folder_id, "inbox-id");
    assert_eq!(mail.is_read, Some(false));
    assert_eq!(graph.get_message("weg").await.unwrap(), None);
    assert!(matches!(
        graph.get_message("ohne-ordner").await,
        Err(ProviderError::InvalidResponse(_))
    ));
}

fn file<'a>(name: &'a str, content_type: &'a str) -> FileInfo<'a> {
    FileInfo {
        name,
        content_type,
        content_id: None,
    }
}

#[tokio::test]
async fn attaches_small_file_as_base64() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1.0/me/messages/draft-1/attachments"))
        .and(body_json(json::small_attachment_payload(
            file("Notiz.txt", "text/plain"),
            b"Hallo",
        )))
        .respond_with(
            ResponseTemplate::new(201).set_body_json(serde_json::json!({ "id": "att-1" })),
        )
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1.0/me/messages/weg/attachments"))
        .respond_with(not_found())
        .mount(&server)
        .await;
    let graph = client(&server, &["t"]);
    assert_eq!(
        graph
            .add_attachment("draft-1", file("Notiz.txt", "text/plain"), b"Hallo")
            .await
            .unwrap()
            .as_deref(),
        Some("att-1")
    );
    assert_eq!(
        graph
            .add_attachment("weg", file("Notiz.txt", "text/plain"), b"Hallo")
            .await
            .unwrap(),
        None
    );
}

#[tokio::test]
async fn uploads_large_file_in_chunks_without_token() {
    let server = MockServer::start().await;
    let upload_url = format!("{}/upload/session-1?token=geheim", server.uri());
    Mock::given(method("POST"))
        .and(path(
            "/v1.0/me/messages/draft-1/attachments/createUploadSession",
        ))
        .and(body_json(json::upload_session_payload(
            file("Plan.pdf", "application/pdf"),
            10,
        )))
        .respond_with(
            ResponseTemplate::new(201)
                .set_body_json(serde_json::json!({ "uploadUrl": upload_url })),
        )
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("PUT"))
        .and(path("/upload/session-1"))
        .and(header("content-range", "bytes 0-5/10"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({ "nextExpectedRanges": ["6-"] })),
        )
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("PUT"))
        .and(path("/upload/session-1"))
        .and(header("content-range", "bytes 6-9/10"))
        .respond_with(ResponseTemplate::new(201).insert_header(
            "location",
            "https://outlook.office.com/api/v2.0/Users('u')/Messages('draft-1')/Attachments('AAMk=')",
        ))
        .expect(1)
        .mount(&server)
        .await;
    let graph = client(&server, &["t"]);

    let url = graph
        .create_upload_session("draft-1", file("Plan.pdf", "application/pdf"), 10)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        graph.upload_chunk(&url, 0, 10, b"012345").await.unwrap(),
        UploadProgress::More { next_offset: 6 }
    );
    assert_eq!(
        graph.upload_chunk(&url, 6, 10, b"6789").await.unwrap(),
        UploadProgress::Done {
            attachment_id: Some("AAMk=".into())
        }
    );

    let requests = server.received_requests().await.unwrap();
    for put in requests.iter().filter(|r| r.method.as_str() == "PUT") {
        assert!(
            !put.headers.contains_key("authorization"),
            "Token geht nicht an die Upload-Adresse"
        );
    }
}

#[tokio::test]
async fn upload_chunk_rejects_unencrypted_address() {
    let graph = GraphClient::new(
        http_client(),
        Url::parse("https://graph.example/v1.0/").unwrap(),
        Tokens::new(&["t"]),
    );
    let err = graph
        .upload_chunk("http://upload.example/s", 0, 1, b"x")
        .await
        .unwrap_err();
    assert!(matches!(err, ProviderError::InvalidResponse(_)));
}

#[tokio::test]
async fn lists_and_downloads_attachments() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1.0/me/messages/msg-1/attachments"))
        .and(query_param(
            "$select",
            "id,name,contentType,size,isInline,microsoft.graph.fileAttachment/contentId",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "value": [{
                "@odata.type": "#microsoft.graph.fileAttachment",
                "id": "a-1", "name": "Plan.pdf", "contentType": "application/pdf",
                "size": 1234, "isInline": false, "contentId": "<plan@x>"
            }]
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1.0/me/messages/msg-1/attachments/a-1/$value"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(vec![0u8, 159, 146, 150]))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1.0/me/messages/weg/attachments"))
        .respond_with(not_found())
        .mount(&server)
        .await;
    let graph = client(&server, &["t"]);

    let list = graph.list_attachments("msg-1").await.unwrap().unwrap();
    assert_eq!(list[0].name, "Plan.pdf");
    assert_eq!(list[0].content_id.as_deref(), Some("plan@x"));
    assert_eq!(
        graph.attachment_content("msg-1", "a-1").await.unwrap(),
        Some(vec![0u8, 159, 146, 150]),
        "Bytes unverändert, auch wenn sie kein UTF-8 sind"
    );
    assert_eq!(graph.list_attachments("weg").await.unwrap(), None);
}

#[tokio::test]
async fn searches_whole_mailbox_with_quoted_term() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1.0/me/messages"))
        .and(query_param("$search", "\"Angebot Möbel\""))
        .and(query_param("$top", "50"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "value": [{ "id": "m-1", "parentFolderId": "archive", "subject": "Angebot Möbel" }]
        })))
        .expect(1)
        .mount(&server)
        .await;
    let found = client(&server, &["t"])
        .search_messages(" Angebot \"Möbel")
        .await
        .unwrap();
    assert_eq!(found.messages.len(), 1);
    assert_eq!(found.messages[0].folder_id, "archive");
}

#[tokio::test]
async fn searches_people_with_quoted_term() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1.0/me/people"))
        .and(query_param("$search", "\"lea b\""))
        .and(query_param("$select", "displayName,scoredEmailAddresses"))
        .and(query_param("$top", "10"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "value": [{
                "displayName": "Lea Brandt",
                "scoredEmailAddresses": [{ "address": "lea.brandt@example.com" }]
            }]
        })))
        .expect(1)
        .mount(&server)
        .await;
    let found = client(&server, &["t"])
        .search_people(" lea  b")
        .await
        .unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].address.as_deref(), Some("lea.brandt@example.com"));
}

#[tokio::test]
async fn reads_and_sets_the_auto_reply() {
    let setting = serde_json::json!({
        "status": "scheduled",
        "externalAudience": "contactsOnly",
        "scheduledStartDateTime": { "dateTime": "2026-12-24T11:00:00.0000000", "timeZone": "UTC" },
        "scheduledEndDateTime": { "dateTime": "2027-01-04T07:00:00.0000000", "timeZone": "UTC" },
        "internalReplyMessage": "<p>Bin weg</p>",
        "externalReplyMessage": "<p>Nicht da</p>",
    });
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1.0/me/mailboxSettings/automaticRepliesSetting"))
        .respond_with(ResponseTemplate::new(200).set_body_json(&setting))
        .expect(1)
        .mount(&server)
        .await;
    let client = client(&server, &["t"]);
    let reply = client.auto_reply().await.unwrap();

    Mock::given(method("PATCH"))
        .and(path("/v1.0/me/mailboxSettings"))
        .and(body_json(json::auto_reply_payload(&reply)))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({ "automaticRepliesSetting": setting })),
        )
        .expect(1)
        .mount(&server)
        .await;
    assert_eq!(client.set_auto_reply(&reply).await.unwrap(), reply);
}

#[tokio::test]
async fn syncs_calendars_and_events_in_utc() {
    let server = MockServer::start().await;
    let in_utc = || {
        headers(
            "Prefer",
            vec![
                r#"IdType="ImmutableId""#,
                r#"outlook.timezone="UTC""#,
                "odata.maxpagesize=50",
            ],
        )
    };
    Mock::given(method("GET"))
        .and(path("/v1.0/me/calendars"))
        .and(query_param(
            "$select",
            "id,name,color,hexColor,isDefaultCalendar,canEdit,allowedOnlineMeetingProviders,owner",
        ))
        .respond_with(fixture(&server, "calendars"))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1.0/me/calendarView/delta"))
        .and(query_param("startDateTime", "2026-09-01T00:00:00Z"))
        .and(query_param("endDateTime", "2028-01-01T00:00:00Z"))
        .and(in_utc())
        .respond_with(fixture(&server, "events_initial_1"))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1.0/me/calendarView/delta"))
        .and(query_param("$skiptoken", "events-p2"))
        .and(in_utc())
        .respond_with(fixture(&server, "events_initial_2"))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1.0/me/calendars/cal-birthdays/calendarView"))
        .and(query_param("startDateTime", "2026-09-01T00:00:00Z"))
        .and(query_param("$select", EVENT_FIELDS))
        .and(in_utc())
        .respond_with(fixture(&server, "birthdays_view"))
        .expect(1)
        .mount(&server)
        .await;

    let db = db::open_in_memory().await;
    db::upsert_account(&db, ACCOUNT, "alex.neumann@example.org", None)
        .await
        .unwrap();
    let graph = client(&server, &["t"]);
    let window = crate::model::TimeWindow {
        start: "2026-09-01T00:00:00Z".into(),
        end: "2028-01-01T00:00:00Z".into(),
    };

    sync::sync_calendar_list(&db, &graph, ACCOUNT)
        .await
        .unwrap();
    let calendars = db::list_calendars(&db, ACCOUNT).await.unwrap();
    for calendar in calendars.iter().filter(|c| c.id != "cal-holidays") {
        sync::sync_events(&db, &graph, ACCOUNT, calendar, &window)
            .await
            .unwrap();
    }

    let events = db::events_between(&db, ACCOUNT, "2026-12-01T00:00:00Z", "2027-01-01T00:00:00Z")
        .await
        .unwrap();
    assert_eq!(events.len(), 5);
    assert_eq!(events[0].id, "evt-standup-1");
    assert_eq!(events[0].start.as_deref(), Some("2026-12-07T08:15:00Z"));
}

#[tokio::test]
async fn asks_for_default_calendar_when_list_does_not_say() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1.0/me/calendars"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "value": [
                { "id": "cal-a", "name": "Kalender" },
                { "id": "cal-b", "name": "Geburtstage" }
            ]
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1.0/me/calendar"))
        .and(query_param("$select", "id"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({ "id": "cal-a" })),
        )
        .expect(1)
        .mount(&server)
        .await;

    let calendars = client(&server, &["t"]).calendars().await.unwrap();

    let defaults: Vec<_> = calendars
        .iter()
        .map(|c| (c.id.as_str(), c.is_default))
        .collect();
    assert_eq!(defaults, [("cal-a", true), ("cal-b", false)]);
}

fn created(server: &MockServer) -> ResponseTemplate {
    let text = std::fs::read_to_string(format!(
        "{}/fixtures/graph/event_created.json",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
    .replace("https://graph.microsoft.com", &server.uri());
    ResponseTemplate::new(201).set_body_raw(text, "application/json")
}

#[tokio::test]
async fn creates_event_in_calendar_with_transaction_id_in_utc() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1.0/me/calendars/cal-default/events"))
        .and(headers(
            "Prefer",
            vec![r#"IdType="ImmutableId""#, r#"outlook.timezone="UTC""#],
        ))
        .and(body_json(serde_json::json!({
            "subject": "Zahnarzt",
            "start": { "dateTime": "2026-12-15T10:00:00", "timeZone": "Europe/Berlin" },
            "end": { "dateTime": "2026-12-15T11:00:00", "timeZone": "Europe/Berlin" },
            "isAllDay": false,
            "transactionId": "op-1"
        })))
        .respond_with(created(&server))
        .expect(1)
        .mount(&server)
        .await;
    let zoned = |t: &str| crate::model::ZonedTime {
        date_time: t.into(),
        time_zone: "Europe/Berlin".into(),
    };
    let fields = crate::model::EventFields {
        subject: Some("Zahnarzt".into()),
        start: Some(zoned("2026-12-15T10:00:00")),
        end: Some(zoned("2026-12-15T11:00:00")),
        is_all_day: Some(false),
        ..Default::default()
    };
    let event = client(&server, &["t"])
        .create_event("cal-default", &fields, None, "op-1")
        .await
        .unwrap();
    assert_eq!(event.id, "evt-created");
    assert_eq!(event.calendar_id, "cal-default");
    assert_eq!(event.start.as_deref(), Some("2026-12-15T09:00:00Z"));
    assert_eq!(event.location.as_deref(), Some("Praxis Dr. Weber"));
}

#[tokio::test]
async fn updates_event_and_reports_missing_one() {
    let server = MockServer::start().await;
    Mock::given(method("PATCH"))
        .and(path("/v1.0/me/events/evt-created"))
        .and(body_json(
            serde_json::json!({ "subject": "Zahnarzt (verschoben)" }),
        ))
        .respond_with(fixture(&server, "event_created"))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("PATCH"))
        .and(path("/v1.0/me/events/gone"))
        .respond_with(not_found())
        .mount(&server)
        .await;
    let graph = client(&server, &["t"]);
    let fields = crate::model::EventFields {
        subject: Some("Zahnarzt (verschoben)".into()),
        ..Default::default()
    };
    let updated = graph
        .update_event("evt-created", "cal-default", &fields)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(updated.id, "evt-created");
    assert!(
        graph
            .update_event("gone", "cal-default", &fields)
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn reads_the_current_description_of_an_event() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1.0/me/events/evt-teams"))
        .and(query_param("$select", "isOnlineMeeting,body"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "id": "evt-teams",
            "isOnlineMeeting": true,
            "body": { "contentType": "html", "content": "<p>Agenda</p>" }
        })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1.0/me/events/gone"))
        .respond_with(not_found())
        .mount(&server)
        .await;
    let graph = client(&server, &["t"]);
    let current = graph.event_body("evt-teams").await.unwrap().unwrap();
    assert!(current.is_online_meeting);
    assert_eq!(current.body.unwrap().content, "<p>Agenda</p>");
    assert!(graph.event_body("gone").await.unwrap().is_none());
}

#[tokio::test]
async fn deleting_missing_event_is_fine() {
    let server = MockServer::start().await;
    Mock::given(method("DELETE"))
        .and(path("/v1.0/me/events/gone"))
        .respond_with(not_found())
        .expect(1)
        .mount(&server)
        .await;
    client(&server, &["t"]).delete_event("gone").await.unwrap();
}

#[tokio::test]
async fn responds_to_invitation_with_comment() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1.0/me/events/evt-meeting/tentativelyAccept"))
        .and(body_json(serde_json::json!({
            "comment": "Komme etwas später",
            "sendResponse": true
        })))
        .respond_with(ResponseTemplate::new(202))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1.0/me/events/gone/decline"))
        .respond_with(not_found())
        .mount(&server)
        .await;
    let graph = client(&server, &["t"]);
    assert!(
        graph
            .respond_to_event(
                "evt-meeting",
                crate::model::EventResponse::TentativelyAccept,
                Some("Komme etwas später"),
                true
            )
            .await
            .unwrap()
    );
    assert!(
        !graph
            .respond_to_event("gone", crate::model::EventResponse::Decline, None, false)
            .await
            .unwrap()
    );
}

#[tokio::test]
async fn reads_series_times_in_local_zone() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1.0/me/events/series-jour-fixe"))
        .and(query_param("$select", "start,end"))
        .and(headers(
            "Prefer",
            vec![
                r#"IdType="ImmutableId""#,
                r#"outlook.timezone="Europe/Berlin""#,
                "odata.maxpagesize=50",
            ],
        ))
        .respond_with(fixture(&server, "event_master_berlin"))
        .expect(1)
        .mount(&server)
        .await;
    let graph = client(&server, &["t"]);
    let (start, _) = graph
        .event_times("series-jour-fixe", "Europe/Berlin")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(start.date_time, "2027-03-15T09:00:00");
    // Eine Zeitzone, die aus der Prefer-Angabe ausbräche, geht gar nicht erst raus.
    assert!(
        graph
            .event_times("series-jour-fixe", "UTC\", odata.x=\"1")
            .await
            .is_err()
    );
}

#[tokio::test]
async fn syncs_contact_folders_and_contacts_end_to_end() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1.0/me/contactFolders"))
        .and(query_param("$select", CONTACT_FOLDER_FIELDS))
        .respond_with(fixture(&server, "contact_folders"))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1.0/me/contacts"))
        .and(query_param("$top", "1"))
        .and(query_param("$select", "parentFolderId"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "value": [{ "id": "ct-jana", "parentFolderId": "cf-default" }]
        })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1.0/me/contactFolders/cf-default/contacts/delta"))
        .and(query_param("$select", CONTACT_FIELDS))
        .respond_with(fixture(&server, "contacts_initial_1"))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1.0/me/contactFolders/cf-default/contacts/delta"))
        .and(query_param("$skiptoken", "contacts-p2"))
        .respond_with(fixture(&server, "contacts_initial_2"))
        .expect(1)
        .mount(&server)
        .await;

    let db = db::open_in_memory().await;
    db::upsert_account(&db, ACCOUNT, "alex@example.org", None)
        .await
        .unwrap();
    let graph = client(&server, &["t"]);
    sync::sync_contact_folders(&db, &graph, ACCOUNT)
        .await
        .unwrap();
    let folders = db::list_contact_folders(&db, ACCOUNT).await.unwrap();
    let ids: Vec<_> = folders
        .iter()
        .map(|f| (f.id.as_str(), f.is_default))
        .collect();
    assert_eq!(
        ids,
        [
            ("cf-default", true),
            ("cf-colleagues", false),
            ("cf-family", false)
        ]
    );

    sync::sync_contacts(&db, &graph, ACCOUNT, &folders[0])
        .await
        .unwrap();

    assert_eq!(
        db::list_contacts(&db, ACCOUNT, None).await.unwrap().len(),
        3
    );
    assert_eq!(
        db::delta_link(&db, ACCOUNT, &db::contacts_resource("cf-default"))
            .await
            .unwrap(),
        Some(format!(
            "{}/v1.0/me/contactFolders/cf-default/contacts/delta?$deltatoken=contacts-1",
            server.uri()
        ))
    );
}

#[tokio::test]
async fn default_contact_folder_comes_from_subfolders_when_it_is_empty() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1.0/me/contactFolders"))
        .respond_with(fixture(&server, "contact_folders"))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1.0/me/contacts"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({ "value": [] })))
        .mount(&server)
        .await;

    let folders = client(&server, &["t"]).contact_folders().await.unwrap();

    let ids: Vec<_> = folders
        .iter()
        .map(|f| (f.id.as_str(), f.is_default))
        .collect();
    assert_eq!(
        ids,
        [
            ("cf-default", true),
            ("cf-colleagues", false),
            ("cf-family", false)
        ]
    );
}

#[tokio::test]
async fn listed_folder_can_be_the_default_one() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1.0/me/contactFolders"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "value": [
                { "id": "cf-root", "displayName": "Kontakte", "parentFolderId": "cf-top" },
                { "id": "cf-sub", "displayName": "Verein", "parentFolderId": "cf-root" }
            ]
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1.0/me/contacts"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "value": [{ "id": "ct-1", "parentFolderId": "cf-root" }]
        })))
        .mount(&server)
        .await;

    let folders = client(&server, &["t"]).contact_folders().await.unwrap();

    let ids: Vec<_> = folders
        .iter()
        .map(|f| (f.id.as_str(), f.is_default))
        .collect();
    assert_eq!(ids, [("cf-root", true), ("cf-sub", false)]);
}

#[tokio::test]
async fn no_contacts_and_no_folders_means_no_default_folder() {
    let server = MockServer::start().await;
    for p in ["/v1.0/me/contactFolders", "/v1.0/me/contacts"] {
        Mock::given(method("GET"))
            .and(path(p))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(serde_json::json!({ "value": [] })),
            )
            .mount(&server)
            .await;
    }

    assert!(
        client(&server, &["t"])
            .contact_folders()
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn expired_contacts_delta_link_means_reset() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1.0/me/contactFolders/cf-default/contacts/delta"))
        .respond_with(ResponseTemplate::new(410).set_body_json(serde_json::json!({
            "error": { "code": "SyncStateNotFound", "message": "The sync state is invalid." }
        })))
        .mount(&server)
        .await;
    let link = format!(
        "{}/v1.0/me/contactFolders/cf-default/contacts/delta?$deltatoken=old",
        server.uri()
    );

    let err = client(&server, &["t"])
        .contacts_delta("cf-default", Some(&link))
        .await
        .unwrap_err();

    assert!(matches!(err, ProviderError::Reset));
}

#[tokio::test]
async fn creates_contact_with_marker_in_folder_or_default_folder() {
    let server = MockServer::start().await;
    let expected = serde_json::json!({
        "displayName": "Lena Koch",
        "surname": "Koch",
        "singleValueExtendedProperties": [marker_json("op-1")]
    });
    for route in [
        "/v1.0/me/contactFolders/cf-family/contacts",
        "/v1.0/me/contacts",
    ] {
        Mock::given(method("POST"))
            .and(path(route))
            .and(body_json(expected.clone()))
            .respond_with(ResponseTemplate::new(201).set_body_json(serde_json::json!({
                "id": "ct-new",
                "parentFolderId": "cf-real",
                "displayName": "Lena Koch",
                "surname": "Koch"
            })))
            .expect(1)
            .mount(&server)
            .await;
    }
    let fields = crate::model::ContactFields {
        display_name: Some("Lena Koch".into()),
        surname: Some("Koch".into()),
        ..Default::default()
    };
    let graph = client(&server, &["t"]);
    let in_folder = graph
        .create_contact(Some("cf-family"), &fields, "op-1")
        .await
        .unwrap();
    assert_eq!(in_folder.id, "ct-new");
    assert_eq!(in_folder.folder_id, "cf-real");
    let in_default = graph.create_contact(None, &fields, "op-1").await.unwrap();
    assert_eq!(in_default.surname.as_deref(), Some("Koch"));
}

#[tokio::test]
async fn finds_contact_by_marker_in_default_folder() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1.0/me/contacts"))
        .and(query_param(
            "$filter",
            format!(
                "singleValueExtendedProperties/Any(ep: ep/id eq '{MARKER_PROPERTY}' and ep/value eq 'op-1')"
            ),
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "value": [{ "id": "ct-new", "parentFolderId": "cf-default", "displayName": "Lena Koch" }]
        })))
        .mount(&server)
        .await;
    let found = client(&server, &["t"])
        .find_contact_by_marker(None, "op-1")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(found.id, "ct-new");
    assert_eq!(found.folder_id, "cf-default");
}

#[tokio::test]
async fn updates_deletes_and_reads_contacts_and_tolerates_missing_ones() {
    let server = MockServer::start().await;
    Mock::given(method("PATCH"))
        .and(path("/v1.0/me/contacts/ct-1"))
        .and(body_json(serde_json::json!({ "jobTitle": null })))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "id": "ct-1", "parentFolderId": "cf-default", "jobTitle": null
        })))
        .expect(1)
        .mount(&server)
        .await;
    for verb in ["PATCH", "DELETE", "GET"] {
        Mock::given(method(verb))
            .and(path("/v1.0/me/contacts/gone"))
            .respond_with(not_found())
            .mount(&server)
            .await;
    }
    Mock::given(method("DELETE"))
        .and(path("/v1.0/me/contacts/ct-1"))
        .respond_with(ResponseTemplate::new(204))
        .expect(1)
        .mount(&server)
        .await;
    let graph = client(&server, &["t"]);
    let cleared = crate::model::ContactFields {
        job_title: Some(String::new()),
        ..Default::default()
    };
    let updated = graph
        .update_contact("ct-1", &cleared)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(updated.job_title.as_deref(), Some(""));
    assert_eq!(updated.folder_id, "cf-default");
    assert!(
        graph
            .update_contact("gone", &cleared)
            .await
            .unwrap()
            .is_none()
    );
    graph.delete_contact("ct-1").await.unwrap();
    graph.delete_contact("gone").await.unwrap();
    assert!(graph.get_contact("gone").await.unwrap().is_none());
}

#[tokio::test]
async fn lists_attachments_from_all_pages() {
    let server = MockServer::start().await;
    let page = |id: &str| {
        serde_json::json!({
            "@odata.type": "#microsoft.graph.fileAttachment",
            "id": id, "name": format!("{id}.pdf"), "contentType": "application/pdf",
            "size": 10, "isInline": false
        })
    };
    Mock::given(method("GET"))
        .and(path("/v1.0/me/messages/msg-1/attachments"))
        .and(query_param("$skip", "50"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({ "value": [page("a-2")] })),
        )
        .with_priority(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1.0/me/messages/msg-1/attachments"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "value": [page("a-1")],
            "@odata.nextLink": format!("{}/v1.0/me/messages/msg-1/attachments?$skip=50", server.uri()),
        })))
        .mount(&server)
        .await;

    let list = client(&server, &["t"])
        .list_attachments("msg-1")
        .await
        .unwrap()
        .unwrap();
    let ids: Vec<_> = list.iter().map(|a| a.id.as_str()).collect();
    assert_eq!(ids, ["a-1", "a-2"]);
}

/// Die Frist des Clients gilt für gewöhnliche Aufrufe, nicht für Dateien.
#[tokio::test]
async fn slow_download_outlives_the_request_timeout() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_bytes(b"%PDF".to_vec())
                .set_delay(Duration::from_millis(600)),
        )
        .mount(&server)
        .await;
    let http = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_millis(200))
        .build()
        .unwrap();
    let base = Url::parse(&format!("{}/v1.0/", server.uri())).unwrap();
    let graph = GraphClient::new(http, base, Tokens::new(&["t"]));

    assert_eq!(
        graph.attachment_content("msg-1", "a-1").await.unwrap(),
        Some(b"%PDF".to_vec())
    );
    assert!(matches!(
        graph.get_message("msg-1").await,
        Err(ProviderError::Network(_))
    ));
}

#[tokio::test]
async fn asks_for_schedules_in_groups_of_twenty() {
    let server = MockServer::start().await;
    let addresses: Vec<String> = (0..21).map(|i| format!("p{i}@example.org")).collect();
    let body = |some: &[String]| {
        serde_json::json!({
            "schedules": some,
            "startTime": { "dateTime": "2027-04-05T00:00:00", "timeZone": "UTC" },
            "endTime": { "dateTime": "2027-04-06T00:00:00", "timeZone": "UTC" },
            "availabilityViewInterval": 15,
        })
    };
    for some in addresses.chunks(20) {
        Mock::given(method("POST"))
            .and(path("/v1.0/me/calendar/getSchedule"))
            .and(headers(
                "prefer",
                vec![r#"IdType="ImmutableId""#, r#"outlook.timezone="UTC""#],
            ))
            .and(body_json(body(some)))
            .respond_with(fixture(&server, "schedules"))
            .expect(1)
            .mount(&server)
            .await;
    }
    let window = TimeWindow {
        start: "2027-04-05T00:00:00Z".into(),
        end: "2027-04-06T00:00:00Z".into(),
    };
    let found = client(&server, &["t-1"])
        .schedules(&addresses, &window)
        .await
        .unwrap();
    assert_eq!(found.len(), 8);
}

#[tokio::test]
async fn private_accounts_do_not_offer_schedules() {
    let window = TimeWindow {
        start: "2027-04-05T00:00:00Z".into(),
        end: "2027-04-06T00:00:00Z".into(),
    };
    for (status, unsupported) in [(400, true), (403, true), (404, true), (500, false)] {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/v1.0/me/calendar/getSchedule"))
            .respond_with(ResponseTemplate::new(status))
            .mount(&server)
            .await;
        let error = client(&server, &["t-1"])
            .schedules(&["p1@example.org".into()], &window)
            .await
            .unwrap_err();
        assert_eq!(
            matches!(error, ProviderError::Unsupported),
            unsupported,
            "{status}: {error:?}"
        );
    }
}

#[tokio::test]
async fn shared_mailbox_sends_under_its_own_name() {
    let server = MockServer::start().await;
    let content = DraftContent {
        subject: "Angebot".into(),
        to: vec![],
        cc: vec![],
        bcc: vec![],
        body_html: String::new(),
    };
    let mut payload = json::draft_payload(&content, &marker_json("out-1"));
    payload["from"] = json!({ "emailAddress": { "address": "info@example.org" } });
    Mock::given(method("PATCH"))
        .and(path("/v1.0/users/info@example.org/messages/draft-1"))
        .and(body_json(payload))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "id": "draft-1" })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1.0/users/info@example.org/messages/draft-1/send"))
        .respond_with(ResponseTemplate::new(403).set_body_json(json!({
            "error": { "code": "ErrorSendAsDenied", "message": "nicht erlaubt" }
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1.0/users/info@example.org/mailFolders/inbox"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "id": "inbox" })))
        .mount(&server)
        .await;

    let graph = client(&server, &["t"]).for_mailbox("info@example.org");
    assert!(
        graph
            .update_draft("draft-1", &content, "out-1")
            .await
            .unwrap()
    );
    let error = graph.send_draft("draft-1").await.unwrap_err();
    assert!(matches!(error, ProviderError::SendAsDenied), "{error}");
}

#[tokio::test]
async fn missing_mail_and_missing_mailbox_are_told_apart() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1.0/users/offen@example.org/mailFolders/inbox"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "id": "inbox" })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1.0/users/gedrosselt@example.org/mailFolders/inbox"))
        .respond_with(ResponseTemplate::new(429))
        .mount(&server)
        .await;
    // Alles andere, auch der Posteingang von `zu@…`, ist „nicht gefunden“.
    let body = async |address: &str| {
        let graph = client(&server, &["t"]).for_mailbox(address);
        graph.message_body("weg").await
    };
    assert!(matches!(body("offen@example.org").await, Ok(None)));
    let closed = body("zu@example.org").await;
    assert!(matches!(closed, Err(ProviderError::NoAccess)));
    let unsure = body("gedrosselt@example.org").await;
    assert!(matches!(unsure, Err(ProviderError::Throttled { .. })));
}
