use std::collections::HashSet;
use std::time::Duration;

use super::*;
use crate::graph::scripted::{ScriptedProvider, Step};

const ACCOUNT: &str = "acc-1";

const FOLDERS_INITIAL: &str = include_str!("../../fixtures/graph/folders_initial.json");
const FOLDERS_DELTA_1: &str = include_str!("../../fixtures/graph/folders_delta_1.json");
const INBOX_INITIAL_1: &str = include_str!("../../fixtures/graph/inbox_initial_1.json");
const INBOX_INITIAL_2: &str = include_str!("../../fixtures/graph/inbox_initial_2.json");
const INBOX_DELTA_1: &str = include_str!("../../fixtures/graph/inbox_delta_1.json");
const INBOX_RESYNC: &str = include_str!("../../fixtures/graph/inbox_resync.json");
const INBOX_MSG4_REMOVED: &str = include_str!("../../fixtures/graph/inbox_delta_msg4_removed.json");
const ARCHIVE_MSG4: &str = include_str!("../../fixtures/graph/archive_initial_msg4.json");

const INBOX_PAGE_2_LINK: &str =
    "https://graph.microsoft.com/v1.0/me/mailFolders('inbox')/messages/delta?$skiptoken=inbox-p2";
const INBOX_DELTA_LINK_1: &str =
    "https://graph.microsoft.com/v1.0/me/mailFolders('inbox')/messages/delta?$deltatoken=inbox-1";

async fn setup() -> Db {
    let db = db::open_in_memory().await;
    db::upsert_account(
        &db,
        ACCOUNT,
        "alex.neumann@example.org",
        Some("Alex Neumann"),
    )
    .await
    .unwrap();
    db
}

async fn message_ids(db: &Db, folder_id: &str) -> Vec<String> {
    let mut ids: Vec<String> = db::list_messages(db, ACCOUNT, folder_id, 100)
        .await
        .unwrap()
        .into_iter()
        .map(|m| m.id)
        .collect();
    ids.sort();
    ids
}

async fn message(db: &Db, folder_id: &str, id: &str) -> Message {
    db::list_messages(db, ACCOUNT, folder_id, 100)
        .await
        .unwrap()
        .into_iter()
        .find(|m| m.id == id)
        .unwrap_or_else(|| panic!("{id} nicht in {folder_id}"))
}

/// Posteingang mit msg-1, msg-2, msg-3 und gespeichertem Delta-Link `inbox-1`.
async fn synced_inbox(db: &Db, provider: &ScriptedProvider) {
    provider.messages(
        "inbox",
        [Step::Page(INBOX_INITIAL_1), Step::Page(INBOX_INITIAL_2)],
    );
    sync_messages(db, provider, ACCOUNT, "inbox").await.unwrap();
}

#[tokio::test]
async fn initial_folder_sync_stores_folders_and_delta_link() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    provider.folders([Step::Page(FOLDERS_INITIAL)]);

    let report = sync_mail_folders(&db, &provider, ACCOUNT).await.unwrap();

    assert_eq!(
        report,
        SyncReport {
            upserted: 5,
            removed: 0,
            full: true,
            partial: false,
        }
    );
    let folders = db::list_folders(&db, ACCOUNT).await.unwrap();
    assert_eq!(folders.len(), 5);
    let projects = folders.iter().find(|f| f.id == "archive-projects").unwrap();
    assert_eq!(projects.parent_id.as_deref(), Some("archive"));
    assert_eq!(
        db::delta_link(&db, ACCOUNT, db::MAIL_FOLDERS_RESOURCE)
            .await
            .unwrap()
            .as_deref(),
        Some("https://graph.microsoft.com/v1.0/me/mailFolders/delta?$deltatoken=folders-1")
    );
}

#[tokio::test]
async fn folder_delta_keeps_unsent_fields_and_removes_folder_with_messages() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    provider.folders([Step::Page(FOLDERS_INITIAL), Step::Page(FOLDERS_DELTA_1)]);
    provider.messages("archive-projects", [Step::Page(ARCHIVE_MSG4)]);
    sync_mail_folders(&db, &provider, ACCOUNT).await.unwrap();
    sync_messages(&db, &provider, ACCOUNT, "archive-projects")
        .await
        .unwrap();

    let report = sync_mail_folders(&db, &provider, ACCOUNT).await.unwrap();

    assert_eq!(
        report,
        SyncReport {
            upserted: 1,
            removed: 1,
            full: false,
            partial: false,
        }
    );
    let folders = db::list_folders(&db, ACCOUNT).await.unwrap();
    let inbox = folders.iter().find(|f| f.id == "inbox").unwrap();
    assert_eq!(inbox.unread_count, Some(1));
    assert_eq!(
        inbox.display_name.as_deref(),
        Some("Posteingang"),
        "Name bleibt erhalten"
    );
    assert!(folders.iter().all(|f| f.id != "archive-projects"));
    assert!(
        message_ids(&db, "archive-projects").await.is_empty(),
        "Mails des Ordners gelöscht"
    );
    assert_eq!(
        db::delta_link(&db, ACCOUNT, &db::messages_resource("archive-projects"))
            .await
            .unwrap(),
        None,
        "Sync-Stand des Ordners gelöscht"
    );
}

#[tokio::test]
async fn message_sync_follows_pages_then_reuses_delta_link() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    synced_inbox(&db, &provider).await;
    assert_eq!(message_ids(&db, "inbox").await, ["msg-1", "msg-2", "msg-3"]);

    provider.messages("inbox", [Step::Page(INBOX_DELTA_1)]);
    let report = sync_messages(&db, &provider, ACCOUNT, "inbox")
        .await
        .unwrap();

    assert_eq!(
        report,
        SyncReport {
            upserted: 2,
            removed: 1,
            full: false,
            partial: false,
        }
    );
    assert_eq!(
        provider.cursors("messages:inbox"),
        [
            None,
            Some(INBOX_PAGE_2_LINK.to_owned()),
            Some(INBOX_DELTA_LINK_1.to_owned())
        ]
    );
    assert_eq!(message_ids(&db, "inbox").await, ["msg-1", "msg-3", "msg-4"]);

    let msg1 = message(&db, "inbox", "msg-1").await;
    assert_eq!(msg1.is_read, Some(true));
    assert_eq!(
        msg1.subject.as_deref(),
        Some("Abstimmung Projektplan Q1"),
        "Betreff bleibt erhalten"
    );
    assert_eq!(msg1.has_attachments, Some(true));
    assert_eq!(msg1.to_recipients.as_ref().map(Vec::len), Some(1));
}

#[tokio::test]
async fn processing_the_same_changes_twice_changes_nothing() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    synced_inbox(&db, &provider).await;
    let before = db::list_messages(&db, ACCOUNT, "inbox", 100).await.unwrap();

    // Server liefert eine schon verarbeitete Seite erneut.
    provider.messages("inbox", [Step::Page(INBOX_INITIAL_2)]);
    sync_messages(&db, &provider, ACCOUNT, "inbox")
        .await
        .unwrap();

    assert_eq!(
        db::list_messages(&db, ACCOUNT, "inbox", 100).await.unwrap(),
        before
    );
}

#[tokio::test]
async fn reset_triggers_full_resync_and_drops_stale_messages() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    synced_inbox(&db, &provider).await;

    provider.messages(
        "inbox",
        [Step::Fail(ProviderError::Reset), Step::Page(INBOX_RESYNC)],
    );
    let report = sync_messages(&db, &provider, ACCOUNT, "inbox")
        .await
        .unwrap();

    assert_eq!(
        report,
        SyncReport {
            upserted: 2,
            removed: 2,
            full: true,
            partial: false,
        }
    );
    assert_eq!(
        provider.cursors("messages:inbox")[2..],
        [Some(INBOX_DELTA_LINK_1.to_owned()), None]
    );
    assert_eq!(message_ids(&db, "inbox").await, ["msg-1", "msg-4"]);
    assert_eq!(
        db::delta_link(&db, ACCOUNT, "messages:inbox")
            .await
            .unwrap()
            .as_deref(),
        Some(
            "https://graph.microsoft.com/v1.0/me/mailFolders('inbox')/messages/delta?$deltatoken=inbox-3"
        )
    );
}

#[tokio::test]
async fn throttling_waits_for_retry_after() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    provider.folders([
        Step::Fail(ProviderError::Throttled {
            retry_after: Duration::from_millis(50),
        }),
        Step::Page(FOLDERS_INITIAL),
    ]);

    let started = std::time::Instant::now();
    sync_mail_folders(&db, &provider, ACCOUNT).await.unwrap();

    assert!(started.elapsed() >= Duration::from_millis(50));
    assert_eq!(
        provider.cursors("mail_folders"),
        [None, None],
        "gleiche Anfrage wiederholt"
    );
}

#[tokio::test]
async fn throttling_gives_up_after_max_retries() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    provider.folders((0..=MAX_THROTTLE_RETRIES).map(|_| {
        Step::Fail(ProviderError::Throttled {
            retry_after: Duration::from_millis(1),
        })
    }));

    let err = sync_mail_folders(&db, &provider, ACCOUNT)
        .await
        .unwrap_err();

    assert!(matches!(
        err,
        SyncError::Provider(ProviderError::Throttled { .. })
    ));
    assert_eq!(
        db::delta_link(&db, ACCOUNT, db::MAIL_FOLDERS_RESOURCE)
            .await
            .unwrap(),
        None
    );
}

#[tokio::test]
async fn late_removal_from_old_folder_keeps_moved_message() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    synced_inbox(&db, &provider).await;
    provider.messages("inbox", [Step::Page(INBOX_DELTA_1)]);
    sync_messages(&db, &provider, ACCOUNT, "inbox")
        .await
        .unwrap();

    // msg-4 wurde ins Archiv verschoben; das Archiv wird zuerst abgeglichen.
    provider.messages("archive", [Step::Page(ARCHIVE_MSG4)]);
    sync_messages(&db, &provider, ACCOUNT, "archive")
        .await
        .unwrap();
    provider.messages("inbox", [Step::Page(INBOX_MSG4_REMOVED)]);
    sync_messages(&db, &provider, ACCOUNT, "inbox")
        .await
        .unwrap();

    assert_eq!(message_ids(&db, "archive").await, ["msg-4"]);
    assert_eq!(message_ids(&db, "inbox").await, ["msg-1", "msg-3"]);
}

#[tokio::test]
async fn failed_run_keeps_previous_delta_link() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    synced_inbox(&db, &provider).await;

    provider.messages(
        "inbox",
        [Step::Fail(ProviderError::Broken(
            "InternalServerError".into(),
        ))],
    );
    assert!(
        sync_messages(&db, &provider, ACCOUNT, "inbox")
            .await
            .is_err()
    );

    assert_eq!(
        db::delta_link(&db, ACCOUNT, "messages:inbox")
            .await
            .unwrap()
            .as_deref(),
        Some(INBOX_DELTA_LINK_1)
    );
}

async fn roles(db: &Db) -> Vec<(String, String)> {
    db::list_folder_entries(db, ACCOUNT)
        .await
        .unwrap()
        .into_iter()
        .filter_map(|e| e.well_known_name.map(|role| (role, e.folder.id)))
        .collect()
}

#[tokio::test]
async fn folder_roles_follow_the_server() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    provider.folders([Step::Page(FOLDERS_INITIAL)]);
    sync_mail_folders(&db, &provider, ACCOUNT).await.unwrap();
    provider
        .role("inbox", "inbox")
        .role("sentitems", "sent")
        .role("archive", "archive")
        .role("junkemail", "noch-nicht-abgeglichen");

    sync_folder_roles(&db, &provider, ACCOUNT).await.unwrap();

    let mut found = roles(&db).await;
    found.sort();
    assert_eq!(
        found,
        [
            ("archive".into(), "archive".into()),
            ("inbox".into(), "inbox".into()),
            ("sentitems".into(), "sent".into()),
        ]
    );

    // Das Archiv verschwindet, der Posteingang bleibt.
    let provider = ScriptedProvider::default();
    provider.role("inbox", "inbox").role("sentitems", "sent");
    sync_folder_roles(&db, &provider, ACCOUNT).await.unwrap();
    let mut found = roles(&db).await;
    found.sort();
    assert_eq!(
        found,
        [
            ("inbox".into(), "inbox".into()),
            ("sentitems".into(), "sent".into()),
        ]
    );
}

// ---------- Mailtexte ----------

const BODY_MSG1_HTML: &str = include_str!("../../fixtures/graph/body_msg1_html.json");
const BODY_MSG3_TEXT: &str = include_str!("../../fixtures/graph/body_msg3_text.json");

#[tokio::test]
async fn body_is_fetched_once_and_then_read_locally() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    synced_inbox(&db, &provider).await;
    provider.body("msg-1", [Step::Page(BODY_MSG1_HTML)]);

    let first = message_body(&db, &provider, ACCOUNT, "msg-1")
        .await
        .unwrap()
        .expect("Text");
    let second = message_body(&db, &provider, ACCOUNT, "msg-1")
        .await
        .unwrap()
        .expect("Text");

    assert_eq!(first, second);
    assert_eq!(first.content_type, crate::model::BodyType::Html);
    assert_eq!(provider.cursors("body:msg-1").len(), 1, "nur einmal geholt");
}

#[tokio::test]
async fn body_of_message_gone_at_provider_removes_it_locally() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    synced_inbox(&db, &provider).await;

    let body = message_body(&db, &provider, ACCOUNT, "msg-2")
        .await
        .unwrap();

    assert_eq!(body, None);
    assert_eq!(message_ids(&db, "inbox").await, ["msg-1", "msg-3"]);
}

#[tokio::test]
async fn body_request_waits_when_throttled() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    synced_inbox(&db, &provider).await;
    provider.body(
        "msg-3",
        [
            Step::Fail(ProviderError::Throttled {
                retry_after: Duration::from_millis(1),
            }),
            Step::Page(BODY_MSG3_TEXT),
        ],
    );

    let body = message_body(&db, &provider, ACCOUNT, "msg-3")
        .await
        .unwrap();

    assert_eq!(
        body.map(|b| b.content_type),
        Some(crate::model::BodyType::Text)
    );
}

async fn prefetch(
    db: &Db,
    provider: &ScriptedProvider,
    limit: i64,
    reach: Reach,
    unreadable: &mut HashSet<String>,
) -> Result<usize, SyncError> {
    prefetch_bodies(db, provider, ACCOUNT, "inbox", limit, reach, unreadable).await
}

#[tokio::test]
async fn prefetch_can_stop_at_the_newest_bodies() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    synced_inbox(&db, &provider).await;
    provider
        .body("msg-1", [Step::Page(BODY_MSG1_HTML)])
        .body("msg-3", [Step::Page(BODY_MSG3_TEXT)]);
    message_body(&db, &provider, ACCOUNT, "msg-3")
        .await
        .unwrap();

    // Neben msg-3 ist msg-1 die neueste; auch beim zweiten Mal kommt nichts Älteres dazu.
    for expected in [1, 0] {
        let stored = prefetch(&db, &provider, 2, Reach::Newest, &mut HashSet::new()).await;
        assert_eq!(stored.unwrap(), expected);
    }
    assert!(
        db::message_body(&db, ACCOUNT, "msg-1")
            .await
            .unwrap()
            .is_some()
    );
    assert!(
        provider.cursors("body:msg-2").is_empty(),
        "nur die neuesten"
    );
    assert_eq!(
        provider.cursors("body:msg-3").len(),
        1,
        "nicht erneut geholt"
    );
}

#[tokio::test]
async fn prefetch_goes_on_with_older_bodies_until_none_is_missing() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    synced_inbox(&db, &provider).await;
    let newest_first = ["msg-3", "msg-1", "msg-2"];
    for id in newest_first {
        provider.body(id, [Step::Page(BODY_MSG3_TEXT)]);
    }
    let mut unreadable = HashSet::new();
    let asked = |id: &str| provider.cursors(&format!("body:{id}")).len();

    for (at, id) in newest_first.into_iter().enumerate() {
        let stored = prefetch(&db, &provider, 1, Reach::All, &mut unreadable).await;
        assert_eq!(stored.unwrap(), 1);
        assert_eq!(asked(id), 1);
        assert!(newest_first[at + 1..].iter().all(|id| asked(id) == 0));
    }
    let stored = prefetch(&db, &provider, 1, Reach::All, &mut unreadable).await;
    assert_eq!(stored.unwrap(), 0);
    assert!(newest_first.iter().all(|id| asked(id) == 1));
}

/// Scheitert der Anbieter immer an derselben Mail, kommen die älteren trotzdem.
#[tokio::test]
async fn prefetch_leaves_out_what_failed_before() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    synced_inbox(&db, &provider).await;
    provider
        .body(
            "msg-3",
            [Step::Fail(ProviderError::Broken("HTTP 500".into()))],
        )
        .body("msg-1", [Step::Page("kein JSON")])
        .body("msg-2", [Step::Page(BODY_MSG3_TEXT)]);
    let mut unreadable = HashSet::new();
    // Der Anbieter scheiterte: Vielleicht liegt es doch nicht an der Mail.
    let result = prefetch(&db, &provider, 1, Reach::All, &mut unreadable).await;
    assert!(result.is_err());
    // Diese ließ sich nur nicht lesen.
    let result = prefetch(&db, &provider, 1, Reach::All, &mut unreadable).await;
    assert_eq!(result.unwrap(), 0);
    let result = prefetch(&db, &provider, 1, Reach::All, &mut unreadable).await;
    assert_eq!(result.unwrap(), 1);
    for id in ["msg-1", "msg-2", "msg-3"] {
        assert_eq!(provider.cursors(&format!("body:{id}")).len(), 1, "{id}");
    }
}

#[tokio::test]
async fn prefetch_stops_at_first_error() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    synced_inbox(&db, &provider).await;
    // msg-3 ist die neueste Mail und kommt zuerst dran.
    provider.body(
        "msg-3",
        [Step::Fail(ProviderError::Network("offline".into()))],
    );

    let mut unreadable = HashSet::new();
    let result = prefetch(&db, &provider, 10, Reach::All, &mut unreadable).await;

    assert!(matches!(
        result,
        Err(SyncError::Provider(ProviderError::Network(_)))
    ));
    assert!(provider.cursors("body:msg-1").is_empty());
    assert!(unreadable.is_empty(), "mit Verbindung kommt sie noch");
}

#[tokio::test]
async fn body_goes_with_its_message() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    synced_inbox(&db, &provider).await;
    provider.body("msg-1", [Step::Page(BODY_MSG1_HTML)]);
    message_body(&db, &provider, ACCOUNT, "msg-1")
        .await
        .unwrap();

    db::delete_message(&db, ACCOUNT, "msg-1").await.unwrap();

    let leftover: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM message_body")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(leftover, 0);
}

#[tokio::test]
async fn change_to_a_draft_discards_its_stored_body() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    synced_inbox(&db, &provider).await;
    provider.body("msg-1", [Step::Page(BODY_MSG1_HTML)]);
    provider.body("msg-3", [Step::Page(BODY_MSG3_TEXT)]);
    message_body(&db, &provider, ACCOUNT, "msg-1")
        .await
        .unwrap();
    message_body(&db, &provider, ACCOUNT, "msg-3")
        .await
        .unwrap();

    let mut conn = db.acquire().await.unwrap();
    let draft = Message {
        id: "msg-1".into(),
        folder_id: "inbox".into(),
        is_draft: Some(true),
        ..Message::default()
    };
    db::upsert_message(&mut conn, ACCOUNT, &draft)
        .await
        .unwrap();
    let read = Message {
        id: "msg-3".into(),
        folder_id: "inbox".into(),
        is_read: Some(true),
        ..Message::default()
    };
    db::upsert_message(&mut conn, ACCOUNT, &read).await.unwrap();
    drop(conn);

    assert_eq!(db::message_body(&db, ACCOUNT, "msg-1").await.unwrap(), None);
    assert!(
        db::message_body(&db, ACCOUNT, "msg-3")
            .await
            .unwrap()
            .is_some()
    );
}

#[tokio::test]
async fn only_incremental_runs_report_new_messages() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    provider.messages(
        "inbox",
        [
            Step::Page(INBOX_INITIAL_1),
            Step::Page(INBOX_INITIAL_2),
            Step::Page(INBOX_DELTA_1),
            Step::Page(INBOX_DELTA_1),
            Step::Fail(ProviderError::Reset),
            Step::Page(INBOX_RESYNC),
        ],
    );

    // Erster Lauf: alles ist neu angelegt, aber nichts davon eine neue Mail.
    let (report, inserted) = sync_messages_tracking_new(&db, &provider, ACCOUNT, "inbox")
        .await
        .unwrap();
    assert!(report.full);
    assert!(inserted.is_empty());

    // Delta: msg-1 geändert, msg-2 entfernt, msg-4 neu.
    let (report, inserted) = sync_messages_tracking_new(&db, &provider, ACCOUNT, "inbox")
        .await
        .unwrap();
    assert!(!report.full);
    assert_eq!(inserted, ["msg-4"]);

    // Dasselbe noch einmal: Nichts ist mehr neu.
    let (_, inserted) = sync_messages_tracking_new(&db, &provider, ACCOUNT, "inbox")
        .await
        .unwrap();
    assert!(inserted.is_empty());

    // Neuabgleich nach `410`: wieder keine neuen Mails.
    let (report, inserted) = sync_messages_tracking_new(&db, &provider, ACCOUNT, "inbox")
        .await
        .unwrap();
    assert!(report.full);
    assert!(inserted.is_empty());
}

#[tokio::test]
async fn unread_messages_in_folder_skips_read_moved_and_unknown() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    synced_inbox(&db, &provider).await;

    let ids: Vec<String> = ["msg-1", "msg-2", "msg-3", "msg-9"]
        .map(String::from)
        .to_vec();
    let unread = db::unread_messages_in_folder(&db, ACCOUNT, "inbox", &ids)
        .await
        .unwrap();
    let mut found: Vec<&str> = unread.iter().map(|m| m.id.as_str()).collect();
    found.sort();
    // msg-2 ist gelesen, msg-9 gibt es nicht.
    assert_eq!(found, ["msg-1", "msg-3"]);
    assert!(
        unread
            .windows(2)
            .all(|w| w[0].received_at >= w[1].received_at),
        "neueste zuerst"
    );
    assert!(
        db::unread_messages_in_folder(&db, ACCOUNT, "archive", &ids)
            .await
            .unwrap()
            .is_empty()
    );
}
