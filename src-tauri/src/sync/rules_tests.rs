//! Regeln nach dem Abgleich: was als neu gilt, was davon einen Abbruch oder
//! Neuabgleich übersteht und was die Outbox danach enthält.

use super::rules::{
    Sorter, find_candidates, is_sortable, rule_targets, run_rules, sort_existing, undo,
};
use super::*;
use crate::graph::scripted::{ScriptedProvider, Step};
use crate::model::{MailOp, PendingChange};
use crate::rules::{Condition, Definition, RuleAction, TextMatch, Wait};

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

/// „Jetzt“ der Tests: 12.12.2026, 8 Uhr UTC.
const NOW: i64 = 1_797_062_400;
const DAY: i64 = 86_400;

async fn run(db: &Db) -> usize {
    run_at(db, &ScriptedProvider::default(), NOW).await
}

async fn run_at(db: &Db, provider: &ScriptedProvider, now: i64) -> usize {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1);
    run_rules(db, provider, ACCOUNT, ME, now, || {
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
        wait: None,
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

// ---------- Protokoll, Rückgängig und vorhandene Mails ----------

/// Mails im Posteingang, die für die Regeln nicht neu sind.
async fn existing(db: &Db, ids: &[&str]) {
    for id in ids {
        arrive(db, id, "2026-11-01T08:00:00Z").await;
    }
}

async fn sorter(db: &Db) -> Sorter {
    Sorter::load(db, ACCOUNT, ME).await.unwrap()
}

fn op_ids(prefix: &'static str) -> impl FnMut() -> String {
    let mut n = 0;
    move || {
        n += 1;
        format!("{prefix}-{n}")
    }
}

/// Räumt den Posteingang auf wie der Lauf in `commands/rule_jobs.rs`.
async fn tidy(db: &Db, run_id: &'static str) -> usize {
    let sorter = sorter(db).await;
    let ids: Vec<String> = find_candidates(db, &sorter, "inbox", NOW)
        .await
        .unwrap()
        .found
        .into_iter()
        .map(|c| c.message.id)
        .collect();
    db::insert_rule_run(db, ACCOUNT, run_id, None, "inbox")
        .await
        .unwrap();
    sort_existing(db, &sorter, "inbox", run_id, &ids, NOW, op_ids(run_id))
        .await
        .unwrap()
}

async fn why(db: &Db, id: &str) -> Option<db::RuleLogEntry> {
    db::rule_log_of_message(db, ACCOUNT, id).await.unwrap()
}

async fn mail(db: &Db, id: &str) -> Message {
    db::get_message(db, ACCOUNT, id).await.unwrap().unwrap()
}

#[tokio::test]
async fn log_tells_what_a_rule_did_and_undo_reverts_it() {
    let (db, _) = setup().await;
    db::advance_rules_since(&db, ACCOUNT, "inbox")
        .await
        .unwrap();
    add_rule(
        &db,
        "it",
        vec![to_it(), RuleAction::MarkRead, RuleAction::Flag],
    )
    .await;
    arrive(&db, "m", "2026-12-01T08:00:00Z").await;
    assert_eq!(run(&db).await, 1);

    let entry = why(&db, "m").await.expect("protokolliert");
    assert_eq!(entry.from_folder.as_deref(), Some("inbox"));
    assert_eq!(entry.to_folder.as_deref(), Some("f-it"));
    assert_eq!(entry.steps.len(), 1);
    assert_eq!(entry.steps[0].rule_name, "it");
    assert_eq!(
        entry.steps[0].because,
        [all_from_example_org(vec![]).when],
        "nennt die Bedingung, die zutraf"
    );
    let log = db::arrival_rule_log(&db, ACCOUNT, Some("it"), 10)
        .await
        .unwrap();
    assert_eq!(log, std::slice::from_ref(&entry));
    let other = db::arrival_rule_log(&db, ACCOUNT, Some("andere"), 10).await;
    assert!(other.unwrap().is_empty());

    assert_eq!(
        undo(&db, ACCOUNT, &[entry.id], op_ids("undo"))
            .await
            .unwrap(),
        1
    );
    let back = mail(&db, "m").await;
    assert_eq!(back.folder_id, "inbox");
    assert_eq!(back.is_read, Some(false));
    assert_eq!(back.flag_status.as_deref(), Some("notFlagged"));
    assert_eq!(counts(&db, "f-it").await, (Some(0), Some(0)));
    assert!(why(&db, "m").await.is_none());
    // Kein zweites Mal, und die Regel greift nicht gleich wieder zu.
    assert_eq!(
        undo(&db, ACCOUNT, &[entry.id], op_ids("again"))
            .await
            .unwrap(),
        0
    );
    assert_eq!(run(&db).await, 0);
    let log = db::arrival_rule_log(&db, ACCOUNT, None, 10).await.unwrap();
    assert!(log[0].undone && !log[0].undoable);
}

#[tokio::test]
async fn undo_leaves_mail_alone_that_was_moved_since() {
    let (db, _) = setup().await;
    add_rule(&db, "it", vec![to_it(), RuleAction::MarkRead]).await;
    existing(&db, &["a", "b"]).await;
    assert_eq!(tidy(&db, "run").await, 2);
    let action = crate::model::MailAction::Archive;
    mail_ops::queue_action(&db, ACCOUNT, &[mail(&db, "a").await], &action, || {
        "hand".into()
    })
    .await
    .unwrap();

    assert!(why(&db, "a").await.is_none(), "dort liegt sie nicht mehr");
    let runs = db::rule_runs(&db, ACCOUNT, None, 10).await.unwrap();
    assert_eq!((runs[0].total, runs[0].undoable), (2, 1));
    let entries = db::run_rule_log(&db, ACCOUNT, "run", 10).await.unwrap();
    let ids: Vec<i64> = entries.iter().map(|e| e.id).collect();
    assert_eq!(undo(&db, ACCOUNT, &ids, op_ids("undo")).await.unwrap(), 1);
    let moved = mail(&db, "a").await;
    assert_eq!(moved.folder_id, "archive");
    assert_eq!(moved.is_read, Some(true));
    assert_eq!(mail(&db, "b").await.folder_id, "inbox");
}

#[tokio::test]
async fn existing_mail_is_sorted_on_request_except_planned() {
    let (db, _) = setup().await;
    add_rule(&db, "it", vec![to_it()]).await;
    add_rule(&db, "flag", vec![RuleAction::Flag]).await;
    db::enable_mail_rule(&db, ACCOUNT, "flag", false)
        .await
        .unwrap();
    existing(&db, &["a", "b", "planned"]).await;
    mail_plan::plan(
        &db,
        ACCOUNT,
        "planned",
        "2026-12-23T09:00:00Z",
        true,
        "plan",
    )
    .await
    .unwrap();

    let all = sorter(&db).await;
    let found = find_candidates(&db, &all, "inbox", NOW).await.unwrap();
    assert_eq!((found.checked, found.planned), (3, 1));
    assert_eq!(found.found.len(), 2);
    assert_eq!(found.found[0].destination.as_deref(), Some("f-it"));
    assert_eq!(found.found[0].steps.len(), 1, "die andere pausiert");

    // Einzeln gewählt gilt auch eine pausierte Regel.
    let mut only = sorter(&db).await;
    assert!(only.restrict_to("flag"));
    let flagged = find_candidates(&db, &only, "inbox", NOW).await.unwrap();
    assert_eq!(
        flagged.found.len(),
        2,
        "eingeplante sind schon gekennzeichnet"
    );
    assert!(flagged.found.iter().all(|c| c.destination.is_none()));
    assert!(!only.restrict_to("weg"));

    // Zwischen Suche und Lauf eingeplant oder verschoben: bleibt.
    mail_plan::plan(&db, ACCOUNT, "b", "2026-12-23T10:00:00Z", true, "plan-b")
        .await
        .unwrap();
    db::insert_rule_run(&db, ACCOUNT, "run", None, "inbox")
        .await
        .unwrap();
    let ids = ["a", "b", "weg"].map(String::from);
    let sorted = sort_existing(&db, &all, "inbox", "run", &ids, NOW, op_ids("run")).await;
    assert_eq!(sorted.unwrap(), 1);
    assert_eq!(folder_of(&db, "a").await.as_deref(), Some("f-it"));
    assert_eq!(folder_of(&db, "b").await.as_deref(), Some("inbox"));
    // Ein zweiter Lauf findet nichts mehr.
    assert_eq!(tidy(&db, "second").await, 0);
    let runs = db::rule_runs(&db, ACCOUNT, Some("it"), 10).await.unwrap();
    assert_eq!(runs.len(), 1, "leere Läufe fehlen");
    assert!(
        db::rule_runs(&db, ACCOUNT, Some("flag"), 10)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn own_junk_and_deleted_mail_is_never_tidied() {
    let (db, _) = setup().await;
    for (folder, expected) in [
        ("inbox", true),
        ("archive", true),
        ("f-it", true),
        ("trash", false),
        ("weg", false),
    ] {
        assert_eq!(
            is_sortable(&db, ACCOUNT, folder).await.unwrap(),
            expected,
            "{folder}"
        );
    }
}

#[tokio::test]
async fn log_follows_a_new_id_and_ends_with_the_mail_or_its_time() {
    let (db, _) = setup().await;
    add_rule(&db, "it", vec![to_it()]).await;
    existing(&db, &["a", "b"]).await;
    tidy(&db, "run").await;

    let renamed = Message {
        id: "a-new".into(),
        ..mail(&db, "a").await
    };
    let mut conn = db.acquire().await.unwrap();
    db::upsert_message(&mut conn, ACCOUNT, &renamed)
        .await
        .unwrap();
    db::retarget_rule_log(&mut conn, ACCOUNT, "a", "a-new")
        .await
        .unwrap();
    drop(conn);
    db::delete_message(&db, ACCOUNT, "a").await.unwrap();
    assert!(why(&db, "a-new").await.is_some());

    db::delete_message(&db, ACCOUNT, "b").await.unwrap();
    let left = async || db::run_rule_log(&db, ACCOUNT, "run", 10).await.unwrap();
    assert_eq!(left().await.len(), 1);

    db::prune_rule_log(&db, ACCOUNT).await.unwrap();
    assert_eq!(left().await.len(), 1);
    for sql in [
        "UPDATE rule_log SET at = '2020-01-01T00:00:00.000Z'",
        "UPDATE rule_run SET at = '2020-01-01T00:00:00.000Z'",
    ] {
        sqlx::query(sql).execute(&db).await.unwrap();
    }
    db::prune_rule_log(&db, ACCOUNT).await.unwrap();
    assert!(left().await.is_empty());
    assert!(
        db::rule_runs(&db, ACCOUNT, None, 10)
            .await
            .unwrap()
            .is_empty()
    );
}

// ---------- Mailtext, Kontakte, Kategorien und Wartezeit ----------

async fn add(db: &Db, id: &str, definition: &Definition) {
    db::insert_mail_rule(db, ACCOUNT, id, id, definition)
        .await
        .unwrap();
}

async fn ready() -> (Db, ScriptedProvider) {
    let (db, provider) = setup().await;
    db::advance_rules_since(&db, ACCOUNT, "inbox")
        .await
        .unwrap();
    (db, provider)
}

fn body_says(value: &str) -> Definition {
    Definition {
        when: Condition::Body {
            matching: TextMatch::Contains,
            values: vec![value.into()],
        },
        ..all_from_example_org(vec![to_it()])
    }
}

const BODY: &str = r#"{"body":{"contentType":"html","content":"<p>Hier <b>abmelden</b></p>"}}"#;

#[tokio::test]
async fn mail_waits_until_its_text_can_be_loaded() {
    let (db, provider) = ready().await;
    add(&db, "text", &body_says("hier abmelden")).await;
    arrive(&db, "a", "2026-12-01T08:00:00Z").await;
    arrive(&db, "b", "2026-12-01T09:00:00Z").await;
    provider.body(
        "a",
        [
            Step::Fail(ProviderError::Network("weg".into())),
            Step::Page(BODY),
        ],
    );
    provider.body("b", [Step::Page(BODY)]);

    assert_eq!(run_at(&db, &provider, NOW).await, 0);
    assert_eq!(folder_of(&db, "a").await.as_deref(), Some("inbox"));
    assert_eq!(folder_of(&db, "b").await.as_deref(), Some("inbox"));

    assert_eq!(run_at(&db, &provider, NOW).await, 2);
    assert_eq!(folder_of(&db, "a").await.as_deref(), Some("f-it"));
    let because = &why(&db, "a").await.unwrap().steps[0].because;
    assert_eq!(because, &[body_says("hier abmelden").when]);
}

#[tokio::test]
async fn one_mail_without_text_does_not_hold_up_the_others() {
    let (db, provider) = ready().await;
    add(&db, "text", &body_says("abmelden")).await;
    arrive(&db, "a", "2026-12-01T08:00:00Z").await;
    arrive(&db, "b", "2026-12-01T09:00:00Z").await;
    let broken = ProviderError::Http {
        status: 500,
        code: "ErrorItemCorrupt".into(),
        message: String::new(),
    };
    provider.body("a", [Step::Fail(broken), Step::Page(BODY)]);
    provider.body("b", [Step::Page(BODY)]);
    assert_eq!(run_at(&db, &provider, NOW).await, 1);
    assert_eq!(folder_of(&db, "b").await.as_deref(), Some("f-it"));
    assert_eq!(run_at(&db, &provider, NOW).await, 1);
}

#[tokio::test]
async fn existing_mail_without_text_is_counted_and_left_alone() {
    let (db, provider) = setup().await;
    add(&db, "text", &body_says("abmelden")).await;
    existing(&db, &["a", "b"]).await;
    provider.body("a", [Step::Page(BODY)]);
    message_body(&db, &provider, ACCOUNT, "a").await.unwrap();

    let found = find_candidates(&db, &sorter(&db).await, "inbox", NOW)
        .await
        .unwrap();
    assert_eq!(found.found.len(), 1);
    assert_eq!(found.without_text, ["b"]);
    let ids = ["a", "b"].map(String::from);
    db::insert_rule_run(&db, ACCOUNT, "run", None, "inbox")
        .await
        .unwrap();
    let sorter = sorter(&db).await;
    let sorted = sort_existing(&db, &sorter, "inbox", "run", &ids, NOW, op_ids("run")).await;
    assert_eq!(sorted.unwrap(), 1);
    assert_eq!(folder_of(&db, "b").await.as_deref(), Some("inbox"));
}

#[tokio::test]
async fn contacts_count_once_they_are_loaded() {
    let (db, _) = ready().await;
    let known = Definition {
        when: Condition::Contact { known: true },
        ..all_from_example_org(vec![to_it()])
    };
    add(&db, "known", &known).await;
    assert!(sorter(&db).await.lacks_contacts());
    arrive(&db, "a", "2026-12-01T08:00:00Z").await;
    assert_eq!(run(&db).await, 0);

    let mut conn = db.acquire().await.unwrap();
    let folder = crate::model::ContactFolder {
        id: "people".into(),
        is_default: true,
        ..Default::default()
    };
    db::upsert_contact_folder(&mut conn, ACCOUNT, &folder, 0)
        .await
        .unwrap();
    let contact = crate::model::Contact {
        id: "it".into(),
        folder_id: "people".into(),
        email_addresses: Some(vec![crate::model::Recipient {
            name: None,
            address: Some("IT@example.org ".into()),
        }]),
        ..Default::default()
    };
    db::upsert_contact(&mut conn, ACCOUNT, &contact)
        .await
        .unwrap();
    db::set_delta_link(&mut conn, ACCOUNT, &db::contacts_resource("people"), "link")
        .await
        .unwrap();
    drop(conn);
    assert!(!sorter(&db).await.lacks_contacts());
    assert_eq!(run(&db).await, 1, "blieb bis dahin vorgemerkt");
}

fn categorize(name: &str) -> RuleAction {
    RuleAction::Categorize {
        categories: vec![name.into()],
    }
}

#[tokio::test]
async fn categories_keep_what_outlook_added_and_can_be_undone() {
    let (db, provider) = ready().await;
    add_rule(&db, "tag", vec![categorize("Reise")]).await;
    arrive(&db, "m", "2026-12-01T08:00:00Z").await;
    assert_eq!(run(&db).await, 1);
    assert_eq!(mail(&db, "m").await.categories.unwrap(), ["Reise"]);
    assert_eq!(
        db::used_categories(&db, ACCOUNT, 10).await.unwrap(),
        ["Reise"]
    );

    // Inzwischen kam in Outlook eine dazu; der Abgleich überschreibt nichts.
    let remote = Message {
        categories: Some(vec!["Wichtig".into()]),
        ..mail(&db, "m").await
    };
    provider.put_message(remote.clone());
    let mut conn = db.acquire().await.unwrap();
    db::upsert_synced_message(&mut conn, ACCOUNT, &remote)
        .await
        .unwrap();
    drop(conn);
    assert_eq!(mail(&db, "m").await.categories.unwrap(), ["Reise"]);

    process_pending_ops(&db, &provider, ACCOUNT).await.unwrap();
    let both = ["Wichtig", "Reise"];
    assert_eq!(
        provider.remote_message("m").unwrap().categories.unwrap(),
        both
    );
    assert_eq!(mail(&db, "m").await.categories.unwrap(), both);

    let entry = why(&db, "m").await.expect("rücknehmbar");
    assert_eq!(entry.steps[0].categories, ["Reise"]);
    let undone = undo(&db, ACCOUNT, &[entry.id], op_ids("undo")).await;
    assert_eq!(undone.unwrap(), 1);
    process_pending_ops(&db, &provider, ACCOUNT).await.unwrap();
    assert_eq!(
        provider.remote_message("m").unwrap().categories.unwrap(),
        ["Wichtig"]
    );
    assert!(why(&db, "m").await.is_none());
}

fn after_week(only_read: bool) -> Definition {
    Definition {
        wait: Some(Wait { days: 7, only_read }),
        ..all_from_example_org(vec![RuleAction::Archive])
    }
}

async fn set_read(db: &Db, id: &str) {
    let action = crate::model::MailAction::MarkRead;
    mail_ops::queue_action(db, ACCOUNT, &[mail(db, id).await], &action, || {
        format!("read-{id}")
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn waiting_rule_takes_new_mail_once_it_is_read_and_old_enough() {
    let (db, provider) = ready().await;
    // Vor der Regel da: bleibt, auch wenn sie längst alt genug ist.
    arrive(&db, "before", "2026-11-01T08:00:00Z").await;
    run(&db).await;
    add(&db, "week", &after_week(true)).await;
    for id in ["read", "unread", "flagged", "planned"] {
        arrive(&db, id, "2026-12-12T08:00:00Z").await;
    }
    for id in ["before", "read", "flagged", "planned"] {
        set_read(&db, id).await;
    }
    let flag = crate::model::MailAction::Flag;
    mail_ops::queue_action(&db, ACCOUNT, &[mail(&db, "flagged").await], &flag, || {
        "flag".into()
    })
    .await
    .unwrap();
    mail_plan::plan(
        &db,
        ACCOUNT,
        "planned",
        "2026-12-23T09:00:00Z",
        true,
        "plan",
    )
    .await
    .unwrap();

    let at = async |days: i64| run_at(&db, &provider, NOW + days * DAY).await;
    assert_eq!(at(0).await, 0);
    assert_eq!(at(6).await, 0);
    assert_eq!(at(7).await, 1);
    assert_eq!(folder_of(&db, "read").await.as_deref(), Some("archive"));
    assert_eq!(why(&db, "read").await.unwrap().steps[0].waited, Some(7));

    // Später gelesen, dann ist auch sie dran.
    set_read(&db, "unread").await;
    assert_eq!(at(9).await, 1);
    for id in ["before", "flagged", "planned"] {
        assert_eq!(folder_of(&db, id).await.as_deref(), Some("inbox"), "{id}");
    }

    // Zurückgelegt bleibt sie liegen.
    let entry = why(&db, "read").await.unwrap();
    undo(&db, ACCOUNT, &[entry.id], op_ids("undo"))
        .await
        .unwrap();
    assert_eq!(at(30).await, 0);
    assert_eq!(folder_of(&db, "read").await.as_deref(), Some("inbox"));
}

#[tokio::test]
async fn waiting_ends_when_the_mail_leaves_or_the_rule_changes() {
    let (db, provider) = ready().await;
    add(&db, "week", &after_week(false)).await;
    for id in ["moved", "kept"] {
        arrive(&db, id, "2026-12-12T08:00:00Z").await;
    }
    assert_eq!(run(&db).await, 0);
    let to = |folder: &str| crate::model::MailAction::Move {
        folder_id: folder.into(),
    };
    for folder in ["f-it", "inbox"] {
        let message = mail(&db, "moved").await;
        mail_ops::queue_action(&db, ACCOUNT, &[message], &to(folder), op_ids("hand"))
            .await
            .unwrap();
        run(&db).await;
    }
    // Solange sie pausiert, wartet die andere weiter.
    db::enable_mail_rule(&db, ACCOUNT, "week", false)
        .await
        .unwrap();
    assert_eq!(run_at(&db, &provider, NOW + 8 * DAY).await, 0);
    db::enable_mail_rule(&db, ACCOUNT, "week", true)
        .await
        .unwrap();
    assert_eq!(run_at(&db, &provider, NOW + 8 * DAY).await, 1);
    assert_eq!(folder_of(&db, "moved").await.as_deref(), Some("inbox"));

    arrive(&db, "next", "2026-12-13T08:00:00Z").await;
    run(&db).await;
    let now = all_from_example_org(vec![RuleAction::Archive]);
    db::update_mail_rule(&db, ACCOUNT, "week", "week", &now)
        .await
        .unwrap();
    db::update_mail_rule(&db, ACCOUNT, "week", "week", &after_week(false))
        .await
        .unwrap();
    assert_eq!(run_at(&db, &provider, NOW + 30 * DAY).await, 0);
}

#[tokio::test]
async fn tidying_respects_the_waiting_time() {
    let (db, _) = setup().await;
    add(&db, "week", &after_week(true)).await;
    for (id, at) in [
        ("old", "2026-12-01T08:00:00Z"),
        ("old-unread", "2026-12-01T08:00:00Z"),
        ("young", "2026-12-11T08:00:00Z"),
    ] {
        arrive(&db, id, at).await;
    }
    set_read(&db, "old").await;
    set_read(&db, "young").await;
    assert_eq!(tidy(&db, "run").await, 1);
    assert_eq!(folder_of(&db, "old").await.as_deref(), Some("archive"));
}
