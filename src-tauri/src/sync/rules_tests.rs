//! Regeln nach dem Abgleich: was als neu gilt, was davon einen Abbruch oder
//! Neuabgleich übersteht und was die Outbox danach enthält.

use super::rules::{rule_targets, run_rules};
use super::*;
use crate::graph::scripted::{ScriptedProvider, Step};
use crate::model::{MailOp, PendingChange};
use crate::rules::{Condition, Definition, RuleAction, TextMatch};

const ACCOUNT: &str = "acc-1";
const ME: &str = "alex.neumann@example.org";

const INBOX_INITIAL_1: &str = include_str!("../../fixtures/graph/inbox_initial_1.json");
const INBOX_INITIAL_2: &str = include_str!("../../fixtures/graph/inbox_initial_2.json");
/// Bringt msg-4 (von it-service@example.org) neu.
const INBOX_DELTA_1: &str = include_str!("../../fixtures/graph/inbox_delta_1.json");

/// Posteingang, Archiv, Papierkorb und `f-it`; noch ohne Mails.
async fn setup() -> (Db, ScriptedProvider) {
    let db = db::open_in_memory().await;
    db::upsert_account(&db, ACCOUNT, ME, None).await.unwrap();
    let mut conn = db.acquire().await.unwrap();
    for id in ["inbox", "archive", "trash", "f-it"] {
        let folder = MailFolder {
            id: id.into(),
            display_name: Some(id.into()),
            total_count: Some(0),
            unread_count: Some(0),
            ..MailFolder::default()
        };
        db::upsert_folder(&mut conn, ACCOUNT, &folder)
            .await
            .unwrap();
    }
    drop(conn);
    for (role, id) in [
        ("inbox", "inbox"),
        ("archive", "archive"),
        ("deleteditems", "trash"),
    ] {
        db::set_well_known_folder(&db, ACCOUNT, role, id)
            .await
            .unwrap();
    }
    (db, ScriptedProvider::default())
}

/// Gleicht den Posteingang ab und lässt die Regeln laufen, wie `sync_mail_now`.
async fn sync(db: &Db, provider: &ScriptedProvider) -> usize {
    sync_messages(db, provider, ACCOUNT, "inbox").await.unwrap();
    db::advance_rules_since(db, ACCOUNT, "inbox").await.unwrap();
    run(db).await
}

async fn run(db: &Db) -> usize {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1);
    run_rules(db, ACCOUNT, ME, || {
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        format!("op-{n}")
    })
    .await
    .unwrap()
}

fn all_from_example_org(actions: Vec<RuleAction>) -> Definition {
    Definition {
        version: 1,
        when: Condition::From {
            matching: TextMatch::Domain,
            values: vec!["example.org".into()],
        },
        actions,
        stop: false,
    }
}

fn to_it() -> RuleAction {
    RuleAction::Move {
        folder_id: "f-it".into(),
    }
}

async fn add_rule(db: &Db, id: &str, actions: Vec<RuleAction>) {
    db::insert_mail_rule(db, ACCOUNT, id, id, &all_from_example_org(actions))
        .await
        .unwrap();
}

async fn folder_of(db: &Db, id: &str) -> Option<String> {
    db::get_message(db, ACCOUNT, id)
        .await
        .unwrap()
        .map(|m| m.folder_id)
}

async fn ops(db: &Db) -> Vec<(String, PendingChange)> {
    db::list_pending_ops(db, ACCOUNT)
        .await
        .unwrap()
        .into_iter()
        .map(|o| (o.target_id, o.op))
        .collect()
}

async fn counts(db: &Db, folder: &str) -> (Option<i64>, Option<i64>) {
    let folders = db::list_folders(db, ACCOUNT).await.unwrap();
    let f = folders.into_iter().find(|f| f.id == folder).unwrap();
    (f.total_count, f.unread_count)
}

/// Wie eine Mail, die der Abgleich gerade erst angelegt hat.
async fn arrive(db: &Db, id: &str, received_at: &str) {
    let message = Message {
        id: id.into(),
        folder_id: "inbox".into(),
        from: Some(crate::model::Recipient {
            name: None,
            address: Some("it@example.org".into()),
        }),
        received_at: Some(received_at.into()),
        is_read: Some(false),
        ..Message::default()
    };
    db::upsert_messages(db, ACCOUNT, &[message]).await.unwrap();
}

#[tokio::test]
async fn only_new_mail_is_sorted_and_reaches_the_outbox() {
    let (db, provider) = setup().await;
    add_rule(
        &db,
        "it",
        vec![to_it(), RuleAction::MarkRead, RuleAction::Flag],
    )
    .await;
    provider.messages(
        "inbox",
        [
            Step::Page(INBOX_INITIAL_1),
            Step::Page(INBOX_INITIAL_2),
            Step::Page(INBOX_DELTA_1),
        ],
    );

    // Der erste Abgleich räumt den Bestand nicht um.
    assert_eq!(sync(&db, &provider).await, 0);
    assert!(ops(&db).await.is_empty());

    assert_eq!(sync(&db, &provider).await, 1);
    let mail = db::get_message(&db, ACCOUNT, "msg-4")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(mail.folder_id, "f-it");
    assert_eq!(mail.is_read, Some(true));
    assert_eq!(mail.flag_status.as_deref(), Some("flagged"));
    assert_eq!(folder_of(&db, "msg-1").await.as_deref(), Some("inbox"));
    let mail_op = |op| ("msg-4".to_owned(), PendingChange::Mail(op));
    assert_eq!(
        ops(&db).await,
        [
            mail_op(MailOp::SetRead { is_read: true }),
            mail_op(MailOp::SetFlag { flagged: true }),
            mail_op(MailOp::Move {
                destination_id: "f-it".into()
            }),
        ]
    );
    // Gelesen verschoben: Im Zielordner zählt sie nicht als ungelesen.
    assert_eq!(counts(&db, "f-it").await, (Some(1), Some(0)));

    // Von Hand zurückgelegt bleibt sie liegen.
    let action = crate::model::MailAction::Move {
        folder_id: "inbox".into(),
    };
    mail_ops::queue_action(&db, ACCOUNT, &[mail], &action, || "undo".into())
        .await
        .unwrap();
    assert_eq!(run(&db).await, 0);
    assert_eq!(folder_of(&db, "msg-4").await.as_deref(), Some("inbox"));
}

#[tokio::test]
async fn interrupted_sync_keeps_new_mail_waiting() {
    let (db, provider) = setup().await;
    provider.messages(
        "inbox",
        [Step::Page(INBOX_INITIAL_1), Step::Page(INBOX_INITIAL_2)],
    );
    sync(&db, &provider).await;
    add_rule(&db, "it", vec![to_it()]).await;

    // Die Seite mit msg-4 ist gespeichert, die nächste schlägt fehl.
    let first_page = INBOX_DELTA_1
        .replace("@odata.deltaLink", "@odata.nextLink")
        .replace("$deltatoken=inbox-2", "$skiptoken=inbox-next");
    let first_page: &'static str = Box::leak(first_page.into_boxed_str());
    provider.messages(
        "inbox",
        [
            Step::Page(first_page),
            Step::Fail(ProviderError::Network("weg".into())),
            Step::Page(INBOX_DELTA_1),
        ],
    );
    assert!(
        sync_messages(&db, &provider, ACCOUNT, "inbox")
            .await
            .is_err()
    );
    assert_eq!(folder_of(&db, "msg-4").await.as_deref(), Some("inbox"));

    // Der nächste Lauf kennt msg-4 schon, die Regel sieht sie trotzdem.
    assert_eq!(sync(&db, &provider).await, 1);
    assert_eq!(folder_of(&db, "msg-4").await.as_deref(), Some("f-it"));
}

#[tokio::test]
async fn full_resync_sorts_what_arrived_meanwhile_but_nothing_older() {
    let (db, provider) = setup().await;
    provider.messages(
        "inbox",
        [
            Step::Page(INBOX_INITIAL_1),
            Step::Page(INBOX_INITIAL_2),
            Step::Fail(ProviderError::Reset),
            Step::Page(INBOX_DELTA_1),
        ],
    );
    sync(&db, &provider).await;
    add_rule(&db, "it", vec![to_it()]).await;
    assert_eq!(sync(&db, &provider).await, 1);
    assert_eq!(folder_of(&db, "msg-4").await.as_deref(), Some("f-it"));

    // Eine alte Mail, die jemand am Handy in den Posteingang gelegt hat.
    arrive(&db, "old", "2026-11-01T08:00:00Z").await;
    assert_eq!(run(&db).await, 0);
    // Kurz vor der neuesten eingetroffen, aber erst jetzt gemeldet.
    arrive(&db, "late", "2026-12-09T07:30:00Z").await;
    assert_eq!(run(&db).await, 1);
}

#[tokio::test]
async fn an_empty_inbox_counts_as_synced() {
    let (db, _) = setup().await;
    add_rule(&db, "it", vec![to_it()]).await;
    arrive(&db, "before", "2026-12-01T08:00:00Z").await;
    assert_eq!(run(&db).await, 0, "vor dem ersten Abgleich ist nichts neu");
    db::delete_message(&db, ACCOUNT, "before").await.unwrap();
    db::advance_rules_since(&db, ACCOUNT, "inbox")
        .await
        .unwrap();
    arrive(&db, "after", "2026-12-01T08:00:00Z").await;
    assert_eq!(run(&db).await, 1);
}

#[tokio::test]
async fn mail_seen_without_rules_stays_when_a_rule_comes_later() {
    let (db, _) = setup().await;
    db::advance_rules_since(&db, ACCOUNT, "inbox")
        .await
        .unwrap();
    arrive(&db, "first", "2026-12-01T08:00:00Z").await;
    assert_eq!(run(&db).await, 0);
    add_rule(&db, "it", vec![to_it()]).await;
    assert_eq!(run(&db).await, 0);
    assert_eq!(folder_of(&db, "first").await.as_deref(), Some("inbox"));
}

#[tokio::test]
async fn missing_folder_halts_the_rule_and_protects_its_mail() {
    let (db, _) = setup().await;
    db::advance_rules_since(&db, ACCOUNT, "inbox")
        .await
        .unwrap();
    add_rule(&db, "it", vec![to_it()]).await;
    add_rule(&db, "trash", vec![RuleAction::Trash]).await;
    let mut conn = db.acquire().await.unwrap();
    db::delete_folder(&mut conn, ACCOUNT, "f-it").await.unwrap();
    drop(conn);

    let rules = db::mail_rules(&db, ACCOUNT).await.unwrap();
    let targets = rule_targets(&db, ACCOUNT).await.unwrap();
    let problem = |i: usize| rules[i].definition.as_ref().unwrap().problem(&targets);
    assert!(problem(0).is_some());
    assert!(problem(1).is_none());

    arrive(&db, "m", "2026-12-01T08:00:00Z").await;
    assert_eq!(run(&db).await, 0);
    assert_eq!(folder_of(&db, "m").await.as_deref(), Some("inbox"));
}

#[tokio::test]
async fn order_pause_and_delete_are_kept() {
    let (db, _) = setup().await;
    for id in ["a", "b", "c"] {
        add_rule(&db, id, vec![RuleAction::Flag]).await;
    }
    let ids = async || {
        db::mail_rules(&db, ACCOUNT)
            .await
            .unwrap()
            .into_iter()
            .map(|r| (r.id, r.enabled))
            .collect::<Vec<_>>()
    };
    // Unbekannte IDs zählen nicht, fehlende Regeln folgen am Ende.
    let wanted = ["c", "weg", "a"].map(String::from);
    db::order_mail_rules(&db, ACCOUNT, &wanted).await.unwrap();
    assert!(
        db::enable_mail_rule(&db, ACCOUNT, "a", false)
            .await
            .unwrap()
    );
    let named = |list: &[(&str, bool)]| {
        list.iter()
            .map(|(id, on)| ((*id).to_owned(), *on))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        ids().await,
        named(&[("c", true), ("a", false), ("b", true)])
    );

    // Bearbeiten ändert weder Platz noch Pause.
    let changed = all_from_example_org(vec![RuleAction::Trash]);
    assert!(
        db::update_mail_rule(&db, ACCOUNT, "a", "Neu", &changed)
            .await
            .unwrap()
    );
    db::delete_mail_rule(&db, ACCOUNT, "c").await.unwrap();
    add_rule(&db, "d", vec![RuleAction::Flag]).await;
    assert_eq!(
        ids().await,
        named(&[("a", false), ("b", true), ("d", true)])
    );

    db::remove_account(&db, ACCOUNT).await.unwrap();
    assert!(ids().await.is_empty(), "Abmelden löscht die Regeln");
}
