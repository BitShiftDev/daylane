//! Eigene Labels geben und nehmen: an einer Mail und an einer ganzen Konversation, beim
//! Verschieben, gleichzeitig mit Änderungen im Browser und wenn es ein Label nicht mehr gibt.
//! Gmail ist nachgebaut (`google::test_server`), die Mails sind erfunden.

use serde_json::{Value, json};
use wiremock::ResponseTemplate;

use super::gmail_actions_tests::{
    act, act_on, asked, assert_settled, label, own_labels_of, place, refuse_changes, retry, send,
    sending, sent, slow_down, to,
};
use super::gmail_changes_tests::changed;
use super::gmail_comparison_tests::synced;
use super::gmail_label_lists_tests::{field, labeled, name_labels, threads};
use super::google_tests::Setup;
use super::pending_changes::ChangeArea;
use super::*;
use crate::google::test_server::refusal;
use crate::model::MailAction;
use crate::sync::mail_ops::Listed;

/// Ein Google-Konto mit den Labels „Verein“, „Reise“ und „Alt“.
async fn with_labels(test: &str) -> Setup {
    let setup = Setup::new(test).await;
    let labels = [
        ("Label_1", "Verein"),
        ("Label_2", "Reise"),
        ("Label_3", "Alt"),
    ];
    name_labels(&setup.gmail, &labels);
    setup
}

/// Platz und eigene Labels einer Mail, wie die Oberfläche sie zeigt.
async fn seen(setup: &Setup, id: &str) -> String {
    let place = place(setup, id).await;
    let place = place.split(' ').next().unwrap();
    format!("{place} {:?}", own_labels_of(setup, id).await).replace('"', "")
}

/// Ungelesene je Label, nach Name: „Alt“, „Reise“, „Verein“.
async fn unread(account: &AccountState) -> Vec<Value> {
    field(account, "unreadCount").await
}

async fn waiting(account: &AccountState) -> Value {
    let changes = account.waiting_changes(ChangeArea::Mail).await.unwrap();
    serde_json::to_value(changes).unwrap()
}

/// Labels einer Mail bei Gmail, der Ordner der Aktion, was Gmail dazu gefragt wird, wie die Mail
/// danach dasteht und was den Schritt rückgängig macht.
type Case = (
    &'static [&'static str],
    &'static str,
    MailAction,
    Value,
    &'static str,
    MailAction,
);

#[tokio::test]
async fn labels_are_given_taken_moved_to_and_undone() {
    let setup = with_labels("gmail-label-geben").await;
    let away = json!(["INBOX", "SPAM", "TRASH"]);
    let into = |label_id: &str| label(&[label_id], &[], Some("#archive"));
    let back = |place| label(&[], &["Label_1"], Some(place));
    let moved = json!({ "addLabelIds": ["Label_1"], "removeLabelIds": away });
    let cases: [Case; 10] = [
        (
            &["INBOX"],
            "INBOX",
            label(&["Label_1"], &[], None),
            json!({ "addLabelIds": ["Label_1"] }),
            "INBOX [Label_1]",
            label(&[], &["Label_1"], None),
        ),
        (
            &["INBOX", "Label_2"],
            "INBOX",
            label(&["Label_1"], &["Label_2"], None),
            json!({ "addLabelIds": ["Label_1"], "removeLabelIds": ["Label_2"] }),
            "INBOX [Label_1]",
            label(&["Label_2"], &["Label_1"], None),
        ),
        // Was schon stimmt, geht nicht hinaus: Hat es inzwischen jemand im Browser geändert,
        // soll es dabei bleiben.
        (
            &["INBOX", "Label_1"],
            "INBOX",
            label(&["Label_1", "Label_2"], &["Label_3"], None),
            json!({ "addLabelIds": ["Label_2"] }),
            "INBOX [Label_1, Label_2]",
            label(&[], &["Label_2"], None),
        ),
        (
            &["INBOX", "UNREAD"],
            "INBOX",
            into("Label_1"),
            moved.clone(),
            "#archive [Label_1]",
            back("INBOX"),
        ),
        // Im Archiv liegt sie schon; nur das Label fehlt.
        (
            &[],
            "#archive",
            into("Label_1"),
            json!({ "addLabelIds": ["Label_1"] }),
            "#archive [Label_1]",
            label(&[], &["Label_1"], None),
        ),
        (
            &["SPAM"],
            "SPAM",
            into("Label_1"),
            moved.clone(),
            "#archive [Label_1]",
            back("SPAM"),
        ),
        (
            &["TRASH"],
            "TRASH",
            into("Label_1"),
            moved.clone(),
            "#archive [Label_1]",
            back("TRASH"),
        ),
        (
            &["SENT"],
            "SENT",
            into("Label_1"),
            json!({ "addLabelIds": ["Label_1"] }),
            "SENT [Label_1]",
            label(&[], &["Label_1"], None),
        ),
        // Aus der Ansicht von „Reise“ in „Verein“.
        (
            &["INBOX", "Label_2", "Label_3"],
            "INBOX",
            label(&["Label_1"], &["Label_2"], Some("#archive")),
            json!({
                "addLabelIds": ["Label_1"],
                "removeLabelIds": ["INBOX", "SPAM", "TRASH", "Label_2"],
            }),
            "#archive [Label_1, Label_3]",
            label(&["Label_2"], &["Label_1"], Some("INBOX")),
        ),
        // Aus der Ansicht eines Labels in den Posteingang.
        (
            &["Label_2"],
            "#archive",
            label(&[], &["Label_2"], Some("INBOX")),
            json!({
                "addLabelIds": ["INBOX"],
                "removeLabelIds": ["SPAM", "TRASH", "Label_2"],
            }),
            "INBOX []",
            label(&["Label_2"], &[], Some("#archive")),
        ),
    ];
    let gmail = &setup.gmail;
    for (n, (labels, ..)) in cases.iter().enumerate() {
        gmail.add(&format!("m-{n}"), labels);
    }
    let account = synced(&setup).await;
    for (n, (labels, folder, action, request, expected, undo)) in cases.iter().enumerate() {
        let id = format!("m-{n}");
        let before = seen(&setup, &id).await;
        gmail.take_requests();
        assert_eq!(act(&account, folder, &[&id], action).await.unwrap(), 1);
        assert_eq!(seen(&setup, &id).await, *expected, "{n}, sofort");
        assert!(gmail.take_requests().is_empty());

        assert_eq!(sent(&account).await, 1);
        assert_eq!(gmail.take_modified(), [(id.clone(), request.clone())]);
        // Davor wird nichts geholt.
        assert_eq!(gmail.take_requests(), [format!("messages/{id}/modify")]);
        assert_eq!(seen(&setup, &id).await, *expected, "{n}, angenommen");
        assert_settled(&setup, &account, &[&id]).await;
        let place = expected.split(' ').next().unwrap();
        assert_eq!(act(&account, place, &[&id], action).await.unwrap(), 0);

        assert_eq!(act(&account, place, &[&id], undo).await.unwrap(), 1);
        assert_eq!(seen(&setup, &id).await, before, "{n}, rückgängig");
        assert_eq!(sent(&account).await, 1);
        let mut labels: Vec<&str> = labels.to_vec();
        labels.sort_unstable();
        assert_eq!(gmail.labels_of(&id).unwrap(), labels);
        assert_settled(&setup, &account, &[&id]).await;
        gmail.take_modified();
    }
    setup.pair.close().await;
}

#[tokio::test]
async fn a_conversation_gets_a_label_as_a_whole_and_loses_it_everywhere() {
    let setup = with_labels("gmail-label-unterhaltung").await;
    let gmail = &setup.gmail;
    gmail.add("frage", &["INBOX", "Label_1"]);
    gmail.reply("frage", "antwort", &["SENT"]);
    gmail.reply("frage", "abgelegt", &["UNREAD"]);
    gmail.reply("frage", "entwurf", &["DRAFT"]);
    gmail.reply("frage", "weg", &["TRASH"]);
    gmail.reply("frage", "spam", &["SPAM"]);
    gmail.reply("frage", "nachtrag", &["INBOX"]);
    let account = synced(&setup).await;
    let all = [
        "frage", "antwort", "abgelegt", "entwurf", "weg", "spam", "nachtrag",
    ];

    // Eine trägt es schon; Papierkorb, Spam und Entwurf bleiben, wie sie sind.
    let give = label(&["Label_1"], &[], None);
    let given = act_on(&account, "INBOX", &["nachtrag"], true, &give).await;
    assert_eq!(given.unwrap(), 3);
    assert_eq!(unread(&account).await, [0, 0, 1]);
    assert_eq!(
        labeled(&account, "Label_1").await,
        ["nachtrag", "abgelegt", "antwort", "frage"]
    );
    // Die Zeile zählt auch den Entwurf.
    let row = [("nachtrag".to_owned(), 5)];
    assert_eq!(threads(&account, "Label_1").await, row);
    assert_eq!(sent(&account).await, 3);
    for id in ["entwurf", "weg", "spam"] {
        assert!(own_labels_of(&setup, id).await.is_empty(), "{id}");
    }
    assert_settled(&setup, &account, &all).await;

    // Rückgängig ändert nur, was sich geändert hat.
    let undo = label(&[], &["Label_1"], None);
    let changed = ["antwort", "abgelegt", "nachtrag"];
    assert_eq!(act(&account, "INBOX", &changed, &undo).await.unwrap(), 3);
    assert_eq!(labeled(&account, "Label_1").await, ["frage"]);
    sent(&account).await;
    assert_settled(&setup, &account, &all).await;

    // Genommen wird es jeder, die es trägt, gleich aus welcher Zeile.
    gmail.take_modified();
    let taken = act_on(&account, "INBOX", &["nachtrag"], true, &undo).await;
    assert_eq!(taken.unwrap(), 1);
    assert!(labeled(&account, "Label_1").await.is_empty());
    sent(&account).await;
    let request = json!({ "removeLabelIds": ["Label_1"] });
    assert_eq!(gmail.take_modified(), [("frage".to_owned(), request)]);
    act(&account, "INBOX", &["frage"], &give).await.unwrap();

    // In der Liste einzelner Mails gilt alles nur der einen.
    act(&account, "INBOX", &["nachtrag"], &give).await.unwrap();
    assert_eq!(labeled(&account, "Label_1").await, ["nachtrag", "frage"]);
    sent(&account).await;

    // Spätere Antworten bekommen es nicht.
    gmail.reply("frage", "neu", &["INBOX"]);
    account.sync_mail_now().await.unwrap();
    assert!(own_labels_of(&setup, "neu").await.is_empty());
    setup.pair.close().await;
}

#[tokio::test]
async fn moving_a_conversation_leaves_own_replies_in_sent_mail() {
    let setup = with_labels("gmail-label-verschieben").await;
    let gmail = &setup.gmail;
    gmail.add("frage", &["INBOX", "Label_2"]);
    gmail.reply("frage", "antwort", &["SENT", "Label_2"]);
    gmail.reply("frage", "an-mich", &["INBOX", "SENT"]);
    gmail.reply("frage", "nachtrag", &["INBOX"]);
    let account = synced(&setup).await;
    for id in ["frage", "nachtrag"] {
        assert!(account.plan_mail(id, "2027-01-04T09:00:00Z").await.unwrap());
    }
    sent(&account).await;

    // Ein Label allein räumt nichts weg.
    let give = label(&["Label_3"], &[], None);
    let given = act_on(&account, "INBOX", &["nachtrag"], true, &give).await;
    assert_eq!(given.unwrap(), 4);
    assert_eq!(setup.count("mail_plan").await, 2);

    let into = label(&["Label_1"], &["Label_2"], Some("#archive"));
    let moved = act_on(&account, "INBOX", &["nachtrag"], true, &into).await;
    assert_eq!(moved.unwrap(), 4);
    assert_eq!(setup.count("mail_plan").await, 0);
    let all = ["frage", "antwort", "an-mich", "nachtrag"];
    for (id, place) in [
        ("frage", "#archive"),
        ("antwort", "SENT"),
        ("an-mich", "SENT"),
        ("nachtrag", "#archive"),
    ] {
        let expected = format!("{place} [Label_1, Label_3]");
        assert_eq!(seen(&setup, id).await, expected);
    }
    // Je Mail geht beides zusammen hinaus.
    gmail.take_modified();
    sent(&account).await;
    let labels = gmail.take_modified();
    let labels = labels
        .iter()
        .filter(|(_, change)| change["addLabelIds"] == json!(["Label_3", "Label_1"]));
    assert_eq!(labels.count(), 4);
    assert_settled(&setup, &account, &all).await;
    setup.pair.close().await;
}

/// Die Zeile einer Konversation in der Ansicht von „Verein“: ihre Mail und die Ordner, denen
/// Verschieben, Archivieren und Löschen gelten.
async fn row(account: &AccountState) -> Option<(String, Vec<String>)> {
    let rows = account.labeled_conversations("Label_1", 10).await.unwrap();
    let mut rows = rows.into_iter().map(|c| {
        let mut folders = c.folder_ids;
        folders.sort_unstable();
        (c.latest.id, folders)
    });
    let row = rows.next();
    assert!(rows.next().is_none());
    row
}

#[tokio::test]
async fn from_a_label_an_action_meets_every_mail_that_carries_it() {
    let into = label(&["Label_2"], &["Label_1"], Some("#archive"));
    // Je Aktion, was sich ändert und wo „frage“, „antwort“, „abgelegt“, „ohne“, „weg“ und „entwurf“ dann
    // stehen.
    let cases = [
        (
            &into,
            4,
            [
                "#archive [Label_2]",
                "SENT [Label_2]",
                "#archive [Label_2]",
                "INBOX [Label_2]",
                "TRASH [Label_1]",
                "DRAFT [Label_1]",
            ],
        ),
        (
            &MailAction::Archive,
            1,
            [
                "#archive [Label_1]",
                "SENT [Label_1]",
                "#archive [Label_1]",
                "INBOX []",
                "TRASH [Label_1]",
                "DRAFT [Label_1]",
            ],
        ),
        (
            &MailAction::Delete,
            3,
            [
                "TRASH [Label_1]",
                "TRASH [Label_1]",
                "TRASH [Label_1]",
                "INBOX []",
                "TRASH [Label_1]",
                "DRAFT [Label_1]",
            ],
        ),
        (
            &to("SPAM"),
            3,
            [
                "SPAM [Label_1]",
                "SPAM [Label_1]",
                "SPAM [Label_1]",
                "INBOX []",
                "TRASH [Label_1]",
                "DRAFT [Label_1]",
            ],
        ),
    ];
    let all = ["frage", "antwort", "abgelegt", "ohne", "weg", "entwurf"];
    for (n, (action, changed, expected)) in cases.into_iter().enumerate() {
        let setup = with_labels(&format!("gmail-label-ansicht-{n}")).await;
        let gmail = &setup.gmail;
        // Die Wartenden zählen mit: „abgelegt“ trägt das Label bei Gmail noch nicht.
        gmail.add("frage", &["INBOX", "Label_1"]);
        gmail.reply("frage", "abgelegt", &[]);
        gmail.reply("frage", "ohne", &["INBOX"]);
        gmail.reply("frage", "weg", &["TRASH", "Label_1"]);
        gmail.reply("frage", "antwort", &["SENT", "Label_1"]);
        // Die neueste ist ein Entwurf; die Zeile richtet sich trotzdem nach der Antwort davor.
        gmail.reply("frage", "entwurf", &["DRAFT", "Label_1"]);
        let account = synced(&setup).await;
        let give = label(&["Label_1"], &[], None);
        act(&account, "#archive", &["abgelegt"], &give)
            .await
            .unwrap();
        assert!(
            account
                .plan_mail("frage", "2027-01-04T09:00:00Z")
                .await
                .unwrap()
        );
        let places = ["#archive", "INBOX", "SENT"].map(str::to_owned).to_vec();
        assert_eq!(row(&account).await, Some(("antwort".to_owned(), places)));

        let list = Listed {
            folder_id: "SENT",
            label_id: Some("Label_1"),
        };
        let before = seen_all(&setup, &all).await;
        let done = act_on(&account, list, &["antwort"], true, action).await;
        assert_eq!(done.unwrap(), changed, "{action:?}");
        assert_eq!(seen_all(&setup, &all).await, expected, "{action:?}");
        assert_eq!(setup.count("mail_plan").await, 0, "{action:?}");
        sent(&account).await;
        assert_eq!(
            seen_all(&setup, &all).await,
            expected,
            "{action:?}, angenommen"
        );
        assert_settled(&setup, &account, &all).await;

        // Zurück geht es je Mail an ihren Platz, wie die Oberfläche es schickt.
        for (id, folder) in [
            ("frage", "INBOX"),
            ("antwort", "SENT"),
            ("abgelegt", "#archive"),
        ] {
            let undo = if *action == into {
                label(&["Label_1"], &["Label_2"], Some(folder))
            } else {
                to(folder)
            };
            act(&account, "SENT", &[id], &undo).await.unwrap();
        }
        if *action == into {
            let take = label(&[], &["Label_2"], None);
            act(&account, "INBOX", &["ohne"], &take).await.unwrap();
        }
        assert_eq!(
            seen_all(&setup, &all).await,
            before,
            "{action:?}, rückgängig"
        );
        sent(&account).await;
        assert_settled(&setup, &account, &all).await;

        // In der Liste einzelner Mails gilt es auch dort nur der einen.
        let done = act_on(&account, list, &["antwort"], false, &MailAction::Delete).await;
        assert_eq!(done.unwrap(), 1);
        assert_eq!(seen(&setup, "frage").await, "INBOX [Label_1]");
        setup.pair.close().await;
    }
}

async fn seen_all(setup: &Setup, ids: &[&str]) -> Vec<String> {
    let mut all = Vec::new();
    for id in ids {
        all.push(seen(setup, id).await);
    }
    all
}

#[tokio::test]
async fn changes_that_have_not_left_become_one() {
    let setup = with_labels("gmail-label-umschalten").await;
    let gmail = &setup.gmail;
    gmail.fill("m", 4, &["INBOX"]);
    let account = synced(&setup).await;
    let give = label(&["Label_1"], &[], None);
    let take = label(&[], &["Label_1"], None);
    let into = label(&["Label_1"], &[], Some("#archive"));
    let steps: [(&str, &[&MailAction], &str, Value); 4] = [
        (
            "m-1",
            &[&give, &take],
            "INBOX []",
            json!({ "removeLabelIds": ["Label_1"] }),
        ),
        (
            "m-2",
            &[&give, &take, &give, &label(&["Label_2"], &[], None)],
            "INBOX [Label_1, Label_2]",
            json!({ "addLabelIds": ["Label_1", "Label_2"] }),
        ),
        (
            "m-3",
            &[&to("TRASH"), &into],
            "#archive [Label_1]",
            json!({
                "addLabelIds": ["Label_1"],
                "removeLabelIds": ["INBOX", "SPAM", "TRASH"],
            }),
        ),
        // Das spätere Ziel gilt; es geht allein hinaus.
        (
            "m-4",
            &[&into, &take, &to("SPAM")],
            "SPAM []",
            json!({ "removeLabelIds": ["Label_1"] }),
        ),
    ];
    for (id, actions, expected, request) in steps {
        gmail.take_modified();
        for action in actions {
            let folder = place(&setup, id).await;
            let folder = folder.split(' ').next().unwrap();
            assert_eq!(act(&account, folder, &[id], action).await.unwrap(), 1);
        }
        assert_eq!(seen(&setup, id).await, expected);
        sent(&account).await;
        let modified = gmail.take_modified();
        assert_eq!(modified[0], (id.to_owned(), request));
        assert_eq!(modified.len(), if id == "m-4" { 2 } else { 1 });
        assert_settled(&setup, &account, &[id]).await;
    }

    // Was schon unterwegs ist, bleibt; das Gegenteil folgt.
    slow_down(gmail, "modify");
    act(&account, "INBOX", &["m-1"], &give).await.unwrap();
    let run = sending(&account);
    asked(gmail, "modify").await;
    act(&account, "INBOX", &["m-1"], &take).await.unwrap();
    assert_eq!(seen(&setup, "m-1").await, "INBOX []");
    run.await.unwrap();
    send(&account).await;
    gmail.mailbox().rewrite = None;
    assert_eq!(gmail.labels_of("m-1").unwrap(), ["INBOX"]);
    assert_settled(&setup, &account, &["m-1"]).await;
    setup.pair.close().await;
}

#[tokio::test]
async fn a_waiting_label_counts_everywhere_and_survives_a_sync() {
    let setup = with_labels("gmail-label-wartet").await;
    let gmail = &setup.gmail;
    gmail.add("neu", &["INBOX", "UNREAD"]);
    gmail.add("alt", &["Label_2", "UNREAD"]);
    gmail.add("weg", &["TRASH", "UNREAD"]);
    let account = synced(&setup).await;
    assert_eq!(unread(&account).await, [0, 1, 0]);

    act(&account, "INBOX", &["neu"], &label(&["Label_1"], &[], None))
        .await
        .unwrap();
    act(
        &account,
        "#archive",
        &["alt"],
        &label(&[], &["Label_2"], None),
    )
    .await
    .unwrap();
    // Im Papierkorb zählt sie nicht, und die Liste zeigt sie dort nicht.
    act(&account, "TRASH", &["weg"], &label(&["Label_3"], &[], None))
        .await
        .unwrap();
    // Derweil ändert jemand im Browser anderes daran.
    gmail.label("neu", &["Label_2", "STARRED"]);
    gmail.label("alt", &["INBOX"]);
    for synced in [false, true] {
        if synced {
            assert_eq!(changed(&account).await, 2);
        }
        let browser = usize::from(synced);
        assert_eq!(unread(&account).await, [0, browser, 1]);
        assert_eq!(labeled(&account, "Label_1").await, ["neu"]);
        assert_eq!(labeled(&account, "Label_2").await.len(), browser);
        assert!(labeled(&account, "Label_3").await.is_empty());
        let rows = account.labeled_messages("Label_1", 9).await.unwrap();
        assert_eq!(rows[0].labels.len(), 1 + browser);
    }
    act(&account, "INBOX", &["neu"], &MailAction::MarkRead)
        .await
        .unwrap();
    assert_eq!(unread(&account).await, [0, 0, 0]);
    sent(&account).await;
    assert_eq!(seen(&setup, "neu").await, "INBOX [Label_1, Label_2]");
    assert_eq!(seen(&setup, "alt").await, "INBOX []");
    assert_eq!(seen(&setup, "weg").await, "TRASH [Label_3]");
    assert_settled(&setup, &account, &["neu", "alt", "weg"]).await;
    setup.pair.close().await;
}

#[tokio::test]
async fn the_same_change_in_the_browser_does_no_harm() {
    let setup = with_labels("gmail-label-browser").await;
    let gmail = &setup.gmail;
    gmail.add("gegeben", &["INBOX"]);
    gmail.add("genommen", &["INBOX", "Label_1"]);
    let account = synced(&setup).await;
    let give = label(&["Label_1"], &[], None);
    let take = label(&[], &["Label_1"], None);
    act(&account, "INBOX", &["gegeben"], &give).await.unwrap();
    act(&account, "INBOX", &["genommen"], &take).await.unwrap();
    gmail.label("gegeben", &["Label_1", "Label_2"]);
    gmail.unlabel("genommen", &["Label_1"]);
    gmail.label("genommen", &["Label_3"]);
    // Umbenannt bleibt es dasselbe Label.
    name_labels(
        gmail,
        &[
            ("Label_1", "Chor"),
            ("Label_2", "Reise"),
            ("Label_3", "Alt"),
        ],
    );
    sent(&account).await;
    changed(&account).await;
    assert_eq!(seen(&setup, "gegeben").await, "INBOX [Label_1, Label_2]");
    assert_eq!(seen(&setup, "genommen").await, "INBOX [Label_3]");
    assert_settled(&setup, &account, &["gegeben", "genommen"]).await;
    setup.pair.close().await;
}

/// Jemand löscht „Verein“ im Browser.
fn delete_label(setup: &Setup, mails: &[&str]) {
    name_labels(&setup.gmail, &[("Label_2", "Reise"), ("Label_3", "Alt")]);
    for id in mails {
        setup.gmail.mailbox().forget_label(id, "Label_1");
    }
}

#[tokio::test]
async fn of_a_change_with_a_deleted_label_the_rest_remains() {
    for status in [400, 404] {
        let setup = with_labels(&format!("gmail-label-fehlt-{status}")).await;
        let gmail = &setup.gmail;
        gmail.fill("m", 4, &["INBOX", "UNREAD"]);
        gmail.add("traegt", &["INBOX", "Label_1"]);
        let account = synced(&setup).await;
        let give = label(&["Label_1"], &[], None);
        let both = label(&["Label_1", "Label_2"], &[], None);
        let into = label(&["Label_1"], &[], Some("#archive"));
        let take = label(&[], &["Label_1"], None);
        for (id, action) in [
            ("m-1", &give),
            ("m-2", &both),
            ("m-3", &into),
            ("m-4", &give),
            ("traegt", &take),
        ] {
            act(&account, "INBOX", &[id], action).await.unwrap();
        }
        delete_label(&setup, &["traegt"]);
        // Diese Mail ist wirklich weg.
        gmail.delete("m-4");
        refuse_changes(gmail, 1, move || refusal(status, "invalid"));
        // Es gibt nichts zu melden.
        sent(&account).await;
        gmail.mailbox().refuse = None;
        assert_eq!(seen(&setup, "m-1").await, "INBOX []", "{status}");
        assert_eq!(seen(&setup, "m-2").await, "INBOX [Label_2]");
        assert_eq!(seen(&setup, "m-3").await, "#archive []");
        assert_eq!(seen(&setup, "traegt").await, "INBOX []");
        assert_eq!(unread(&account).await, [0, 1]);
        changed(&account).await;
        assert_eq!(setup.mails("INBOX").await.len(), 3);
        let all = ["m-1", "m-2", "m-3", "m-4", "traegt"];
        assert_settled(&setup, &account, &all).await;
        setup.pair.close().await;
    }
}

#[tokio::test]
async fn a_deleted_label_leaves_waiting_and_refused_changes() {
    let setup = with_labels("gmail-label-vergessen").await;
    let gmail = &setup.gmail;
    gmail.fill("m", 3, &["INBOX"]);
    let account = synced(&setup).await;
    // Abgelehnt, obwohl es Mail und Label gibt: Das bleibt stehen.
    let both = label(&["Label_1", "Label_2"], &[], None);
    act(&account, "INBOX", &["m-1"], &both).await.unwrap();
    refuse_changes(gmail, 1, || refusal(400, "failedPrecondition"));
    assert_eq!(send(&account).await.failed, 1);
    let give = label(&["Label_1"], &[], None);
    act(&account, "INBOX", &["m-2"], &give).await.unwrap();
    let into = label(&["Label_1"], &[], Some("#archive"));
    act(&account, "INBOX", &["m-3"], &into).await.unwrap();

    // Der Abgleich der Labels kommt dem Senden zuvor.
    delete_label(&setup, &[]);
    changed(&account).await;
    let left = waiting(&account).await;
    let left: Vec<_> = left.as_array().unwrap().iter().collect();
    let shown = left.iter().map(|change| {
        let of = |field: &str| change[field].clone();
        json!([of("action"), of("addedLabels"), of("folderRole")])
    });
    assert_eq!(
        shown.collect::<Vec<_>>(),
        [
            json!(["label", ["Reise"], null]),
            json!(["move", [], "archive"])
        ]
    );
    gmail.mailbox().refuse = None;
    retry(&account).await;
    assert_eq!(sent(&account).await, 2);
    assert_eq!(seen(&setup, "m-1").await, "INBOX [Label_2]");
    assert_eq!(seen(&setup, "m-2").await, "INBOX []");
    assert_eq!(seen(&setup, "m-3").await, "#archive []");
    // Die Zahlen der Ordner sagt erst der nächste Abruf.
    changed(&account).await;
    assert_settled(&setup, &account, &["m-1", "m-2", "m-3"]).await;
    setup.pair.close().await;
}

#[tokio::test]
async fn refused_labels_are_named_and_can_be_dropped() {
    let setup = with_labels("gmail-label-abgelehnt").await;
    let gmail = &setup.gmail;
    gmail.add("m", &["INBOX", "Label_2"]);
    let account = synced(&setup).await;
    let action = label(&["Label_1"], &["Label_2"], Some("#archive"));
    act(&account, "INBOX", &["m"], &action).await.unwrap();
    refuse_changes(gmail, 1, || {
        ResponseTemplate::new(403).set_body_json(json!({}))
    });
    assert_eq!(send(&account).await.failed, 1);
    gmail.mailbox().refuse = None;
    let change = waiting(&account).await[0].clone();
    for (field, expected) in [
        ("action", json!("label")),
        ("addedLabels", json!(["Verein"])),
        ("removedLabels", json!(["Reise"])),
        ("folderRole", json!("archive")),
        ("status", json!("failed")),
    ] {
        assert_eq!(change[field], expected, "{field}");
    }
    // Die Meldung nennt das Label nicht; sie steht auch im Terminal.
    assert!(!change["lastError"].as_str().unwrap().contains("Verein"));
    assert_eq!(seen(&setup, "m").await, "#archive [Label_1]");
    let id = change["id"].as_str().unwrap();
    account.discard_change(id).await.unwrap();
    assert_eq!(seen(&setup, "m").await, "INBOX [Label_2]");
    // Die Zahlen der Ordner sagt erst der nächste Abruf.
    changed(&account).await;
    assert_settled(&setup, &account, &["m"]).await;
    setup.pair.close().await;
}

#[tokio::test]
async fn only_own_labels_of_this_account_can_be_given() {
    let setup = with_labels("gmail-label-eigene").await;
    let gmail = &setup.gmail;
    gmail.add("m", &["INBOX", "UNREAD"]);
    let account = synced(&setup).await;
    let many: Vec<String> = (0..101).map(|n| format!("Label_{n}")).collect();
    let many: Vec<&str> = many.iter().map(String::as_str).collect();
    for action in [
        label(&["STARRED"], &[], None),
        label(&[], &["INBOX"], None),
        label(&["Label_9"], &[], None),
        label(&["Label_1"], &["Label_1"], None),
        label(&many, &[], None),
        label(&["Label_1"], &[], Some("Label_2")),
        label(&["Label_1"], &[], Some("DRAFT")),
        label(&["Label_1"], &[], Some("SENT")),
    ] {
        let error = act(&account, "INBOX", &["m"], &action).await.unwrap_err();
        assert_eq!(error.kind, ErrorKind::Invalid, "{action:?}");
    }
    assert_eq!(seen(&setup, "m").await, "INBOX []");

    // Microsoft kennt keine Labels.
    let microsoft = setup.pair.account(&setup.pair.a);
    let give = label(&["Label_1"], &[], None);
    assert!(act(&microsoft, "inbox", &["m-1"], &give).await.is_err());
    assert_eq!(setup.count("pending_op").await, 0);

    // Ein zweites Google-Konto hat dieselben IDs für Mails und Labels.
    Setup::account(&setup.google, "zweites-eigene", "paul@example.org").await;
    let other = setup.added().await;
    other.sync_mail_now().await.unwrap();
    assert_ne!(other.id(), account.id());
    act(&account, "INBOX", &["m"], &give).await.unwrap();
    assert_eq!(unread(&account).await, [0, 0, 1]);
    assert_eq!(unread(&other).await, [0, 0, 0]);
    assert_eq!(labeled(&account, "Label_1").await, ["m"]);
    assert!(labeled(&other, "Label_1").await.is_empty());
    let rows = other.labeled_messages("Label_1", 9).await.unwrap();
    assert!(rows.is_empty());
    assert_eq!(waiting(&other).await, json!([]));
    setup.pair.close().await;
}
