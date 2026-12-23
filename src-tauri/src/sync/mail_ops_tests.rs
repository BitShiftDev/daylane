//! Mail-Aktionen über die allgemeine Outbox gegen das nachgebaute Postfach
//! des `ScriptedProvider`: lokal zuerst, Ersetzen statt Ergänzen, Abgleich
//! während einer Änderung, neue IDs beim Verschieben, offline, Ablehnung
//! und Verwerfen.

use super::*;
use crate::db::PendingStatus;
use crate::graph::scripted::{Fault, ScriptedProvider, Step};
use crate::model::{MailAction, MailOp, PendingChange};
use crate::sync::mail_ops::{ActionError, affected_messages, apply, discard, queue_action};

const ACCOUNT: &str = "acc-1";

/// Ordner `inbox`, `sent`, `trash`, `archive` (mit Rollen) und `f-projekte`.
/// Mails:
/// - Konversation c1: `a1` (Posteingang, gelesen), `a2` (Gesendet),
///   `a3` (Posteingang, ungelesen)
/// - `b1` (Posteingang, ungelesen, ohne Konversation)
async fn setup() -> (Db, ScriptedProvider) {
    let db = db::open_in_memory().await;
    db::upsert_account(&db, ACCOUNT, "alex@example.org", None)
        .await
        .unwrap();
    let mut conn = db.acquire().await.unwrap();
    for (id, total, unread) in [
        ("inbox", 3, 2),
        ("sent", 1, 0),
        ("trash", 0, 0),
        ("archive", 0, 0),
        ("f-projekte", 0, 0),
    ] {
        let folder = MailFolder {
            id: id.into(),
            display_name: Some(id.into()),
            total_count: Some(total),
            unread_count: Some(unread),
            ..MailFolder::default()
        };
        db::upsert_folder(&mut conn, ACCOUNT, &folder)
            .await
            .unwrap();
    }
    drop(conn);
    for (role, id) in [
        ("inbox", "inbox"),
        ("sentitems", "sent"),
        ("deleteditems", "trash"),
        ("archive", "archive"),
    ] {
        db::set_well_known_folder(&db, ACCOUNT, role, id)
            .await
            .unwrap();
    }
    let provider = ScriptedProvider::default();
    let mut conn = db.acquire().await.unwrap();
    for (id, folder, conv, at, read) in [
        ("a1", "inbox", Some("c1"), "2026-12-01T08:00:00Z", true),
        ("a2", "sent", Some("c1"), "2026-12-01T09:00:00Z", true),
        ("a3", "inbox", Some("c1"), "2026-12-02T08:00:00Z", false),
        ("b1", "inbox", None, "2026-12-03T08:00:00Z", false),
    ] {
        let message = Message {
            id: id.into(),
            folder_id: folder.into(),
            conversation_id: conv.map(Into::into),
            subject: Some(format!("Betreff {id}")),
            received_at: Some(at.into()),
            is_read: Some(read),
            flag_status: Some("notFlagged".into()),
            ..Message::default()
        };
        db::upsert_message(&mut conn, ACCOUNT, &message)
            .await
            .unwrap();
        provider.put_message(message);
    }
    drop(conn);
    (db, provider)
}

/// Löst eine Aktion aus wie das Kommando `apply_mail_action`.
async fn act(
    db: &Db,
    folder: &str,
    ids: &[&str],
    whole: bool,
    action: MailAction,
) -> Result<usize, ActionError> {
    let ids: Vec<String> = ids.iter().map(|&id| id.to_owned()).collect();
    let messages = affected_messages(db, ACCOUNT, folder, &ids, whole, &action)
        .await
        .unwrap();
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1);
    queue_action(db, ACCOUNT, &messages, &action, || {
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        format!("op-{n}")
    })
    .await
}

async fn local(db: &Db, id: &str) -> Option<Message> {
    db::get_message(db, ACCOUNT, id).await.unwrap()
}

async fn ops(db: &Db) -> Vec<db::PendingOp> {
    db::list_pending_ops(db, ACCOUNT).await.unwrap()
}

async fn counts(db: &Db, folder: &str) -> (Option<i64>, Option<i64>) {
    let folders = db::list_folders(db, ACCOUNT).await.unwrap();
    let f = folders.into_iter().find(|f| f.id == folder).unwrap();
    (f.total_count, f.unread_count)
}

fn moved_to(folder: &str) -> PendingChange {
    PendingChange::Mail(MailOp::Move {
        destination_id: folder.into(),
    })
}

#[tokio::test]
async fn marking_read_is_local_first_then_reaches_provider() {
    let (db, provider) = setup().await;

    assert_eq!(
        act(&db, "inbox", &["b1"], false, MailAction::MarkRead)
            .await
            .unwrap(),
        1
    );

    assert_eq!(local(&db, "b1").await.unwrap().is_read, Some(true));
    assert_eq!(counts(&db, "inbox").await, (Some(3), Some(1)));
    let waiting = ops(&db).await;
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0].label, "Betreff b1");
    assert_eq!(provider.remote_message("b1").unwrap().is_read, Some(false));

    let report = process_pending_ops(&db, &provider, ACCOUNT).await.unwrap();

    assert_eq!(report.done, 1);
    assert!(report.mail_changed && !report.events_changed);
    assert!(report.calendars.is_empty());
    assert!(ops(&db).await.is_empty());
    assert_eq!(provider.remote_message("b1").unwrap().is_read, Some(true));
    assert_eq!(local(&db, "b1").await.unwrap().is_read, Some(true));
}

#[tokio::test]
async fn toggling_before_sending_replaces_the_change() {
    let (db, provider) = setup().await;

    act(&db, "inbox", &["b1"], false, MailAction::MarkRead)
        .await
        .unwrap();
    act(&db, "inbox", &["b1"], false, MailAction::MarkUnread)
        .await
        .unwrap();
    act(&db, "inbox", &["b1"], false, MailAction::Flag)
        .await
        .unwrap();
    // Schon im gewünschten Zustand: keine Änderung.
    assert_eq!(
        act(&db, "inbox", &["b1"], false, MailAction::Flag)
            .await
            .unwrap(),
        0
    );

    let waiting = ops(&db).await;
    assert_eq!(
        waiting.iter().map(|o| o.op.clone()).collect::<Vec<_>>(),
        [
            PendingChange::Mail(MailOp::SetRead { is_read: false }),
            PendingChange::Mail(MailOp::SetFlag { flagged: true }),
        ]
    );
    assert_eq!(counts(&db, "inbox").await, (Some(3), Some(2)));

    process_pending_ops(&db, &provider, ACCOUNT).await.unwrap();
    assert_eq!(provider.count("update_message"), 2);
    let remote = provider.remote_message("b1").unwrap();
    assert_eq!(remote.is_read, Some(false));
    assert_eq!(remote.flag_status.as_deref(), Some("flagged"));
}

#[tokio::test]
async fn sync_keeps_pending_fields_and_takes_the_others() {
    let (db, provider) = setup().await;
    act(&db, "inbox", &["b1"], false, MailAction::MarkRead)
        .await
        .unwrap();
    provider.messages(
        "inbox",
        [Step::Page(
            r#"{"value":[{"id":"b1","isRead":false,"subject":"Neuer Betreff",
                "flag":{"flagStatus":"flagged"}}],
               "@odata.deltaLink":"https://graph.microsoft.com/delta-1"}"#,
        )],
    );

    sync_messages(&db, &provider, ACCOUNT, "inbox")
        .await
        .unwrap();

    let b1 = local(&db, "b1").await.unwrap();
    assert_eq!(b1.is_read, Some(true), "Änderung steht noch aus");
    assert_eq!(b1.subject.as_deref(), Some("Neuer Betreff"));
    assert_eq!(b1.flag_status.as_deref(), Some("flagged"));
}

#[tokio::test]
async fn moved_mail_survives_full_sync_of_its_new_folder() {
    let (db, provider) = setup().await;
    act(
        &db,
        "inbox",
        &["b1"],
        false,
        MailAction::Move {
            folder_id: "f-projekte".into(),
        },
    )
    .await
    .unwrap();

    assert_eq!(local(&db, "b1").await.unwrap().folder_id, "f-projekte");
    assert_eq!(counts(&db, "inbox").await, (Some(2), Some(1)));
    assert_eq!(counts(&db, "f-projekte").await, (Some(1), Some(1)));

    // Der Anbieter kennt die Mail dort noch nicht; der Vollabgleich lässt sie.
    provider.messages(
        "f-projekte",
        [Step::Page(
            r#"{"value":[],"@odata.deltaLink":"https://graph.microsoft.com/delta-p"}"#,
        )],
    );
    sync_messages(&db, &provider, ACCOUNT, "f-projekte")
        .await
        .unwrap();
    assert_eq!(local(&db, "b1").await.unwrap().folder_id, "f-projekte");

    process_pending_ops(&db, &provider, ACCOUNT).await.unwrap();
    assert_eq!(
        provider.remote_message("b1").unwrap().folder_id,
        "f-projekte"
    );

    // Die Meldung des alten Ordners kommt danach und ändert nichts mehr.
    provider.messages(
        "inbox",
        [Step::Page(
            r#"{"value":[{"id":"b1","@removed":{"reason":"deleted"}}],
               "@odata.deltaLink":"https://graph.microsoft.com/delta-2"}"#,
        )],
    );
    sync_messages(&db, &provider, ACCOUNT, "inbox")
        .await
        .unwrap();
    assert_eq!(local(&db, "b1").await.unwrap().folder_id, "f-projekte");
}

#[tokio::test]
async fn moving_twice_before_sending_moves_once_to_the_last_folder() {
    let (db, provider) = setup().await;
    act(&db, "inbox", &["b1"], false, MailAction::Archive)
        .await
        .unwrap();
    act(
        &db,
        "archive",
        &["b1"],
        false,
        MailAction::Move {
            folder_id: "f-projekte".into(),
        },
    )
    .await
    .unwrap();

    assert_eq!(ops(&db).await.len(), 1);
    assert_eq!(counts(&db, "archive").await, (Some(0), Some(0)));
    process_pending_ops(&db, &provider, ACCOUNT).await.unwrap();
    assert_eq!(provider.count("move_message"), 1);
    assert_eq!(
        provider.remote_message("b1").unwrap().folder_id,
        "f-projekte"
    );
}

#[tokio::test]
async fn new_id_after_moving_carries_later_changes() {
    let (db, provider) = setup().await;
    provider
        .moves_change_id
        .store(true, std::sync::atomic::Ordering::Relaxed);
    db::store_message_body(
        &db,
        ACCOUNT,
        "b1",
        &MessageBody {
            content_type: crate::model::BodyType::Text,
            content: "Hallo".into(),
        },
    )
    .await
    .unwrap();
    act(&db, "inbox", &["b1"], false, MailAction::Archive)
        .await
        .unwrap();
    act(&db, "archive", &["b1"], false, MailAction::Flag)
        .await
        .unwrap();

    let report = process_pending_ops(&db, &provider, ACCOUNT).await.unwrap();

    assert_eq!(report.done, 2);
    assert!(local(&db, "b1").await.is_none());
    let moved = local(&db, "b1-moved").await.unwrap();
    assert_eq!(moved.folder_id, "archive");
    assert_eq!(moved.flag_status.as_deref(), Some("flagged"));
    let remote = provider.remote_message("b1-moved").unwrap();
    assert_eq!(remote.flag_status.as_deref(), Some("flagged"));
}

#[tokio::test]
async fn delete_moves_to_trash_and_deletes_only_there() {
    let (db, provider) = setup().await;

    act(&db, "inbox", &["b1"], false, MailAction::Delete)
        .await
        .unwrap();
    assert_eq!(ops(&db).await[0].op, moved_to("trash"));
    assert_eq!(local(&db, "b1").await.unwrap().folder_id, "trash");
    process_pending_ops(&db, &provider, ACCOUNT).await.unwrap();
    assert_eq!(provider.remote_message("b1").unwrap().folder_id, "trash");

    act(&db, "trash", &["b1"], false, MailAction::MarkRead)
        .await
        .unwrap();
    act(&db, "trash", &["b1"], false, MailAction::Delete)
        .await
        .unwrap();

    // Gelesen erübrigt sich mit dem Löschen.
    let waiting = ops(&db).await;
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0].op, PendingChange::Mail(MailOp::Delete));
    assert!(local(&db, "b1").await.is_none());
    assert_eq!(counts(&db, "trash").await, (Some(0), Some(0)));

    // Ein Abgleich vor dem Löschen beim Anbieter bringt die Mail nicht zurück.
    provider.messages(
        "trash",
        [Step::Page(
            r#"{"value":[{"id":"b1","isRead":false}],
               "@odata.deltaLink":"https://graph.microsoft.com/delta-t"}"#,
        )],
    );
    sync_messages(&db, &provider, ACCOUNT, "trash")
        .await
        .unwrap();
    assert!(local(&db, "b1").await.is_none());

    process_pending_ops(&db, &provider, ACCOUNT).await.unwrap();
    assert!(provider.remote_message("b1").is_none());
    assert!(ops(&db).await.is_empty());
}

#[tokio::test]
async fn conversation_actions_follow_the_folder() {
    let (db, _) = setup().await;
    let ids = |messages: Vec<Message>| messages.into_iter().map(|m| m.id).collect::<Vec<_>>();
    let affected = |action: MailAction| {
        let db = db.clone();
        async move {
            ids(
                affected_messages(&db, ACCOUNT, "inbox", &["a3".into()], true, &action)
                    .await
                    .unwrap(),
            )
        }
    };

    assert_eq!(affected(MailAction::MarkRead).await, ["a1", "a2", "a3"]);
    assert_eq!(affected(MailAction::Unflag).await, ["a1", "a2", "a3"]);
    assert_eq!(affected(MailAction::MarkUnread).await, ["a3"]);
    assert_eq!(affected(MailAction::Flag).await, ["a3"]);
    // Die eigene Antwort bleibt in „Gesendete Elemente“.
    assert_eq!(affected(MailAction::Archive).await, ["a1", "a3"]);
    assert_eq!(affected(MailAction::Delete).await, ["a1", "a3"]);

    assert_eq!(
        act(&db, "inbox", &["a3"], true, MailAction::Archive)
            .await
            .unwrap(),
        2
    );
    assert_eq!(local(&db, "a2").await.unwrap().folder_id, "sent");
    assert_eq!(counts(&db, "inbox").await, (Some(1), Some(1)));
}

#[tokio::test]
async fn archive_needs_an_archive_folder_and_move_a_known_one() {
    let (db, _) = setup().await;
    db::clear_well_known_folder(&db, ACCOUNT, "archive")
        .await
        .unwrap();

    assert!(matches!(
        act(&db, "inbox", &["b1"], false, MailAction::Archive).await,
        Err(ActionError::Invalid(_))
    ));
    assert!(matches!(
        act(
            &db,
            "inbox",
            &["b1"],
            false,
            MailAction::Move {
                folder_id: "gibts-nicht".into()
            }
        )
        .await,
        Err(ActionError::Invalid(_))
    ));
    assert!(ops(&db).await.is_empty());
    assert_eq!(local(&db, "b1").await.unwrap().folder_id, "inbox");
}

#[tokio::test]
async fn offline_actions_wait_and_rejection_blocks_only_its_mail() {
    let (db, provider) = setup().await;
    act(&db, "inbox", &["a3", "b1"], false, MailAction::MarkRead)
        .await
        .unwrap();
    provider.fault(
        "update_message",
        Fault::Fail(ProviderError::Network("offline".into())),
    );

    let report = process_pending_ops(&db, &provider, ACCOUNT).await.unwrap();
    assert_eq!((report.done, report.deferred), (0, 1));
    assert_eq!(ops(&db).await.len(), 2);
    assert_eq!(local(&db, "a3").await.unwrap().is_read, Some(true));

    // Sofort wieder fällig, diesmal lehnt der Anbieter die erste ab.
    for op in ops(&db).await {
        db::requeue_op(&db, ACCOUNT, &op.id).await.unwrap();
    }
    provider.fault(
        "update_message",
        Fault::Fail(ProviderError::Http {
            status: 403,
            code: "ErrorAccessDenied".into(),
            message: "Access is denied.".into(),
        }),
    );
    let report = process_pending_ops(&db, &provider, ACCOUNT).await.unwrap();
    assert_eq!((report.done, report.failed), (1, 1));
    let waiting = ops(&db).await;
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0].target_id, "a3");
    assert_eq!(waiting[0].status, PendingStatus::Failed);
    assert_eq!(provider.remote_message("b1").unwrap().is_read, Some(true));

    // Verwerfen holt den Stand des Anbieters zurück.
    assert!(
        discard(&db, &provider, ACCOUNT, &waiting[0].id)
            .await
            .unwrap()
    );
    assert!(ops(&db).await.is_empty());
    assert_eq!(local(&db, "a3").await.unwrap().is_read, Some(false));
}

#[tokio::test]
async fn mail_gone_at_provider_disappears_locally() {
    let (db, provider) = setup().await;
    provider.remote_messages.lock().unwrap().remove("b1");
    act(&db, "inbox", &["b1"], false, MailAction::Flag)
        .await
        .unwrap();

    let report = process_pending_ops(&db, &provider, ACCOUNT).await.unwrap();

    assert_eq!(report.done, 1);
    assert!(local(&db, "b1").await.is_none());
}

#[tokio::test]
async fn missing_destination_is_rejected_and_discard_restores_the_folder() {
    let (db, provider) = setup().await;
    let folder = MailFolder {
        id: "fehlt-beim-anbieter".into(),
        ..MailFolder::default()
    };
    db::upsert_folder(&mut db.acquire().await.unwrap(), ACCOUNT, &folder)
        .await
        .unwrap();
    act(
        &db,
        "inbox",
        &["b1"],
        false,
        MailAction::Move {
            folder_id: folder.id.clone(),
        },
    )
    .await
    .unwrap();

    let report = process_pending_ops(&db, &provider, ACCOUNT).await.unwrap();

    assert_eq!(report.failed, 1);
    let op = &ops(&db).await[0];
    assert_eq!(op.status, PendingStatus::Failed);
    assert!(op.last_error.as_deref().unwrap().contains("Zielordner"));
    assert_eq!(local(&db, "b1").await.unwrap().folder_id, folder.id);

    discard(&db, &provider, ACCOUNT, &op.id).await.unwrap();
    assert_eq!(local(&db, "b1").await.unwrap().folder_id, "inbox");
}

/// Die Aktion kommt, nachdem der Lauf seine Liste gelesen hat, aber bevor ihre
/// Änderung an der Reihe ist.
#[tokio::test]
async fn action_during_a_run_replaces_what_is_sent() {
    let (db, provider) = setup().await;
    act(&db, "inbox", &["b1"], false, MailAction::Archive)
        .await
        .unwrap();
    act(&db, "inbox", &["a3"], false, MailAction::MarkRead)
        .await
        .unwrap();
    let listed = ops(&db).await;
    act(
        &db,
        "archive",
        &["b1"],
        false,
        MailAction::Move {
            folder_id: "f-projekte".into(),
        },
    )
    .await
    .unwrap();
    act(&db, "inbox", &["a3"], false, MailAction::MarkUnread)
        .await
        .unwrap();

    for op in &listed {
        assert!(
            apply(&db, &provider, ACCOUNT, op, &op.target_id)
                .await
                .is_ok()
        );
    }

    assert!(ops(&db).await.is_empty());
    let remote = provider.remote_message("b1").unwrap();
    assert_eq!(remote.folder_id, "f-projekte");
    assert_eq!(local(&db, "b1").await.unwrap().folder_id, "f-projekte");
    assert_eq!(provider.remote_message("a3").unwrap().is_read, Some(false));
    assert_eq!(local(&db, "a3").await.unwrap().is_read, Some(false));
}

#[tokio::test]
async fn change_dropped_during_a_run_is_not_sent() {
    let (db, provider) = setup().await;
    act(&db, "inbox", &["b1"], false, MailAction::Delete)
        .await
        .unwrap();
    let listed = ops(&db).await;
    // In „Gelöschte Elemente“ endgültig gelöscht: Das Verschieben erübrigt sich.
    act(&db, "trash", &["b1"], false, MailAction::Delete)
        .await
        .unwrap();

    assert!(
        apply(&db, &provider, ACCOUNT, &listed[0], "b1")
            .await
            .is_ok()
    );

    assert_eq!(provider.remote_message("b1").unwrap().folder_id, "inbox");
    let waiting = ops(&db).await;
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0].op, PendingChange::Mail(MailOp::Delete));
}

#[tokio::test]
async fn discard_without_connection_keeps_the_change() {
    let (db, provider) = setup().await;
    act(&db, "inbox", &["b1"], false, MailAction::Archive)
        .await
        .unwrap();
    let id = ops(&db).await[0].id.clone();
    provider.fault(
        "get_message",
        Fault::Fail(ProviderError::Network("offline".into())),
    );

    assert!(discard(&db, &provider, ACCOUNT, &id).await.is_err());
    assert_eq!(ops(&db).await.len(), 1);
    assert_eq!(local(&db, "b1").await.unwrap().folder_id, "archive");

    // Wieder verbunden, gilt der Stand des Anbieters.
    assert!(discard(&db, &provider, ACCOUNT, &id).await.unwrap());
    assert!(ops(&db).await.is_empty());
    assert_eq!(local(&db, "b1").await.unwrap().folder_id, "inbox");
}

#[tokio::test]
async fn lost_response_on_move_is_repeated_and_later_actions_follow() {
    let (db, provider) = setup().await;
    provider.fault("move_message", Fault::LoseResponse);
    act(&db, "inbox", &["b1"], false, MailAction::Archive)
        .await
        .unwrap();

    let report = process_pending_ops(&db, &provider, ACCOUNT).await.unwrap();
    assert_eq!(report.deferred, 1);
    assert!(ops(&db).await[0].started);

    // Schon unterwegs: Ein neues Ziel folgt als eigene Änderung.
    act(
        &db,
        "archive",
        &["b1"],
        false,
        MailAction::Move {
            folder_id: "f-projekte".into(),
        },
    )
    .await
    .unwrap();
    let waiting = ops(&db).await;
    assert_eq!(
        waiting.iter().map(|o| o.op.clone()).collect::<Vec<_>>(),
        [moved_to("archive"), moved_to("f-projekte")]
    );

    for op in &waiting {
        db::requeue_op(&db, ACCOUNT, &op.id).await.unwrap();
    }
    process_pending_ops(&db, &provider, ACCOUNT).await.unwrap();
    assert!(ops(&db).await.is_empty());
    assert_eq!(
        provider.remote_message("b1").unwrap().folder_id,
        "f-projekte"
    );
    assert_eq!(local(&db, "b1").await.unwrap().folder_id, "f-projekte");
}

#[tokio::test]
async fn search_results_keep_pending_changes() {
    let (db, _) = setup().await;
    act(&db, "inbox", &["b1"], false, MailAction::Archive)
        .await
        .unwrap();
    let stale = Message {
        id: "b1".into(),
        folder_id: "inbox".into(),
        is_read: Some(false),
        ..Message::default()
    };

    db::upsert_messages(&db, ACCOUNT, &[stale]).await.unwrap();

    assert_eq!(local(&db, "b1").await.unwrap().folder_id, "archive");
}
