//! Eigene Änderungen an Mailordnern: was beim Anbieter und lokal ankommt und
//! was dabei mit den Regeln geschieht.

use super::folder_ops::{FolderError, Trashed, create, delete_forever, rename, restore, trash};
use super::rules::rule_targets;
use super::*;
use crate::graph::scripted::{Fault, ScriptedProvider};
use crate::model::{MailAction, Recipient};
use crate::rules::{Condition, Definition, RuleAction, TextMatch};
use crate::texts::tests_support::in_english;

const ACCOUNT: &str = "acc-1";

/// Posteingang, Papierkorb und „Projekte“ mit dem Unterordner „Umbau“; je
/// eine Mail liegt im Posteingang (`m-in`) und in „Umbau“ (`m-umbau`).
async fn setup() -> (Db, ScriptedProvider) {
    let db = db::open_in_memory().await;
    db::upsert_account(&db, ACCOUNT, "alex.neumann@example.org", None)
        .await
        .unwrap();
    let provider = ScriptedProvider::default();
    let mut conn = db.acquire().await.unwrap();
    for (id, parent, name) in [
        ("inbox", "root", "Posteingang"),
        ("trash", "root", "Gelöschte Elemente"),
        ("projects", "root", "Projekte"),
        ("rebuild", "projects", "Umbau"),
    ] {
        let folder = folder(id, parent, name);
        db::upsert_folder(&mut conn, ACCOUNT, &folder)
            .await
            .unwrap();
        provider.put_folder(folder);
    }
    for (id, folder) in [("m-in", "inbox"), ("m-umbau", "rebuild")] {
        let message = Message {
            id: id.into(),
            folder_id: folder.into(),
            from: Some(Recipient {
                name: None,
                address: Some("it@example.org".into()),
            }),
            received_at: Some("2026-12-01T08:00:00Z".into()),
            ..Message::default()
        };
        db::upsert_message(&mut conn, ACCOUNT, &message)
            .await
            .unwrap();
    }
    drop(conn);
    for (role, id) in [("inbox", "inbox"), ("deleteditems", "trash")] {
        db::set_well_known_folder(&db, ACCOUNT, role, id)
            .await
            .unwrap();
    }
    (db, provider)
}

fn folder(id: &str, parent: &str, name: &str) -> MailFolder {
    MailFolder {
        id: id.into(),
        parent_id: Some(parent.into()),
        display_name: Some(name.into()),
        ..MailFolder::default()
    }
}

/// Name und Elternordner in der lokalen Datenbank.
async fn local(db: &Db, id: &str) -> Option<(String, String)> {
    db::list_folders(db, ACCOUNT)
        .await
        .unwrap()
        .into_iter()
        .find(|f| f.id == id)
        .map(|f| (f.display_name.unwrap(), f.parent_id.unwrap()))
}

fn place(name: &str, parent: &str) -> Option<(String, String)> {
    Some((name.into(), parent.into()))
}

fn conflict() -> ProviderError {
    ProviderError::Conflict("ErrorFolderExists".into())
}

#[track_caller]
fn check_invalid<T: std::fmt::Debug>(result: Result<T, FolderError>, part: &str) {
    match result {
        Err(FolderError::Invalid(message)) => assert!(message.contains(part), "{message}"),
        other => panic!("{other:?}"),
    }
}

/// Was eine Regel sagt, die nach `folder_id` verschiebt.
async fn rule_problem(db: &Db, folder_id: &str) -> Option<String> {
    let definition = Definition {
        version: 1,
        when: Condition::From {
            matching: TextMatch::Domain,
            values: vec!["example.org".into()],
        },
        actions: vec![RuleAction::Move {
            folder_id: folder_id.into(),
        }],
        stop: false,
        wait: None,
    };
    let targets = rule_targets(db, ACCOUNT).await.unwrap();
    definition.problem(&targets)
}

#[tokio::test]
async fn creates_folders_on_top_and_below_others() {
    let (db, provider) = setup().await;

    let top = create(&db, &provider, ACCOUNT, None, "  Rechnungen ")
        .await
        .unwrap();
    let below = create(&db, &provider, ACCOUNT, Some("projects"), "Garten")
        .await
        .unwrap();

    assert_eq!(local(&db, &top.id).await, place("Rechnungen", "root"));
    assert_eq!(local(&db, &below.id).await, place("Garten", "projects"));
    assert_eq!(
        provider.remote_folder(&below.id),
        place("Garten", "projects")
    );
}

#[tokio::test]
async fn rejects_names_before_asking_the_provider() {
    let (db, provider) = setup().await;

    check_invalid(
        create(&db, &provider, ACCOUNT, None, " ").await,
        "braucht einen Namen",
    );
    check_invalid(
        create(&db, &provider, ACCOUNT, None, &"x".repeat(256)).await,
        "zu lang",
    );
    check_invalid(
        create(&db, &provider, ACCOUNT, None, "a\nb").await,
        "nicht erlaubt",
    );
    check_invalid(
        create(&db, &provider, ACCOUNT, None, "projekte").await,
        "schon einen Ordner",
    );
    check_invalid(
        create(&db, &provider, ACCOUNT, Some("trash"), "Neu").await,
        "Gelöschte Elemente",
    );
    // Unter einem anderen Ordner ist derselbe Name frei.
    create(&db, &provider, ACCOUNT, Some("projects"), "Projekte")
        .await
        .unwrap();
    assert_eq!(provider.count("create_mail_folder"), 1);
}

#[tokio::test]
async fn says_when_the_provider_knows_the_name_already() {
    let (db, provider) = setup().await;
    provider.put_folder(folder("elsewhere", "root", "Rechnungen"));

    check_invalid(
        create(&db, &provider, ACCOUNT, None, "Rechnungen").await,
        "schon einen Ordner",
    );
    check_invalid(
        rename(&db, &provider, ACCOUNT, "projects", "Rechnungen").await,
        "schon einen Ordner",
    );
    assert_eq!(local(&db, "projects").await, place("Projekte", "root"));
}

#[tokio::test]
async fn renaming_keeps_rules_working() {
    let (db, provider) = setup().await;

    rename(&db, &provider, ACCOUNT, "projects", "Vorhaben")
        .await
        .unwrap();
    // Nur Groß und Klein zu ändern stößt nicht am eigenen Namen an.
    rename(&db, &provider, ACCOUNT, "projects", "VORHABEN")
        .await
        .unwrap();

    assert_eq!(local(&db, "projects").await, place("VORHABEN", "root"));
    assert_eq!(rule_problem(&db, "projects").await, None);
}

#[tokio::test]
async fn standard_folders_stay_as_they_are() {
    let (db, provider) = setup().await;
    let archive = folder("archive", "projects", "Archiv");
    db::upsert_folder(&mut db.acquire().await.unwrap(), ACCOUNT, &archive)
        .await
        .unwrap();
    db::set_well_known_folder(&db, ACCOUNT, "archive", "archive")
        .await
        .unwrap();

    check_invalid(
        rename(&db, &provider, ACCOUNT, "inbox", "Neu").await,
        "gehört fest",
    );
    check_invalid(
        trash(&db, &provider, ACCOUNT, "archive").await,
        "gehört fest",
    );
    check_invalid(
        trash(&db, &provider, ACCOUNT, "projects").await,
        "liegt ein Ordner",
    );
    assert_eq!(provider.count("move_mail_folder"), 0);
}

#[tokio::test]
async fn messages_name_the_trash_as_the_folder_list_does() {
    let (db, provider) = setup().await;
    let german = trash(&db, &provider, ACCOUNT, "projects").await;
    german.unwrap();
    let _english = in_english();

    // Das Postfach ist deutsch, die Oberfläche englisch.
    check_invalid(
        trash(&db, &provider, ACCOUNT, "projects").await,
        "The folder is already in “Deleted Items”.",
    );
    check_invalid(
        create(&db, &provider, ACCOUNT, Some("trash"), "Neu").await,
        "A folder can’t be created in “Deleted Items”.",
    );
    assert_eq!(
        rule_problem(&db, "projects").await.unwrap(),
        "The target folder is in “Deleted Items”."
    );
}

#[tokio::test]
async fn the_shown_name_of_a_standard_folder_is_taken_too() {
    let (db, provider) = setup().await;
    let english = folder("sent", "root", "Sent");
    db::upsert_folder(&mut db.acquire().await.unwrap(), ACCOUNT, &english)
        .await
        .unwrap();
    db::set_well_known_folder(&db, ACCOUNT, "sentitems", "sent")
        .await
        .unwrap();

    for name in ["Sent", "gesendete elemente"] {
        check_invalid(
            create(&db, &provider, ACCOUNT, None, name).await,
            "schon einen Ordner",
        );
    }
    assert_eq!(provider.count("create_mail_folder"), 0);
}

#[tokio::test]
async fn an_unsynced_trash_has_the_name_microsoft_gives_it() {
    let (db, provider) = setup().await;
    let mut conn = db.acquire().await.unwrap();
    db::delete_folder(&mut conn, ACCOUNT, "trash")
        .await
        .unwrap();
    drop(conn);

    let problem = "Der Ordner „Gelöschte Elemente“ ist noch nicht abgeglichen.";
    check_invalid(trash(&db, &provider, ACCOUNT, "projects").await, problem);
    let _english = in_english();
    let problem = "The folder “Deleted Items” hasn’t been synced yet.";
    check_invalid(trash(&db, &provider, ACCOUNT, "projects").await, problem);
}

#[tokio::test]
async fn deleting_moves_to_the_trash_and_halts_rules_until_undone() {
    let (db, provider) = setup().await;

    let origin = trash(&db, &provider, ACCOUNT, "projects").await.unwrap();

    assert_eq!(
        origin,
        Trashed {
            name: "Projekte".into(),
            parent_id: None
        }
    );
    assert_eq!(local(&db, "projects").await, place("Projekte", "trash"));
    // Auch eine Regel, die in den Unterordner verschiebt, hält an.
    for id in ["projects", "rebuild"] {
        let problem = rule_problem(&db, id).await.unwrap();
        assert!(problem.contains("Gelöschte Elemente"), "{problem}");
    }

    restore(&db, &provider, ACCOUNT, "projects", None, &origin.name)
        .await
        .unwrap();

    assert_eq!(local(&db, "projects").await, place("Projekte", "root"));
    assert_eq!(rule_problem(&db, "rebuild").await, None);
    assert!(
        db::get_message(&db, ACCOUNT, "m-umbau")
            .await
            .unwrap()
            .is_some()
    );
}

#[tokio::test]
async fn undo_returns_a_subfolder_to_its_parent() {
    let (db, provider) = setup().await;

    let origin = trash(&db, &provider, ACCOUNT, "rebuild").await.unwrap();
    assert_eq!(origin.parent_id.as_deref(), Some("projects"));
    restore(
        &db,
        &provider,
        ACCOUNT,
        "rebuild",
        origin.parent_id.as_deref(),
        &origin.name,
    )
    .await
    .unwrap();

    assert_eq!(local(&db, "rebuild").await, place("Umbau", "projects"));
}

#[tokio::test]
async fn undo_falls_back_to_the_top_when_the_parent_is_gone() {
    let (db, provider) = setup().await;
    trash(&db, &provider, ACCOUNT, "rebuild").await.unwrap();
    trash(&db, &provider, ACCOUNT, "projects").await.unwrap();

    restore(
        &db,
        &provider,
        ACCOUNT,
        "rebuild",
        Some("projects"),
        "Umbau",
    )
    .await
    .unwrap();

    assert_eq!(local(&db, "rebuild").await, place("Umbau", "root"));
}

#[tokio::test]
async fn a_name_taken_in_the_trash_gets_a_number_and_undo_takes_it_away() {
    let (db, provider) = setup().await;
    provider.put_folder(folder("old", "trash", "Projekte"));
    provider.put_folder(folder("older", "trash", "Projekte (2)"));

    let origin = trash(&db, &provider, ACCOUNT, "projects").await.unwrap();

    assert_eq!(origin.name, "Projekte");
    assert_eq!(local(&db, "projects").await, place("Projekte (3)", "trash"));

    restore(&db, &provider, ACCOUNT, "projects", None, &origin.name)
        .await
        .unwrap();
    assert_eq!(local(&db, "projects").await, place("Projekte", "root"));
}

#[tokio::test]
async fn a_failed_delete_leaves_name_and_place_alone() {
    let (db, provider) = setup().await;
    provider.fault("move_mail_folder", Fault::Fail(conflict()));
    provider.fault(
        "move_mail_folder",
        Fault::Fail(ProviderError::Network("weg".into())),
    );

    let result = trash(&db, &provider, ACCOUNT, "projects").await;

    assert!(matches!(
        result,
        Err(FolderError::Provider(ProviderError::Network(_)))
    ));
    assert_eq!(
        provider.remote_folder("projects"),
        place("Projekte", "root")
    );
    assert_eq!(local(&db, "projects").await, place("Projekte", "root"));
}

#[tokio::test]
async fn deletes_forever_only_from_the_trash() {
    let (db, provider) = setup().await;
    check_invalid(
        delete_forever(&db, &provider, ACCOUNT, "projects").await,
        "nur aus",
    );

    trash(&db, &provider, ACCOUNT, "projects").await.unwrap();
    delete_forever(&db, &provider, ACCOUNT, "projects")
        .await
        .unwrap();

    assert_eq!(provider.remote_folder("projects"), None);
    assert_eq!(local(&db, "projects").await, None);
    assert_eq!(local(&db, "rebuild").await, None);
    let mails = [("m-umbau", false), ("m-in", true)];
    for (id, kept) in mails {
        let message = db::get_message(&db, ACCOUNT, id).await.unwrap();
        assert_eq!(message.is_some(), kept, "{id}");
    }
    assert!(rule_problem(&db, "rebuild").await.is_some());
}

#[tokio::test]
async fn waits_for_moved_mail_before_deleting_forever() {
    let (db, provider) = setup().await;
    trash(&db, &provider, ACCOUNT, "projects").await.unwrap();
    // Lokal liegt die Mail schon im Posteingang, beim Anbieter noch in „Umbau“.
    let message = db::get_message(&db, ACCOUNT, "m-umbau")
        .await
        .unwrap()
        .unwrap();
    mail_ops::queue_action(
        &db,
        ACCOUNT,
        &[message],
        &MailAction::Move {
            folder_id: "inbox".into(),
        },
        || "op-1".into(),
    )
    .await
    .unwrap();

    check_invalid(
        delete_forever(&db, &provider, ACCOUNT, "projects").await,
        "noch nicht beim Anbieter",
    );
    assert_eq!(provider.count("delete_mail_folder"), 0);
}

#[tokio::test]
async fn a_folder_gone_at_the_provider_is_missing() {
    let (db, provider) = setup().await;
    provider.remote_folders.lock().unwrap().remove("projects");

    let result = rename(&db, &provider, ACCOUNT, "projects", "Neu").await;
    assert!(matches!(result, Err(FolderError::Missing)));
    let result = trash(&db, &provider, ACCOUNT, "projects").await;
    assert!(matches!(result, Err(FolderError::Missing)));
}

#[tokio::test]
async fn mail_in_trashed_folders_counts_as_thrown_away() {
    let (db, provider) = setup().await;
    let usual = || db::usual_folder(&db, ACCOUNT, "it@example.org");
    assert_eq!(usual().await.unwrap().as_deref(), Some("rebuild"));

    trash(&db, &provider, ACCOUNT, "projects").await.unwrap();

    assert_eq!(usual().await.unwrap(), None);
}
