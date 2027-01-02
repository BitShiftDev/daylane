//! Was sich bei Gmail ändert, kommt in Daylane an. Gmail ist nachgebaut
//! (`google::test_server`), die Mails sind erfunden.

use std::time::Duration;

use serde_json::json;
use wiremock::ResponseTemplate;

use super::gmail_tests::{ids, sorted};
use super::google_tests::Setup;
use super::*;
use crate::background::mail::MailSync;
use crate::google::test_server::refusal;

/// Der Stand, bis zu dem Daylane die Änderungen kennt.
pub(super) async fn state(setup: &Setup) -> String {
    let state = db::gmail_history_id(setup.db(), &setup.id).await.unwrap();
    state.unwrap()
}

/// Tut so, als hätte Daylane nur die Änderungen bis `state` übernommen.
async fn rewind(setup: &Setup, state: &str) {
    let mut conn = setup.db().acquire().await.unwrap();
    db::set_gmail_history_id(&mut conn, &setup.id, state)
        .await
        .unwrap();
}

/// Platz, gelesen, Kennzeichnung und Labels einer Mail.
pub(super) async fn shown(setup: &Setup, id: &str) -> Option<String> {
    let mail = db::get_message(setup.db(), &setup.id, id).await.unwrap()?;
    let labels = db::message_labels(setup.db(), &setup.id, id).await;
    let read = if mail.is_read.unwrap() {
        "gelesen"
    } else {
        "ungelesen"
    };
    let flag = mail.flag_status.unwrap();
    Some(format!(
        "{} {read} {flag} [{}]",
        mail.folder_id,
        labels.join(" ")
    ))
}

pub(super) async fn changed(account: &AccountState) -> usize {
    let sync = account.sync_mail_now().await.unwrap();
    assert!(new(&sync).is_empty());
    sync.summary.messages_changed
}

async fn changed_and_new(account: &AccountState) -> (usize, Vec<String>) {
    let sync = account.sync_mail_now().await.unwrap();
    (sync.summary.messages_changed, new(&sync).to_vec())
}

pub(super) fn new(sync: &MailSync) -> &[String] {
    sync.new_in_inbox.as_ref().map_or(&[], |(_, ids)| ids)
}

pub(super) async fn marked_for_rules(setup: &Setup) -> Vec<String> {
    sqlx::query_scalar("SELECT message_id FROM rule_pending WHERE account_id = ? ORDER BY 1")
        .bind(&setup.id)
        .fetch_all(setup.db())
        .await
        .unwrap()
}

/// Als gälten Regeln schon.
pub(super) async fn with_rules(setup: &Setup) {
    sqlx::query("UPDATE account SET rules_since = '2020-01-01T00:00:00Z' WHERE id = ?")
        .bind(&setup.id)
        .execute(setup.db())
        .await
        .unwrap();
}

#[tokio::test]
async fn every_change_arrives_without_fetching_the_mail_again() {
    let setup = Setup::new("gmail-aenderung").await;
    let gmail = &setup.gmail;
    gmail.mailbox().labels = vec![("Label_1".to_owned(), "Verein".to_owned())];
    gmail.fill("m", 10, &["INBOX", "UNREAD"]);
    gmail.add("fest", &["INBOX"]);
    gmail.add("archiviert", &["STARRED"]);
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();
    account.sync_folder_locked("#archive").await.unwrap();
    let body = crate::model::MessageBody {
        content: "Text".into(),
        content_type: crate::model::BodyType::Text,
    };
    db::store_message_body(setup.db(), &setup.id, "m-4", &body)
        .await
        .unwrap();
    gmail.take_requests();

    gmail.unlabel("m-1", &["UNREAD"]);
    gmail.label("fest", &["UNREAD"]);
    gmail.label("m-2", &["STARRED"]);
    gmail.unlabel("archiviert", &["STARRED"]);
    gmail.unlabel("m-4", &["INBOX"]);
    gmail.label("m-5", &["TRASH"]);
    gmail.unlabel("m-5", &["INBOX"]);
    gmail.label("m-6", &["SPAM"]);
    gmail.unlabel("m-6", &["INBOX"]);
    gmail.delete("m-7");
    gmail.label("m-8", &["Label_1"]);
    // Dazu und wieder weg: Das ist keine Änderung.
    gmail.label("m-9", &["STARRED", "Label_1"]);
    gmail.unlabel("m-9", &["Label_1", "STARRED"]);
    assert_eq!(changed(&account).await, 9);
    assert!(gmail.take_fetched().is_empty());
    let expected = [
        ("m-1", "INBOX gelesen notFlagged [INBOX]"),
        ("fest", "INBOX ungelesen notFlagged [INBOX UNREAD]"),
        ("m-2", "INBOX ungelesen flagged [INBOX STARRED UNREAD]"),
        ("archiviert", "#archive gelesen notFlagged []"),
        ("m-4", "#archive ungelesen notFlagged [UNREAD]"),
        ("m-5", "TRASH ungelesen notFlagged [TRASH UNREAD]"),
        ("m-6", "SPAM ungelesen notFlagged [SPAM UNREAD]"),
        ("m-8", "INBOX ungelesen notFlagged [INBOX Label_1 UNREAD]"),
        ("m-9", "INBOX ungelesen notFlagged [INBOX UNREAD]"),
    ];
    for (id, expected) in expected {
        assert_eq!(shown(&setup, id).await.as_deref(), Some(expected), "{id}");
    }
    assert_eq!(shown(&setup, "m-7").await, None);
    let text = db::message_body(setup.db(), &setup.id, "m-4")
        .await
        .unwrap();
    assert_eq!(text, Some(body), "umgezogen, nicht neu angelegt");

    // Zurück in den Posteingang ist nicht neu.
    gmail.label("m-4", &["INBOX"]);
    gmail.unlabel("m-8", &["Label_1"]);
    assert_eq!(changed(&account).await, 2);
    assert_eq!(
        shown(&setup, "m-4").await.unwrap(),
        "INBOX ungelesen notFlagged [INBOX UNREAD]"
    );
    assert_eq!(changed(&account).await, 0);
    assert!(gmail.take_fetched().is_empty());
    setup.pair.close().await;
}

#[tokio::test]
async fn an_interrupted_run_repeats_the_same_changes() {
    let setup = Setup::new("gmail-seiten").await;
    let gmail = &setup.gmail;
    gmail.fill("m", 4, &["INBOX", "UNREAD"]);
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();
    let before = state(&setup).await;

    gmail.unlabel("m-1", &["UNREAD"]);
    gmail.label("m-2", &["STARRED"]);
    gmail.unlabel("m-2", &["STARRED", "INBOX"]);
    gmail.delete("m-3");
    gmail.add("neu", &["INBOX", "UNREAD"]);
    gmail.mailbox().history_page = 2;
    gmail.mailbox().refuse = Some(Box::new(|path| {
        path.contains("pageToken=2")
            .then(|| refusal(503, "backendError"))
    }));
    assert!(account.sync_mail_now().await.is_err());
    assert_eq!(state(&setup).await, before);
    assert_eq!(setup.mails("INBOX").await, ids("m", 4, 1));

    gmail.mailbox().refuse = None;
    let sync = account.sync_mail_now().await.unwrap();
    assert_eq!(
        (new(&sync), sync.summary.messages_changed),
        (&["neu".to_owned()][..], 4)
    );
    let mails = ["m-1", "m-2", "m-3", "m-4", "neu"];
    let all = async || {
        let mut all = Vec::new();
        for id in mails {
            all.push(shown(&setup, id).await);
        }
        all
    };
    let after = all().await;
    assert_eq!(setup.mails("INBOX").await, ["neu", "m-4", "m-1"]);
    assert_eq!(state(&setup).await, gmail.mailbox().history_id.to_string());

    // Dieselben Einträge noch einmal, nun über Mails, die schon weiter sind.
    gmail.take_requests();
    rewind(&setup, &before).await;
    assert_eq!(changed(&account).await, 0);
    assert_eq!(all().await, after);
    assert!(gmail.take_fetched().is_empty());
    setup.pair.close().await;
}

#[tokio::test]
async fn mail_that_comes_and_goes_is_never_fetched() {
    let setup = Setup::new("gmail-fluechtig").await;
    let gmail = &setup.gmail;
    gmail.add("m-1", &["INBOX"]);
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();
    gmail.take_requests();

    // So speichert Gmail einen Entwurf: jedes Mal unter einer neuen ID.
    for n in 1..=3 {
        gmail.add(&format!("entwurf-{n}"), &["DRAFT"]);
        if n < 3 {
            gmail.delete(&format!("entwurf-{n}"));
        }
    }
    assert_eq!(changed(&account).await, 1);
    assert_eq!(gmail.take_fetched(), ["entwurf-3"]);
    assert_eq!(setup.mails("DRAFT").await, ["entwurf-3"]);

    gmail.delete("entwurf-3");
    gmail.add("entwurf-4", &["DRAFT"]);
    assert_eq!(changed(&account).await, 2);
    assert_eq!(setup.mails("DRAFT").await, ["entwurf-4"]);
    setup.pair.close().await;
}

#[tokio::test]
async fn missing_mail_can_change_and_go_before_it_is_fetched() {
    let setup = Setup::new("gmail-vermerkt").await;
    let gmail = &setup.gmail;
    gmail.fill("m", 60, &["INBOX", "UNREAD"]);
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();
    assert_eq!(setup.mails("INBOX").await.len(), 50);
    gmail.take_requests();

    gmail.unlabel("m-1", &["UNREAD"]);
    gmail.unlabel("m-2", &["INBOX"]);
    gmail.delete("m-3");
    assert!(setup.load_older(&account).await.is_empty());
    assert!(!gmail.take_fetched().contains(&"m-3".to_owned()));
    assert_eq!(
        shown(&setup, "m-1").await.unwrap(),
        "INBOX gelesen notFlagged [INBOX]"
    );
    assert_eq!(
        shown(&setup, "m-2").await.unwrap(),
        "#archive ungelesen notFlagged [UNREAD]"
    );
    assert_eq!(setup.mails("INBOX").await.len(), 58);
    account.sync_mail_now().await.unwrap();
    assert_eq!(setup.count("gmail_missing").await, 0);
    setup.pair.close().await;
}

#[tokio::test]
async fn a_mail_to_oneself_is_new_exactly_once() {
    let setup = Setup::new("gmail-selbst").await;
    let gmail = &setup.gmail;
    gmail.add("alt", &["INBOX", "UNREAD"]);
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();
    with_rules(&setup).await;

    // Beim Öffnen von „Gesendet“ entdeckt; neu ist sie trotzdem im Posteingang.
    gmail.add("selbst", &["SENT", "INBOX", "UNREAD"]);
    gmail.add("gesendet", &["SENT"]);
    let sync = account.sync_folder_locked("SENT").await.unwrap();
    assert_eq!(
        sync.new_in_inbox,
        Some(("INBOX".to_owned(), vec!["selbst".to_owned()]))
    );
    assert!(sync.reaches_beyond);
    assert_eq!(sync.summary.messages_changed, 2);
    assert_eq!(setup.mails("SENT").await, ["gesendet"]);
    assert_eq!(changed(&account).await, 0);
    let sync = account.sync_folder_locked("SENT").await.unwrap();
    assert!(!sync.reaches_beyond && sync.new_in_inbox.is_none());
    assert_eq!(marked_for_rules(&setup).await, ["selbst"]);
    setup.pair.close().await;
}

/// Zwischen den Änderungen und der Liste vergeht Zeit: Eine Mail kann schon in der Liste
/// stehen, bevor Gmail sie als Änderung nennt.
#[tokio::test]
async fn new_mail_counts_as_new_even_if_a_list_brought_it() {
    let setup = Setup::new("gmail-liste").await;
    let gmail = &setup.gmail;
    gmail.fill("m", 60, &["INBOX", "UNREAD"]);
    let before = gmail.mailbox().history_id.to_string();
    gmail.add("neu", &["INBOX", "UNREAD"]);
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();
    assert_eq!(setup.mails("INBOX").await[0], "neu");
    with_rules(&setup).await;

    rewind(&setup, &before).await;
    let sync = account.sync_mail_now().await.unwrap();
    assert_eq!(new(&sync), ["neu"]);
    rewind(&setup, &before).await;
    assert!(setup.load_older(&account).await.is_empty());
    assert_eq!(marked_for_rules(&setup).await, ["neu"]);
    setup.pair.close().await;
}

#[tokio::test]
async fn many_new_mails_come_in_sections_the_newest_first() {
    let setup = Setup::new("gmail-urlaub").await;
    let gmail = &setup.gmail;
    gmail.add("m-1", &["INBOX"]);
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();

    gmail.fill("neu", 70, &["INBOX", "UNREAD"]);
    gmail.attach_to("neu-5");
    let sync = account.sync_mail_now().await.unwrap();
    assert!(sync.is_partial);
    assert_eq!(new(&sync), ids("neu", 70, 21));
    // Was noch später kommt, geht vor.
    gmail.add("spaet", &["INBOX", "UNREAD"]);
    let rest = setup.load_older(&account).await;
    let mut expected = vec!["spaet".to_owned()];
    expected.extend(ids("neu", 20, 1));
    assert_eq!(rest, expected);
    let sync = account.sync_mail_now().await.unwrap();
    assert!(!sync.is_partial && new(&sync).is_empty());
    for (id, expected) in [("neu-5", true), ("neu-6", false)] {
        let mail = db::get_message(setup.db(), &setup.id, id).await.unwrap();
        assert_eq!(mail.unwrap().has_attachments, Some(expected), "{id}");
    }
    setup.pair.close().await;
}

/// Das Nachholen lässt nur einen Teil des Limits frei; der reicht für die neuesten.
#[tokio::test]
async fn a_few_new_mails_come_even_while_older_ones_use_up_the_limit() {
    let setup = Setup::new("gmail-knapp").await;
    let gmail = &setup.gmail;
    gmail.fill("m", 300, &["INBOX"]);
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();
    for _ in 0..3 {
        account.next_older_section(&mut Vec::new()).await.unwrap();
    }
    gmail.fill("neu", 30, &["INBOX", "UNREAD"]);
    gmail.take_requests();
    let sync = account.sync_mail_now().await.unwrap();
    assert_eq!(new(&sync), ids("neu", 30, 21));
    assert!(sync.is_partial);
    assert_eq!(gmail.take_fetched().len(), 10, "ältere warten");
    setup.pair.close().await;
}

/// Das Archiv hat noch niemand geöffnet; was von dort kommt, kennt Daylane nicht.
#[tokio::test]
async fn unknown_mail_that_moves_to_a_known_folder_is_fetched_but_not_new() {
    let setup = Setup::new("gmail-unbekannt").await;
    let gmail = &setup.gmail;
    gmail.add("a-1", &["UNREAD"]);
    gmail.add("a-2", &["UNREAD"]);
    gmail.add("a-3", &["UNREAD"]);
    gmail.attach_to("a-1");
    gmail.add("m-1", &["INBOX"]);
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();
    with_rules(&setup).await;
    gmail.take_requests();

    gmail.label("a-1", &["INBOX"]);
    gmail.unlabel("a-2", &["UNREAD"]);
    gmail.label("a-3", &["TRASH"]);
    assert_eq!(changed(&account).await, 1);
    // Die übrigen bringt die Liste ihres Ordners, wenn ihn jemand öffnet. Ob diese Anhänge
    // hat, zeigt sie selbst; die Liste aller Mails mit Anhang braucht es dafür nicht.
    let requests = gmail.take_requests();
    let mails: Vec<_> = requests
        .iter()
        .filter(|r| r.starts_with("messages"))
        .collect();
    assert_eq!(mails, ["messages/a-1"]);
    assert_eq!(setup.mails("INBOX").await, ["m-1", "a-1"]);
    let mail = db::get_message(setup.db(), &setup.id, "a-1").await.unwrap();
    assert_eq!(mail.unwrap().has_attachments, Some(true));
    account.sync_folder_locked("TRASH").await.unwrap();
    assert_eq!(setup.mails("TRASH").await, ["a-3"]);
    assert!(marked_for_rules(&setup).await.is_empty());
    setup.pair.close().await;
}

#[tokio::test]
async fn after_an_expired_state_new_mail_comes_at_once_and_nothing_goes() {
    let setup = Setup::new("gmail-verfallen").await;
    let gmail = &setup.gmail;
    gmail.fill("m", 3, &["INBOX", "UNREAD"]);
    gmail.add("s-1", &["SENT"]);
    gmail.add("a-1", &[]);
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();
    account.sync_folder_locked("#archive").await.unwrap();
    with_rules(&setup).await;

    gmail.fill("neu", 2, &["INBOX", "UNREAD"]);
    gmail.add("a-2", &[]);
    gmail.delete("m-1");
    gmail.expire();
    let sync = account.sync_mail_now().await.unwrap();
    assert!(new(&sync).is_empty() && sync.is_partial);
    assert!(setup.load_older(&account).await.is_empty());
    assert_eq!(
        setup.mails("INBOX").await,
        ["neu-2", "neu-1", "m-3", "m-2", "m-1"]
    );
    assert_eq!(setup.mails("#archive").await, ["a-2", "a-1"]);
    // Gemeldet sind sie nicht, für die Regeln zählen sie.
    assert_eq!(marked_for_rules(&setup).await, ["neu-1", "neu-2"]);
    assert_eq!(state(&setup).await, gmail.mailbox().history_id.to_string());

    // Von hier an gilt wieder jede Änderung.
    assert_eq!(setup.compare(&account).await, 1);
    gmail.unlabel("m-2", &["UNREAD"]);
    gmail.add("neu-3", &["INBOX", "UNREAD"]);
    let sync = account.sync_mail_now().await.unwrap();
    assert_eq!(new(&sync), ["neu-3"]);
    assert_eq!((sync.summary.messages_changed, sync.is_partial), (2, false));
    setup.pair.close().await;
}

/// Was gespeichert ist, meldet spätestens der nächste gelungene Abgleich.
#[tokio::test]
async fn changes_are_reported_even_if_the_run_fails_later() {
    let setup = Setup::new("gmail-gemeldet").await;
    let gmail = &setup.gmail;
    gmail.fill("m", 60, &["INBOX", "UNREAD"]);
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();

    gmail.unlabel("m-60", &["UNREAD"]);
    gmail.add("neu", &["INBOX", "UNREAD"]);
    gmail.mailbox().refuse = Some(Box::new(|path| {
        path.starts_with("messages/m-")
            .then(|| refusal(503, "backendError"))
    }));
    assert!(account.sync_mail_now().await.is_err());
    assert_eq!(setup.mails("INBOX").await[0], "neu");
    gmail.mailbox().refuse = None;
    let sync = account.sync_mail_now().await.unwrap();
    assert_eq!(new(&sync), ["neu"]);
    assert_eq!(sync.summary.messages_changed, 2 + 10);

    // Lässt sich eine neue Mail gerade nicht holen, kommt das Übrige trotzdem an.
    gmail.unlabel("m-59", &["UNREAD"]);
    gmail.add("spaet", &["INBOX", "UNREAD"]);
    gmail.mailbox().refuse = Some(Box::new(|path| {
        (path == "messages/spaet").then(|| refusal(503, "backendError"))
    }));
    let sync = account.sync_mail_now().await.unwrap();
    assert_eq!((sync.summary.messages_changed, sync.is_partial), (1, true));
    assert!(account.sync_mail_now().await.is_err());
    gmail.mailbox().refuse = None;
    assert_eq!(sorted(setup.load_older(&account).await), ["spaet"]);
    setup.pair.close().await;
}

/// Öffnet jemand eine Mail, die es bei Gmail nicht mehr gibt, verschwindet sie auch lokal. Das
/// kann geschehen, während der Abgleich noch bei Google nachfragt.
#[tokio::test]
async fn a_label_change_never_creates_a_mail() {
    let setup = Setup::new("gmail-geister").await;
    let gmail = &setup.gmail;
    gmail.fill("m", 2, &["INBOX", "UNREAD"]);
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();
    gmail.take_requests();

    gmail.unlabel("m-1", &["UNREAD"]);
    gmail.unlabel("m-2", &["UNREAD"]);
    // So viele, dass Daylane nach allen Mails mit Anhang fragt.
    gmail.fill("neu", 17, &["INBOX"]);
    gmail.mailbox().refuse = Some(Box::new(|path| {
        let answer = ResponseTemplate::new(200).set_body_json(json!({ "resultSizeEstimate": 0 }));
        path.contains("attachment")
            .then(|| answer.set_delay(Duration::from_millis(500)))
    }));
    let syncing = tokio::spawn({
        let account = account.clone();
        async move { changed_and_new(&account).await }
    });
    while !gmail
        .take_requests()
        .iter()
        .any(|r| r.contains("attachment"))
    {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    gmail.delete("m-1");
    db::delete_message(setup.db(), &setup.id, "m-1")
        .await
        .unwrap();
    assert_eq!(syncing.await.unwrap(), (18, ids("neu", 17, 1)));
    let mut expected = ids("neu", 17, 1);
    expected.push("m-2".to_owned());
    assert_eq!(setup.mails("INBOX").await, expected);
    assert_eq!(
        shown(&setup, "m-2").await.unwrap(),
        "INBOX gelesen notFlagged [INBOX]"
    );
    setup.pair.close().await;
}

#[tokio::test]
async fn a_label_that_came_and_went_leaves_no_trace() {
    let setup = Setup::new("gmail-label-weg").await;
    let gmail = &setup.gmail;
    gmail.add("m-1", &["INBOX"]);
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();

    // Angelegt, vergeben und gelöscht, bevor Daylane wieder nach den Labels fragt.
    gmail.label("m-1", &["Label_7", "STARRED"]);
    account.sync_folder_locked("INBOX").await.unwrap();
    let labels = async || db::message_labels(setup.db(), &setup.id, "m-1").await;
    assert_eq!(labels().await, ["INBOX", "Label_7", "STARRED"]);
    account.sync_mail_now().await.unwrap();
    assert_eq!(labels().await, ["INBOX", "STARRED"]);
    setup.pair.close().await;
}
