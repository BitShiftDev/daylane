//! Eigene Labels anlegen, umbenennen, einfärben, ausblenden und löschen, auch samt denen
//! darunter, mit Abbrüchen mittendrin und gleichzeitig mit anderem. Gmail ist nachgebaut
//! (`google::test_server`), Labels und Mails sind erfunden.

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::Duration;

use serde_json::{Value, json};
use tokio::time::timeout;
use wiremock::matchers::path_regex;
use wiremock::{Mock, Request, ResponseTemplate};

use super::gmail_actions_tests::{
    act, asked, assert_settled, label, own_labels_of, place, refuse_changes, sending, sent,
    slow_down,
};
use super::gmail_comparison_tests::synced;
use super::gmail_label_lists_tests::{field, labeled, name_labels};
use super::google_tests::Setup;
use super::*;
use crate::google::test_server::refusal;
use crate::model::{LabelEdit, LabelVisibility, NewLabel};

/// Drei Ebenen, dazu ein Name mit ähnlichem Anfang und einer in anderer Schreibweise.
const TREE: [(&str, &str); 6] = [
    ("Label_1", "Verein"),
    ("Label_2", "Verein/Chor"),
    ("Label_3", "Verein/Chor/Noten"),
    ("Label_4", "verein/Fest"),
    ("Label_5", "Vereinsheim"),
    ("Label_6", "Reise"),
];

async fn with_tree(test: &str) -> Setup {
    let setup = Setup::new(test).await;
    name_labels(&setup.gmail, &TREE);
    setup
}

fn new_label(parent_id: Option<&str>, name: &str) -> NewLabel {
    let label = json!({
        "place": { "parentId": parent_id, "name": name },
        "color": null, "sidebar": "show", "inLists": true,
    });
    serde_json::from_value(label).unwrap()
}

fn edit(edit: Value) -> LabelEdit {
    serde_json::from_value(edit).unwrap()
}

fn rename(former: &str, parent_id: Option<&str>, name: &str) -> LabelEdit {
    edit(json!({ "formerName": former, "place": { "parentId": parent_id, "name": name } }))
}

async fn create(account: &AccountState, label: NewLabel) -> CommandResult<String> {
    account.create_label(&label).await
}

async fn change(account: &AccountState, id: &str, edit: LabelEdit) -> CommandResult<()> {
    account.change_label(id, &edit).await
}

/// Namen und IDs der Labels, wie die Oberfläche sie bekommt, nach Name.
async fn local(account: &AccountState) -> Vec<String> {
    let names = field(account, "name").await;
    let ids = field(account, "id").await;
    let both = names.iter().zip(&ids);
    let mut labels: Vec<_> = both
        .map(|(name, id)| format!("{} {}", name.as_str().unwrap(), id.as_str().unwrap()))
        .collect();
    labels.sort();
    labels
}

/// Lokal steht, was bei Gmail steht, und der nächste Abruf ändert daran nichts.
async fn assert_same(setup: &Setup, account: &AccountState) {
    let at_gmail = setup.gmail.own_labels();
    assert_eq!(local(account).await, at_gmail);
    let sync = account.sync_mail_now().await.unwrap();
    assert_eq!(sync.summary.messages_changed, 0);
    assert_eq!(local(account).await, at_gmail);
}

fn refused(result: CommandResult<impl std::fmt::Debug>) -> (ErrorKind, String) {
    let error = result.unwrap_err();
    (error.kind, error.message)
}

fn invalid(message: &str) -> (ErrorKind, String) {
    (ErrorKind::Invalid, message.to_owned())
}

/// Lehnt Anfragen ab, die so heißen wie `what`.
fn refuse(setup: &Setup, what: &'static str, status: u16) {
    setup.gmail.mailbox().refuse = Some(Box::new(move |asked| {
        (asked == what).then(|| refusal(status, "erfunden"))
    }));
}

fn refuse_nothing(setup: &Setup) {
    setup.gmail.mailbox().refuse = None;
}

// ---------- Anlegen ----------

#[tokio::test]
async fn new_labels_appear_at_once_and_can_be_given() {
    let setup = with_tree("gmail-label-neu").await;
    let gmail = &setup.gmail;
    gmail.add("m-1", &["INBOX"]);
    let account = synced(&setup).await;

    let colored = NewLabel {
        color: serde_json::from_value(
            json!({ "textColor": "#ffffff", "backgroundColor": "#16a765" }),
        )
        .unwrap(),
        sidebar: LabelVisibility::ShowIfUnread,
        in_lists: false,
        ..new_label(None, "  Ämter  ")
    };
    for (label, name) in [
        (colored, "Ämter"),
        (new_label(Some("Label_2"), "Proben"), "Verein/Chor/Proben"),
        (
            new_label(Some("Label_6"), "2027/Lissabon"),
            "Reise/2027/Lissabon",
        ),
        // Das Label darüber muss es nicht geben.
        (new_label(None, "Haus/Garten"), "Haus/Garten"),
        // So lang, wie es geht.
        (new_label(None, &"ä".repeat(225)), &"ä".repeat(225)),
    ] {
        let id = create(&account, label).await.unwrap();
        assert!(gmail.own_labels().contains(&format!("{name} {id}")));
        assert_same(&setup, &account).await;
    }
    assert_eq!(
        gmail.take_label_changes()[0],
        format!(
            "POST {}",
            json!({
                "name": "Ämter", "labelListVisibility": "labelShowIfUnread",
                "messageListVisibility": "hide",
                "color": { "textColor": "#ffffff", "backgroundColor": "#16a765" },
            })
        )
    );
    let labels = serde_json::to_value(account.own_labels().await.unwrap()).unwrap();
    let mut labels = labels.as_array().unwrap().iter();
    let created = labels.find(|label| label["name"] == "Ämter").unwrap();
    for (field, expected) in [
        ("sidebar", json!("showIfUnread")),
        ("inLists", json!(false)),
        ("textColor", json!("#ffffff")),
        ("backgroundColor", json!("#16a765")),
    ] {
        assert_eq!(created[field], expected, "{field}");
    }

    // Die Mail bekommt es gleich.
    let id = created["id"].as_str().unwrap();
    let given = act(&account, "INBOX", &["m-1"], &label(&[id], &[], None)).await;
    assert_eq!(given.unwrap(), 1);
    assert_eq!(sent(&account).await, 1);
    assert_eq!(own_labels_of(&setup, "m-1").await, [id]);
    assert_settled(&setup, &account, &["m-1"]).await;
    setup.pair.close().await;
}

#[tokio::test]
async fn names_that_do_not_work_are_refused_with_a_reason() {
    let setup = with_tree("gmail-label-namen").await;
    let account = synced(&setup).await;
    let before = local(&account).await;
    let taken = texts::labels::name_taken();
    for (parent, name, reason) in [
        (None, "  ", texts::labels::no_name()),
        (None, "Haus//Garten", texts::labels::empty_level()),
        (None, "Haus/ /Garten", texts::labels::empty_level()),
        (None, "Haus/", texts::labels::empty_level()),
        (None, "Ha\nus", texts::labels::name_invalid()),
        (None, &"ä".repeat(226), texts::labels::name_too_long()),
        // Es zählen alle Ebenen.
        (
            Some("Label_1"),
            &"x".repeat(219),
            texts::labels::name_too_long(),
        ),
        (None, "reise", taken),
        (Some("Label_1"), "CHOR", taken),
        (None, "Verein / Chor", taken),
        (None, "inbox", texts::labels::name_reserved()),
    ] {
        let created = create(&account, new_label(parent, name)).await;
        assert_eq!(refused(created), invalid(reason), "{name}");
        if parent.is_none() && name != "reise" {
            let renamed = change(&account, "Label_6", rename("Reise", parent, name));
            assert_eq!(refused(renamed.await), invalid(reason), "{name}");
        }
    }
    assert!(setup.gmail.take_label_changes().is_empty());

    // Diesen kennt nur Gmail als vergeben.
    let reason = invalid(texts::labels::name_refused());
    let created = create(&account, new_label(None, "chats")).await;
    assert_eq!(refused(created), reason);
    let renamed = change(&account, "Label_1", rename("Verein", None, "Chats"));
    assert_eq!(refused(renamed.await), reason);
    // Und dieser entstand im selben Augenblick im Browser.
    refuse(&setup, "POST labels", 409);
    let created = create(&account, new_label(None, "Haus")).await;
    assert_eq!(refused(created), invalid(taken));
    refuse_nothing(&setup);

    let gone = (ErrorKind::NotFound, texts::folders::label_gone().to_owned());
    let created = create(&account, new_label(Some("Label_9"), "Haus"));
    assert_eq!(refused(created.await), gone);
    assert_eq!(local(&account).await, before);
    assert_same(&setup, &account).await;
    setup.pair.close().await;
}

#[tokio::test]
async fn a_lost_answer_never_makes_two_labels() {
    let setup = with_tree("gmail-label-antwort-weg").await;
    let account = synced(&setup).await;
    setup.gmail.mailbox().rewrite = Some(Box::new(|asked, answer| match asked {
        "POST labels" => refusal(503, "backendError"),
        _ => answer,
    }));
    // Daylane sieht gleich nach und findet es.
    let id = create(&account, new_label(None, "Haus")).await.unwrap();
    assert!(local(&account).await.contains(&format!("Haus {id}")));

    // Hier kommt auch die Liste nicht mehr.
    let asked_lists = AtomicUsize::new(0);
    setup.gmail.mailbox().rewrite = Some(Box::new(move |asked, answer| {
        let is_late = asked == "labels" && asked_lists.fetch_add(1, Relaxed) > 0;
        if asked == "POST labels" || is_late {
            refusal(503, "backendError")
        } else {
            answer
        }
    }));
    let created = create(&account, new_label(None, "Garten")).await;
    assert_eq!(refused(created).0, ErrorKind::Unavailable);
    setup.gmail.mailbox().rewrite = None;
    account.sync_mail_now().await.unwrap();
    let mut found = local(&account).await;
    found.retain(|label| label.starts_with("Garten "));
    assert_eq!(found.len(), 1);
    // Noch einmal anlegen geht nicht.
    let again = create(&account, new_label(None, "Garten")).await;
    assert_eq!(refused(again), invalid(texts::labels::name_taken()));
    assert_same(&setup, &account).await;
    setup.pair.close().await;
}

// ---------- Ändern ----------

#[tokio::test]
async fn a_new_name_reaches_every_level_whether_gmail_helps_or_not() {
    for (renames_below, test) in [(false, "gmail-label-allein"), (true, "gmail-label-mit")] {
        let setup = with_tree(test).await;
        setup.gmail.mailbox().renames_below = renames_below;
        setup.gmail.add("m-1", &["INBOX", "Label_3"]);
        let account = synced(&setup).await;

        let renamed = change(&account, "Label_1", rename("Verein", None, "Klub"));
        renamed.await.unwrap();
        let tree = [
            "Klub Label_1",
            "Klub/Chor Label_2",
            "Klub/Chor/Noten Label_3",
            "Klub/Fest Label_4",
            "Reise Label_6",
            "Vereinsheim Label_5",
        ];
        assert_eq!(setup.gmail.own_labels(), tree);
        let changes = setup.gmail.take_label_changes();
        assert_eq!(changes[0], r#"PATCH Label_1 {"name":"Klub"}"#);
        // „verein/Fest“ nahm das nachgebaute Gmail nicht mit.
        assert_eq!(changes.len(), if renames_below { 2 } else { 4 });
        assert_same(&setup, &account).await;

        // Umhängen samt dem, was darunter liegt, und zurück auf die oberste Ebene.
        let moved = rename("Klub/Chor", Some("Label_6"), "Chor");
        change(&account, "Label_2", moved).await.unwrap();
        let names = setup.gmail.own_labels();
        assert!(
            names.contains(&"Reise/Chor/Noten Label_3".to_owned()),
            "{names:?}"
        );
        let moved = rename("Reise/Chor", None, "Chor");
        change(&account, "Label_2", moved).await.unwrap();
        let names = setup.gmail.own_labels();
        assert!(
            names.contains(&"Chor/Noten Label_3".to_owned()),
            "{names:?}"
        );
        // Nur die Schreibweise.
        let respelled = rename("Chor", None, "CHOR");
        change(&account, "Label_2", respelled).await.unwrap();
        let names = setup.gmail.own_labels();
        assert!(
            names.contains(&"CHOR/Noten Label_3".to_owned()),
            "{names:?}"
        );

        assert_eq!(own_labels_of(&setup, "m-1").await, ["Label_3"]);
        assert_same(&setup, &account).await;
        setup.pair.close().await;
    }
}

#[tokio::test]
async fn a_name_that_would_collide_or_loop_changes_nothing() {
    let setup = with_tree("gmail-label-kollision").await;
    let other = ("Label_7".to_owned(), "Klub/Fest".to_owned());
    setup.gmail.mailbox().labels.push(other);
    let account = synced(&setup).await;
    let long = "x".repeat(215);
    for (parent, name, reason) in [
        (None, "Reise", texts::labels::name_taken()),
        (None, "klub", texts::labels::name_below_taken()),
        (None, long.as_str(), texts::labels::name_too_long()),
        (Some("Label_1"), "Verein", texts::labels::below_itself()),
        (Some("Label_2"), "Verein", texts::labels::below_itself()),
        (None, "Verein/Neu", texts::labels::below_itself()),
    ] {
        let renamed = change(&account, "Label_1", rename("Verein", parent, name));
        assert_eq!(refused(renamed.await), invalid(reason), "{name}");
    }
    let fixed = change(&account, "INBOX", rename("INBOX", None, "Eingang"));
    assert_eq!(refused(fixed.await), invalid(texts::labels::fixed()));
    assert!(setup.gmail.take_label_changes().is_empty());
    assert_same(&setup, &account).await;
    setup.pair.close().await;
}

#[tokio::test]
async fn renaming_goes_on_where_it_broke_off() {
    let setup = with_tree("gmail-label-abbruch").await;
    let account = synced(&setup).await;
    let step = rename("Verein", None, "Klub");
    refuse(&setup, "PATCH labels/Label_3", 503);
    let renamed = change(&account, "Label_1", step.clone()).await;
    let unfinished = (
        ErrorKind::Unavailable,
        texts::labels::renamed_partly().to_owned(),
    );
    assert_eq!(refused(renamed), unfinished);
    let halfway = setup.gmail.own_labels();
    assert!(
        halfway.contains(&"Klub/Chor Label_2".to_owned()),
        "{halfway:?}"
    );
    assert!(halfway.contains(&"Verein/Chor/Noten Label_3".to_owned()));
    assert_same(&setup, &account).await;

    // Noch einmal dasselbe, und wieder kommt etwas dazwischen.
    let renamed = change(&account, "Label_1", step.clone()).await;
    assert_eq!(refused(renamed), unfinished);
    refuse_nothing(&setup);
    setup.gmail.take_label_changes();
    change(&account, "Label_1", step.clone()).await.unwrap();
    assert_eq!(
        setup.gmail.take_label_changes(),
        [
            r#"PATCH Label_3 {"name":"Klub/Chor/Noten"}"#,
            r#"PATCH Label_4 {"name":"Klub/Fest"}"#,
        ]
    );
    assert_same(&setup, &account).await;

    // Entsteht danach ein neues „Verein“, gehört dem, was darunter liegt.
    let others = [("Label_8", "Verein"), ("Label_9", "Verein/Kasse")];
    let others = others.map(|(id, name)| (id.to_owned(), name.to_owned()));
    setup.gmail.mailbox().labels.extend(others);
    change(&account, "Label_1", step.clone()).await.unwrap();
    assert!(setup.gmail.take_label_changes().is_empty());
    assert_same(&setup, &account).await;
    setup.pair.close().await;
}

#[tokio::test]
async fn a_short_pause_does_not_interrupt_but_a_long_one_does() {
    let setup = with_tree("gmail-label-pause").await;
    let account = synced(&setup).await;
    let throttle = |times: usize, seconds: &'static str| {
        let left = AtomicUsize::new(times);
        setup.gmail.mailbox().refuse = Some(Box::new(move |asked| {
            let is_due = asked == "PATCH labels/Label_2"
                && left
                    .try_update(Relaxed, Relaxed, |n| n.checked_sub(1))
                    .is_ok();
            is_due.then(|| refusal(429, "rateLimitExceeded").insert_header("retry-after", seconds))
        }));
    };
    throttle(1, "1");
    let step = rename("Verein", None, "Klub");
    change(&account, "Label_1", step).await.unwrap();
    assert_same(&setup, &account).await;

    throttle(1, "3600");
    let step = rename("Klub", None, "Verein");
    let renamed = change(&account, "Label_1", step);
    let (kind, message) = refused(timeout(Duration::from_secs(5), renamed).await.unwrap());
    assert_eq!(kind, ErrorKind::Network);
    assert_eq!(message, texts::labels::renamed_partly());
    assert_eq!(local(&account).await, setup.gmail.own_labels());
    setup.pair.close().await;
}

#[tokio::test]
async fn only_what_someone_changed_reaches_gmail() {
    let setup = with_tree("gmail-label-farbe").await;
    let gmail = &setup.gmail;
    let account = synced(&setup).await;
    let blue = json!({ "textColor": "#ffffff", "backgroundColor": "#285bac" });
    for (edit, request) in [
        (
            edit(json!({ "color": blue })),
            Some(json!({ "color": blue })),
        ),
        (edit(json!({ "color": blue })), None),
        (
            edit(json!({ "sidebar": "hide" })),
            Some(json!({ "labelListVisibility": "labelHide" })),
        ),
        (
            edit(json!({ "sidebar": "show", "inLists": false })),
            Some(json!({ "labelListVisibility": "labelShow", "messageListVisibility": "hide" })),
        ),
        (
            edit(json!({ "removesColor": true })),
            Some(json!({ "color": null })),
        ),
        (
            edit(json!({ "removesColor": true, "sidebar": "show" })),
            None,
        ),
    ] {
        // Im Browser gab ihm inzwischen jemand einen anderen Namen; der bleibt.
        gmail.mailbox().labels[5].1.push('n');
        change(&account, "Label_6", edit).await.unwrap();
        let request = request.map(|body| format!("PATCH Label_6 {body}"));
        assert_eq!(gmail.take_label_changes(), Vec::from_iter(request));
        assert_same(&setup, &account).await;
    }
    let reisen = serde_json::to_value(&account.own_labels().await.unwrap()[0]).unwrap();
    assert_eq!(reisen["name"], "Reisennnnnn");
    assert_eq!(reisen["backgroundColor"], Value::Null);
    assert_eq!(
        (&reisen["sidebar"], &reisen["inLists"]),
        (&json!("show"), &json!(false))
    );

    let foreign = json!({ "textColor": "#ffffff", "backgroundColor": "#123456" });
    let changed = change(&account, "Label_6", edit(json!({ "color": foreign })));
    assert_eq!(
        refused(changed.await),
        invalid(texts::labels::color_unknown())
    );

    // Lässt Gmail die Farbe stehen, erfährt es, wer sie weghaben wollte.
    gmail.mailbox().rewrite = Some(Box::new(|asked, answer| match asked {
        "PATCH labels/Label_1" => ResponseTemplate::new(200).set_body_json(json!({
            "id": "Label_1", "name": "Verein",
            "color": { "textColor": "#ffffff", "backgroundColor": "#16a765" },
        })),
        _ => answer,
    }));
    let changed = change(&account, "Label_1", edit(json!({ "removesColor": true })));
    assert_eq!(refused(changed.await), invalid(texts::labels::color_kept()));
    setup.pair.close().await;
}

// ---------- Löschen ----------

#[tokio::test]
async fn deleting_takes_the_labels_below_and_leaves_the_mails() {
    let setup = with_tree("gmail-label-loeschen").await;
    let gmail = &setup.gmail;
    gmail.add("m-1", &["INBOX", "Label_1", "UNREAD"]);
    gmail.add("m-2", &["Label_1", "Label_3", "Label_6"]);
    gmail.add("m-3", &["INBOX"]);
    let account = synced(&setup).await;
    account.sync_folder_locked("Label_1").await.unwrap();
    assert_eq!(labeled(&account, "Label_1").await, ["m-2", "m-1"]);

    // Eine Änderung wartet noch, eine andere hat Gmail abgelehnt.
    refuse_changes(gmail, 1, || refusal(400, "invalidArgument"));
    act(
        &account,
        "INBOX",
        &["m-1"],
        &label(&["Label_2"], &["Label_1"], None),
    )
    .await
    .unwrap();
    super::gmail_actions_tests::send(&account).await;
    let into = label(&["Label_1"], &[], Some("#archive"));
    act(&account, "INBOX", &["m-3"], &into).await.unwrap();

    let loss = account.label_loss("Label_1").await.unwrap();
    assert_eq!(
        serde_json::to_value(&loss).unwrap(),
        json!({ "mails": 2, "below": ["Label_2", "Label_3", "Label_4"] })
    );
    gmail.take_label_changes();
    account.delete_label("Label_1", &loss.below).await.unwrap();
    assert_eq!(
        gmail.take_label_changes(),
        [
            "DELETE Label_3",
            "DELETE Label_2",
            "DELETE Label_4",
            "DELETE Label_1",
        ]
    );
    assert_eq!(gmail.own_labels(), ["Reise Label_6", "Vereinsheim Label_5"]);
    // Das Label war offen: Seine Liste ist leer, und nachzuladen gibt es dort nichts.
    assert!(labeled(&account, "Label_1").await.is_empty());
    assert!(account.sync_folder_locked("Label_1").await.is_err());
    assert_eq!(own_labels_of(&setup, "m-2").await, ["Label_6"]);

    // Was die wartenden Änderungen sonst noch wollten, gilt.
    assert_eq!(place(&setup, "m-3").await, "#archive gelesen notFlagged");
    assert_eq!(sent(&account).await, 1);
    assert_settled(&setup, &account, &["m-1", "m-2", "m-3"]).await;
    assert_same(&setup, &account).await;
    setup.pair.close().await;
}

#[tokio::test]
async fn deleting_stops_when_more_would_go_and_goes_on_where_it_broke_off() {
    let setup = with_tree("gmail-label-loeschen-abbruch").await;
    let gmail = &setup.gmail;
    let account = synced(&setup).await;
    let below = account.label_loss("Label_1").await.unwrap().below;

    // Nach der Rückfrage entsteht im Browser noch eines darunter.
    let added = ("Label_7".to_owned(), "Verein/Kasse".to_owned());
    gmail.mailbox().labels.push(added);
    let deleted = account.delete_label("Label_1", &below).await;
    assert_eq!(refused(deleted), invalid(texts::labels::more_below()));
    assert!(gmail.take_label_changes().is_empty());
    gmail.delete_label("Label_7");

    refuse(&setup, "DELETE labels/Label_4", 503);
    let deleted = account.delete_label("Label_1", &below).await;
    let message = texts::labels::deleted_partly().to_owned();
    assert_eq!(refused(deleted), (ErrorKind::Unavailable, message));
    assert_same(&setup, &account).await;
    assert!(gmail.own_labels().contains(&"Verein Label_1".to_owned()));
    refuse_nothing(&setup);

    // Derselbe Schritt noch einmal; eines davon löschte inzwischen jemand im Browser.
    gmail.delete_label("Label_4");
    account.delete_label("Label_1", &below).await.unwrap();
    assert_eq!(gmail.own_labels(), ["Reise Label_6", "Vereinsheim Label_5"]);
    assert_same(&setup, &account).await;

    // Im selben Augenblick und schon vorher im Browser gelöscht.
    refuse(&setup, "DELETE labels/Label_5", 404);
    account.delete_label("Label_5", &[]).await.unwrap();
    assert_eq!(local(&account).await, ["Reise Label_6"]);
    refuse_nothing(&setup);
    gmail.delete_label("Label_5");
    gmail.delete_label("Label_6");
    account.delete_label("Label_6", &[]).await.unwrap();
    assert!(local(&account).await.is_empty());
    let gone = (ErrorKind::NotFound, texts::folders::label_gone().to_owned());
    assert_eq!(refused(account.label_loss("Label_6").await), gone);
    let changed = change(&account, "Label_6", edit(json!({ "sidebar": "hide" })));
    assert_eq!(refused(changed.await), gone);
    setup.pair.close().await;
}

// ---------- Gleichzeitig mit anderem ----------

#[tokio::test]
async fn labels_change_while_everything_else_runs() {
    let setup = with_tree("gmail-label-gleichzeitig").await;
    let gmail = &setup.gmail;
    gmail.fill("m", 30, &["INBOX", "UNREAD", "Label_1"]);
    gmail.fill("n", 30, &["UNREAD", "Label_2", "Label_6"]);
    let account = synced(&setup).await;
    for id in ["Label_1", "Label_2", "Label_6"] {
        account.sync_folder_locked(id).await.unwrap();
    }

    // Gmail kennt die Änderungen nicht mehr: Der Vergleich liest Liste um Liste, dazwischen
    // ändern sich Labels, und daneben gehen eigene Änderungen hinaus.
    gmail.unlabel("m-1", &["Label_1"]);
    gmail.expire();
    account.sync_mail_now().await.unwrap();
    for _ in 0..12 {
        account.next_comparison_section().await.unwrap().unwrap();
    }
    slow_down(gmail, "modify");
    for (folder, id, given) in [("INBOX", "m-2", "Label_6"), ("#archive", "n-1", "Label_1")] {
        let give = label(&[given], &[], None);
        assert_eq!(act(&account, folder, &[id], &give).await.unwrap(), 1);
    }
    let outbox = sending(&account);
    asked(gmail, "modify").await;
    let syncing = {
        let account = account.clone();
        tokio::spawn(async move { account.sync_mail_now().await.unwrap() })
    };
    let (renamed, deleted) = tokio::join!(
        change(
            &account,
            "Label_1",
            edit(json!({
                "formerName": "Verein", "place": { "parentId": null, "name": "Klub" },
            }))
        ),
        account.delete_label("Label_6", &[]),
    );
    renamed.unwrap();
    deleted.unwrap();
    outbox.await.unwrap();
    syncing.await.unwrap();
    gmail.mailbox().rewrite = None;
    sent(&account).await;
    setup.compare(&account).await;
    account.sync_mail_now().await.unwrap();

    assert_same(&setup, &account).await;
    assert_eq!(field(&account, "name").await[0], "Klub");
    assert_eq!(labeled(&account, "Label_1").await.len(), 30);
    assert!(labeled(&account, "Label_6").await.is_empty());
    let unread = field(&account, "unreadCount").await;
    assert_eq!(unread[..2], [json!(30), json!(30)]);
    let ids: Vec<String> = (1..=30)
        .flat_map(|n| [format!("m-{n}"), format!("n-{n}")])
        .collect();
    let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
    assert_settled(&setup, &account, &ids).await;
    setup.pair.close().await;
}

// ---------- Grenzen ----------

#[tokio::test]
async fn labels_need_gmail_and_a_connection() {
    let setup = with_tree("gmail-label-grenzen").await;
    let account = synced(&setup).await;
    let microsoft = setup.pair.account(&setup.pair.a);
    let created = create(&microsoft, new_label(None, "Haus")).await;
    assert_eq!(refused(created).0, ErrorKind::Invalid);

    let before = local(&account).await;
    let broken = |_: &Request| std::io::Error::from(std::io::ErrorKind::ConnectionReset);
    Mock::given(path_regex("^/gmail/"))
        .respond_with_err(broken)
        .with_priority(1)
        .mount(&setup.google)
        .await;
    let offline = (ErrorKind::Network, texts::labels::only_online().to_owned());
    let created = create(&account, new_label(None, "Haus")).await;
    assert_eq!(refused(created), offline);
    assert_eq!(refused(account.label_loss("Label_1").await), offline);
    assert_eq!(refused(account.delete_label("Label_1", &[]).await), offline);
    assert_eq!(local(&account).await, before);
    setup.pair.close().await;
}

/// Die Oberfläche bietet nur Farben an, die Gmail annimmt (`label-colors.ts`).
#[test]
fn every_offered_color_is_one_of_gmail() {
    let file =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/app/features/mail/label-colors.ts");
    let source = std::fs::read_to_string(file).unwrap();
    let hexes: Vec<&str> = source
        .match_indices("\"#")
        .map(|(at, _)| &source[at + 1..at + 8])
        .collect();
    assert!(hexes.len() >= 30, "{hexes:?}");
    for hex in hexes {
        assert!(crate::google::labels::PALETTE.contains(&hex), "{hex}");
    }
}
