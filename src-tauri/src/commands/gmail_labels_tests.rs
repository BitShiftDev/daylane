//! Eigene Labels an Mails und Konversationen. Gmail ist nachgebaut (`google::test_server`),
//! die Mails sind erfunden.

use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use serde_json::{Value, json};
use sqlx::sqlite::SqlitePoolOptions;

use super::google_tests::Setup;
use super::labels::LabelSummary;
use super::*;
use crate::db::{GmailLabel, OwnLabel};

fn own(id: &str, name: &str) -> (String, String) {
    (id.to_owned(), name.to_owned())
}

/// Labels je Zeile, `-` ohne.
fn joined(labels: &[String]) -> String {
    match labels {
        [] => "-".to_owned(),
        labels => labels.join(" "),
    }
}

/// Mails eines Ordners mit ihren Labels, die neueste zuerst.
async fn mails(account: &AccountState, folder_id: &str) -> Vec<String> {
    let messages = db::list_messages(&account.db, account.id(), folder_id, 100);
    let rows = account.summaries(messages.await.unwrap()).await.unwrap();
    rows.iter()
        .map(|m| format!("{}: {}", m.id, joined(&m.labels)))
        .collect()
}

/// Konversationen eines Ordners: die Mail der Zeile, deren eigene Labels und die der Zeile.
async fn threads(account: &AccountState, folder_id: &str) -> Vec<String> {
    let rows = account.conversations(folder_id, 100).await.unwrap();
    rows.iter()
        .map(|c| {
            let latest = joined(&c.latest.labels);
            format!("{}: {latest} | {}", c.latest.id, joined(&c.labels))
        })
        .collect()
}

async fn names(account: &AccountState) -> Vec<String> {
    let labels = serde_json::to_value(account.own_labels().await.unwrap()).unwrap();
    let labels = labels.as_array().unwrap().iter();
    labels
        .map(|label| label["name"].as_str().unwrap().to_owned())
        .collect()
}

#[tokio::test]
async fn mails_name_only_own_labels_that_exist() {
    let setup = Setup::new("gmail-labels-eigene").await;
    let gmail = &setup.gmail;
    gmail.mailbox().labels = (1..=5)
        .map(|n| own(&format!("Label_{n}"), &format!("L{n}")))
        .collect();
    gmail.add(
        "ohne",
        &["INBOX", "UNREAD", "IMPORTANT", "CATEGORY_UPDATES"],
    );
    gmail.add("eins", &["INBOX", "STARRED", "Label_2"]);
    let five = [
        "INBOX", "Label_3", "Label_1", "Label_5", "Label_4", "Label_2",
    ];
    gmail.add("fuenf", &five);
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();
    // Gmail nennt es an der Mail, bevor Daylane wieder nach den Labels fragt.
    gmail.label("eins", &["Label_9"]);
    account.sync_folder_locked("INBOX").await.unwrap();
    assert!(
        db::message_labels(setup.db(), &setup.id, "eins")
            .await
            .contains(&"Label_9".to_owned())
    );

    let all = "Label_1 Label_2 Label_3 Label_4 Label_5";
    assert_eq!(
        mails(&account, "INBOX").await,
        [
            format!("fuenf: {all}"),
            "eins: Label_2".to_owned(),
            "ohne: -".to_owned(),
        ]
    );
    assert_eq!(
        threads(&account, "INBOX").await,
        [
            format!("fuenf: {all} | {all}"),
            "eins: Label_2 | Label_2".to_owned(),
            "ohne: - | -".to_owned(),
        ]
    );
    setup.pair.close().await;
}

#[tokio::test]
async fn the_list_names_colors_and_visibility() {
    let setup = Setup::new("gmail-labels-liste").await;
    let gmail = &setup.gmail;
    gmail.mailbox().labels = vec![
        own("Label_1", "verein/Chor"),
        own("Label_2", "Reise"),
        own("Label_3", "Ablage"),
    ];
    gmail.mailbox().label_fields = [
        (
            "Label_2",
            json!({ "color": null, "labelListVisibility": "labelShowIfUnread",
                "messageListVisibility": "show" }),
        ),
        (
            "Label_3",
            json!({ "labelListVisibility": "labelHide", "messageListVisibility": "hide" }),
        ),
    ]
    .map(|(id, fields)| (id.to_owned(), fields))
    .into();
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();

    let label = |id: &str, name: &str, colored: bool, sidebar: &str, in_lists: bool| {
        let color = |hex: &str| if colored { json!(hex) } else { Value::Null };
        json!({ "id": id, "name": name, "textColor": color("#ffffff"),
            "backgroundColor": color("#16a765"), "sidebar": sidebar, "inLists": in_lists,
            "unreadCount": 0, "olderMissing": true })
    };
    assert_eq!(
        serde_json::to_value(account.own_labels().await.unwrap()).unwrap(),
        json!([
            label("Label_3", "Ablage", true, "hide", false),
            label("Label_2", "Reise", false, "showIfUnread", true),
            label("Label_1", "verein/Chor", true, "show", true),
        ])
    );
    setup.pair.close().await;
}

/// Bei Gmail gilt ein Label nur für die Mails, die es beim Beschriften gab.
#[tokio::test]
async fn a_conversation_keeps_the_labels_of_all_its_mails() {
    let setup = Setup::new("gmail-labels-antwort").await;
    let gmail = &setup.gmail;
    gmail.mailbox().labels = vec![
        own("Label_1", "Verein"),
        own("Label_2", "Reise"),
        own("Label_3", "Weg"),
    ];
    gmail.add("frage", &["INBOX", "Label_1"]);
    gmail.reply("frage", "gesendet", &["SENT", "Label_2"]);
    gmail.reply("frage", "verworfen", &["TRASH", "Label_3"]);
    gmail.reply("frage", "antwort", &["INBOX"]);
    gmail.add("andere", &["INBOX"]);
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();
    account.sync_folder_locked("TRASH").await.unwrap();

    assert_eq!(
        threads(&account, "INBOX").await,
        ["andere: - | -", "antwort: - | Label_1 Label_2"]
    );
    // Im Papierkorb zählt auch, was darin liegt, wie bei der Zahl der Mails.
    assert_eq!(
        threads(&account, "TRASH").await,
        ["verworfen: Label_3 | Label_1 Label_2 Label_3"]
    );

    let opened = db::conversation_messages(setup.db(), &setup.id, "INBOX", "antwort");
    let opened = account.summaries(opened.await.unwrap()).await.unwrap();
    let opened: Vec<_> = opened
        .iter()
        .map(|m| format!("{}: {}", m.id, joined(&m.labels)))
        .collect();
    assert_eq!(
        opened,
        ["frage: Label_1", "gesendet: Label_2", "antwort: -"]
    );
    setup.pair.close().await;
}

#[tokio::test]
async fn labels_follow_what_happens_at_gmail() {
    let setup = Setup::new("gmail-labels-folgen").await;
    let gmail = &setup.gmail;
    gmail.mailbox().labels = vec![own("Label_1", "Verein"), own("Label_2", "Reise")];
    gmail.add("m-1", &["INBOX", "Label_1"]);
    gmail.add("m-2", &["INBOX"]);
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();
    assert_eq!(names(&account).await, ["Reise", "Verein"]);

    // Vergeben und entfernt: Die Oberfläche erfährt es als Änderung an zwei Mails.
    gmail.label("m-2", &["Label_2"]);
    gmail.unlabel("m-1", &["Label_1"]);
    let sync = account.sync_mail_now().await.unwrap();
    assert_eq!(sync.summary.messages_changed, 2);
    assert_eq!(mails(&account, "INBOX").await, ["m-2: Label_2", "m-1: -"]);

    // Umbenannt und umgefärbt: An den Mails ändert sich nichts.
    gmail.mailbox().labels[1].1 = "Urlaub".to_owned();
    let color = json!({ "color": { "textColor": "#000000", "backgroundColor": "#fad165" } });
    gmail
        .mailbox()
        .label_fields
        .insert("Label_2".to_owned(), color);
    let sync = account.sync_mail_now().await.unwrap();
    assert_eq!(sync.summary.messages_changed, 0);
    assert_eq!(names(&account).await, ["Urlaub", "Verein"]);
    let labels = account.own_labels().await.unwrap();
    let urlaub = serde_json::to_value(&labels[0]).unwrap();
    assert_eq!(urlaub["backgroundColor"], "#fad165");
    assert_eq!(mails(&account, "INBOX").await[0], "m-2: Label_2");

    gmail.mailbox().labels.pop();
    account.sync_mail_now().await.unwrap();
    assert_eq!(names(&account).await, ["Verein"]);
    assert_eq!(mails(&account, "INBOX").await, ["m-2: -", "m-1: -"]);
    assert_eq!(
        threads(&account, "INBOX").await,
        ["m-2: - | -", "m-1: - | -"]
    );
    setup.pair.close().await;
}

/// Beide Konten haben ein Label und eine Mail mit derselben ID.
#[tokio::test]
async fn equal_label_ids_of_two_accounts_stay_apart() {
    let setup = Setup::new("gmail-labels-zwei").await;
    let gmail = &setup.gmail;
    gmail.mailbox().labels = vec![own("Label_1", "Verein")];
    gmail.add("g-1", &["INBOX", "Label_1"]);
    setup.added().await.sync_mail_now().await.unwrap();
    Setup::account(&setup.google, "gmail-labels-zwei-2", "lea@example.org").await;
    let other = setup.added().await;
    gmail.add("g-2", &["INBOX", "Label_1"]);
    gmail.mailbox().labels = vec![own("Label_1", "Garten")];
    gmail.unlabel("g-1", &["Label_1"]);
    other.sync_mail_now().await.unwrap();

    let state = &setup.pair.state;
    let first = state.account(&setup.id).unwrap();
    assert_eq!(names(&first).await, ["Verein"]);
    assert_eq!(names(&other).await, ["Garten"]);

    let mut expected = vec![
        (other.id(), "g-2", "Label_1".to_owned()),
        (setup.id.as_str(), "g-1", "Label_1".to_owned()),
        (other.id(), "g-1", "-".to_owned()),
    ];
    // Die übrigen Konten haben keine Labels.
    let of_google = |account: &str| account.starts_with("google-");
    let rows = state.joint_messages(100).await.unwrap();
    assert!(
        rows.iter()
            .all(|m| of_google(&m.account_id) || m.labels.is_empty())
    );
    let mut found: Vec<_> = rows
        .iter()
        .filter(|m| of_google(&m.account_id))
        .map(|m| (m.account_id.as_str(), m.id.as_str(), joined(&m.labels)))
        .collect();
    found.sort();
    expected.sort();
    assert_eq!(found, expected);

    let rows = state.joint_conversations(100).await.unwrap();
    let mut found: Vec<_> = rows
        .iter()
        .filter(|c| of_google(&c.latest.account_id))
        .map(|c| {
            let latest = &c.latest;
            (
                latest.account_id.as_str(),
                latest.id.as_str(),
                joined(&c.labels),
            )
        })
        .collect();
    found.sort();
    assert_eq!(found, expected);
    setup.pair.close().await;
}

/// Zählt jeden Zugriff auf die Datenbank, während `read` liest.
async fn queries(asked: &AtomicUsize, read: impl Future<Output = usize>) -> (usize, usize) {
    asked.store(0, Relaxed);
    let rows = read.await;
    (rows, asked.load(Relaxed))
}

#[tokio::test]
async fn long_lists_need_no_more_queries_than_short_ones() {
    let setup = Setup::new("gmail-labels-abfragen").await;
    setup.added().await;
    let labels = ["Label_1", "Label_2"].map(|id| GmailLabel {
        id: id.to_owned(),
        name: id.to_owned(),
        kind: Some("user".to_owned()),
        ..GmailLabel::default()
    });
    db::set_gmail_labels(setup.db(), &setup.id, &labels)
        .await
        .unwrap();
    let mut tx = db::begin_write(setup.db()).await.unwrap();
    for n in 0..3_000 {
        let message = Message {
            id: format!("m-{n}"),
            folder_id: "INBOX".to_owned(),
            conversation_id: Some(format!("t-{}", n / 2)),
            received_at: Some(format!("2026-12-01T{:02}:{:02}:00Z", n / 60 % 24, n % 60)),
            labels: Some(vec!["INBOX".to_owned(), format!("Label_{}", n % 2 + 1)]),
            ..Message::default()
        };
        db::upsert_message(&mut tx, &setup.id, &message)
            .await
            .unwrap();
    }
    tx.commit().await.unwrap();

    static ASKED: AtomicUsize = AtomicUsize::new(0);
    // Eine einzige Verbindung, die jede Abfrage einmal ausleiht.
    let counting = SqlitePoolOptions::new()
        .max_connections(1)
        .before_acquire(|_, _| {
            ASKED.fetch_add(1, Relaxed);
            Box::pin(async { Ok(true) })
        })
        .connect_with(setup.db().connect_options().as_ref().clone())
        .await
        .unwrap();
    let state = setup.through(counting.clone()).await;
    let account = state.account(&setup.id).unwrap();
    let list = async |limit: u32| {
        let messages = db::list_messages(&account.db, account.id(), "INBOX", limit.into());
        let rows = account.summaries(messages.await.unwrap()).await.unwrap();
        assert!(rows.iter().all(|m| m.labels.len() == 1));
        rows.len()
    };
    let grouped = async |limit: u32| {
        let rows = account.conversations("INBOX", limit).await.unwrap();
        assert!(rows.iter().all(|c| c.labels.len() == 2));
        rows.len()
    };
    assert_eq!(queries(&ASKED, list(3)).await, (3, 2));
    assert_eq!(queries(&ASKED, list(3_000)).await, (3_000, 2));
    assert_eq!(queries(&ASKED, grouped(3)).await, (3, 3));
    assert_eq!(queries(&ASKED, grouped(3_000)).await, (1_500, 3));

    // Konten ohne Labels zahlen dafür nichts.
    let other = state.account(&setup.pair.a).unwrap();
    let other = async {
        let inbox = db::well_known_folder(&other.db, other.id(), db::INBOX).await;
        let inbox = inbox.unwrap().unwrap();
        ASKED.store(0, Relaxed);
        other.conversations(&inbox, 100).await.unwrap().len()
    };
    let (rows, asked) = queries(&ASKED, other).await;
    assert!(rows > 0);
    assert_eq!(asked, 1);
    counting.close().await;
    setup.pair.close().await;
}

#[test]
fn labels_without_settings_are_visible_everywhere() {
    let label = LabelSummary::from(OwnLabel {
        label: GmailLabel {
            id: "Label_1".to_owned(),
            name: "Verein".to_owned(),
            ..GmailLabel::default()
        },
        unread_count: 0,
        older_missing: false,
    });
    let label = serde_json::to_value(label).unwrap();
    assert_eq!(
        (&label["sidebar"], &label["inLists"]),
        (&json!("show"), &json!(true))
    );
}
