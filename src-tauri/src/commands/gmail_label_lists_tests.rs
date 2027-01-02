//! Die Mails eines eigenen Labels, vom Öffnen bis zum Nachladen. Gmail ist nachgebaut
//! (`google::test_server`), die Mails sind erfunden.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use wiremock::matchers::path_regex;
use wiremock::{Mock, Request};

use super::gmail_changes_tests::{changed, marked_for_rules, with_rules};
use super::gmail_tests::{follow_older, ids, sorted, until};
use super::google_tests::Setup;
use super::*;
use crate::db::GmailLabel;
use crate::google::test_server::{Gmail, refusal};

pub(super) fn name_labels(gmail: &Gmail, labels: &[(&str, &str)]) {
    let labels = labels.iter();
    gmail.mailbox().labels = labels
        .map(|(id, name)| ((*id).to_owned(), (*name).to_owned()))
        .collect();
}

/// Mails mit dem Label, wie die Oberfläche sie zeigt, die neueste zuerst.
pub(super) async fn labeled(account: &AccountState, label_id: &str) -> Vec<String> {
    let rows = account.labeled_messages(label_id, 1_000).await.unwrap();
    rows.into_iter().map(|m| m.id).collect()
}

/// Konversationen mit dem Label: die Mail der Zeile und wie viele Mails sie zählt.
pub(super) async fn threads(account: &AccountState, label_id: &str) -> Vec<(String, i64)> {
    let rows = account.labeled_conversations(label_id, 1_000).await;
    let rows = rows.unwrap().into_iter();
    rows.map(|c| (c.latest.id, c.message_count)).collect()
}

/// Ein Feld jedes Labels, nach Name sortiert.
pub(super) async fn field(account: &AccountState, field: &str) -> Vec<Value> {
    let labels = serde_json::to_value(account.own_labels().await.unwrap()).unwrap();
    let labels = labels.as_array().unwrap().iter();
    labels.map(|label| label[field].clone()).collect()
}

async fn labels_to_load(account: &AccountState) -> Vec<String> {
    let lists = db::partly_synced_lists(&account.db, account.id()).await;
    let mut lists = lists.unwrap();
    lists.retain(|id| id.starts_with("Label_"));
    lists
}

/// Woran der Abgleich eines Labels scheitert.
async fn refused(account: &AccountState, label_id: &str) -> CommandError {
    account.sync_folder_locked(label_id).await.err().unwrap()
}

#[tokio::test]
async fn a_label_shows_its_mails_from_everywhere_but_trash_and_junk() {
    let setup = Setup::new("gmail-label-orte").await;
    let gmail = &setup.gmail;
    name_labels(gmail, &[("Label_1", "Verein"), ("Label_2", "Reise")]);
    gmail.add("archiv", &["Label_1", "UNREAD"]);
    gmail.add("eingang", &["INBOX", "Label_1", "Label_2", "UNREAD"]);
    gmail.reply("archiv", "gesendet", &["SENT", "Label_1"]);
    gmail.add("papierkorb", &["TRASH", "Label_1", "UNREAD"]);
    gmail.add("spam", &["SPAM", "Label_1", "UNREAD"]);
    gmail.reply("archiv", "ohne", &["INBOX"]);
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();
    // Was schon da ist, steht auch vor dem ersten Öffnen da.
    assert_eq!(labeled(&account, "Label_1").await, ["gesendet", "eingang"]);
    assert_eq!(field(&account, "unreadCount").await, [json!(1), json!(1)]);

    let sync = account.sync_folder_locked("Label_1").await.unwrap();
    assert!(sync.new_in_inbox.is_none());
    for folder in ["TRASH", "SPAM"] {
        account.sync_folder_locked(folder).await.unwrap();
    }
    assert_eq!(
        labeled(&account, "Label_1").await,
        ["gesendet", "eingang", "archiv"]
    );
    // Die Zeile richtet sich nach der neuesten Mail mit dem Label, zählt aber alle.
    let threads = threads(&account, "Label_1").await;
    let expected = [("gesendet", 3), ("eingang", 1)];
    assert_eq!(threads, expected.map(|(id, n)| (id.to_owned(), n)));
    assert_eq!(labeled(&account, "Label_2").await, ["eingang"]);
    // Jede gibt es nur einmal, und sie bleibt an ihrem Platz.
    assert_eq!(setup.count("message").await, 6);
    assert_eq!(setup.mails("#archive").await, ["archiv"]);
    let rows = account.labeled_messages("Label_1", 10).await.unwrap();
    let places: Vec<_> = rows.iter().map(|m| m.folder_id.as_str()).collect();
    assert_eq!(places, ["SENT", "INBOX", "#archive"]);
    assert_eq!(rows[1].labels, ["Label_1", "Label_2"]);
    assert_eq!(
        account.labeled_messages("Label_1", 2).await.unwrap().len(),
        2
    );
    assert_eq!(
        account
            .labeled_conversations("Label_1", 1)
            .await
            .unwrap()
            .len(),
        1
    );

    // „Reise“ kommt nach Name zuerst.
    assert_eq!(field(&account, "unreadCount").await, [json!(1), json!(2)]);
    gmail.unlabel("archiv", &["UNREAD"]);
    gmail.label("eingang", &["TRASH"]);
    gmail.unlabel("eingang", &["INBOX"]);
    changed(&account).await;
    assert_eq!(field(&account, "unreadCount").await, [json!(0), json!(0)]);
    assert_eq!(labeled(&account, "Label_1").await, ["gesendet", "archiv"]);
    assert!(labeled(&account, "Label_2").await.is_empty());
    setup.pair.close().await;
}

#[tokio::test]
async fn drafts_do_not_count_under_a_label() {
    let setup = Setup::new("gmail-label-entwurf").await;
    let gmail = &setup.gmail;
    name_labels(gmail, &[("Label_1", "Verein"), ("Label_2", "Reise")]);
    gmail.add("frage", &["INBOX", "Label_1"]);
    gmail.reply(
        "frage",
        "antwort",
        &["DRAFT", "Label_1", "Label_2", "UNREAD"],
    );
    gmail.add("allein", &["DRAFT", "Label_2"]);
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();
    for folder in ["DRAFT", "Label_1", "Label_2"] {
        account.sync_folder_locked(folder).await.unwrap();
    }

    assert_eq!(labeled(&account, "Label_1").await, ["frage"]);
    // Wie viele Mails die geöffnete Unterhaltung zeigt, sagt die Zahl weiterhin.
    assert_eq!(
        threads(&account, "Label_1").await,
        [("frage".to_owned(), 2)]
    );
    assert!(labeled(&account, "Label_2").await.is_empty());
    assert!(threads(&account, "Label_2").await.is_empty());
    assert_eq!(field(&account, "unreadCount").await, [json!(0), json!(0)]);

    assert_eq!(setup.mails("DRAFT").await, ["allein", "antwort"]);
    let opened = db::conversation_messages(&account.db, account.id(), "INBOX", "frage").await;
    let opened: Vec<_> = opened.unwrap().into_iter().map(|m| m.id).collect();
    assert_eq!(opened, ["frage", "antwort"]);
    setup.pair.close().await;
}

#[tokio::test]
async fn only_own_labels_have_a_list() {
    let setup = Setup::new("gmail-label-eigene").await;
    let gmail = &setup.gmail;
    name_labels(gmail, &[("Label_1", "Verein")]);
    gmail.add("m-1", &["INBOX", "UNREAD"]);
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();
    gmail.take_requests();

    for id in ["UNREAD", "INBOX", "Label_9", ""] {
        assert!(labeled(&account, id).await.is_empty(), "{id}");
        assert!(threads(&account, id).await.is_empty(), "{id}");
    }
    for id in ["UNREAD", "Label_9", ""] {
        assert_eq!(refused(&account, id).await.kind, ErrorKind::Other, "{id}");
    }
    assert!(gmail.take_requests().is_empty());
    // Ein Konto bei Microsoft kennt keine.
    let other = setup.pair.state.account(&setup.pair.a).unwrap();
    assert!(labeled(&other, "Label_1").await.is_empty());
    assert!(other.sync_folder_locked("Label_1").await.is_err());
    setup.pair.close().await;
}

/// Das Archiv hat noch niemand geöffnet.
#[tokio::test]
async fn opening_a_label_brings_the_newest_first_and_the_rest_by_itself() {
    let setup = Setup::new("gmail-label-nachladen").await;
    let gmail = &setup.gmail;
    name_labels(gmail, &[("Label_1", "Verein"), ("Label_2", "Leer")]);
    gmail.fill("a", 130, &["Label_1", "UNREAD"]);
    gmail.fill("b", 3, &[]);
    gmail.attach_to("a-130");
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();
    with_rules(&setup).await;
    assert_eq!(field(&account, "olderMissing").await, [true, true]);
    assert!(labels_to_load(&account).await.is_empty());
    gmail.take_requests();

    account.sync_folder_locked("Label_1").await.unwrap();
    assert_eq!(gmail.take_fetched().len(), 50);
    assert_eq!(labeled(&account, "Label_1").await, ids("a", 130, 81));
    let rows = account.labeled_messages("Label_1", 2).await.unwrap();
    let attachments: Vec<_> = rows.iter().map(|m| m.has_attachments).collect();
    assert_eq!(attachments, [true, false]);
    assert_eq!(labels_to_load(&account).await, ["Label_1"]);

    // Mittendrin startet Daylane neu.
    let account = setup.after_restart().await;
    assert!(setup.load_older(&account).await.is_empty());
    assert_eq!(labeled(&account, "Label_1").await, ids("a", 130, 1));
    assert_eq!(sorted(gmail.take_fetched()).len(), 80);
    assert_eq!(field(&account, "olderMissing").await, [true, false]);
    assert_eq!(field(&account, "unreadCount").await, [0, 130]);
    // Das Archiv hat damit noch niemand geöffnet.
    assert_eq!(setup.mails("#archive").await.len(), 130);
    assert!(marked_for_rules(&setup).await.is_empty());

    // Auch ein leeres Label ist irgendwann fertig.
    account.sync_folder_locked("Label_2").await.unwrap();
    assert_eq!(field(&account, "olderMissing").await, [false, false]);
    assert!(labeled(&account, "Label_2").await.is_empty());
    setup.pair.close().await;
}

#[tokio::test]
async fn a_long_label_is_read_page_by_page_even_after_a_restart() {
    let setup = Setup::new("gmail-label-lang").await;
    let gmail = &setup.gmail;
    name_labels(gmail, &[("Label_1", "Verein")]);
    gmail.fill("a", 520, &["Label_1"]);
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();
    let missing = async || setup.count("gmail_missing").await;
    account.sync_folder_locked("Label_1").await.unwrap();
    assert_eq!(missing().await, 500);
    // Die Marke der zweiten Seite ist damit vergessen; doppelt steht trotzdem nichts.
    let account = setup.after_restart().await;
    account.next_older_section(&mut Vec::new()).await.unwrap();
    assert_eq!(missing().await, 450);
    account.next_older_section(&mut Vec::new()).await.unwrap();
    assert_eq!(missing().await, 420);
    assert_eq!(labeled(&account, "Label_1").await, ids("a", 520, 371));
    assert_eq!(labels_to_load(&account).await, ["Label_1"]);
    setup.pair.close().await;
}

#[tokio::test]
async fn an_expired_state_restarts_started_labels() {
    let setup = Setup::new("gmail-label-abgelaufen").await;
    let gmail = &setup.gmail;
    name_labels(gmail, &[("Label_1", "Verein"), ("Label_2", "Reise")]);
    gmail.fill("a", 120, &["Label_1"]);
    gmail.add("r", &["Label_2"]);
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();
    account.sync_folder_locked("Label_1").await.unwrap();
    account.sync_folder_locked("Label_1").await.unwrap();

    // Davon erfährt Daylane nur noch über die Liste.
    gmail.add("neu", &["Label_1"]);
    gmail.label("a-120", &["Label_2"]);
    gmail.unlabel("a-119", &["Label_1"]);
    gmail.expire();
    account.sync_mail_now().await.unwrap();
    assert!(setup.load_older(&account).await.is_empty());
    setup.compare(&account).await;
    let mut expected = ids("a", 120, 1);
    expected.retain(|id| id != "a-119");
    expected.insert(0, "neu".to_owned());
    assert_eq!(labeled(&account, "Label_1").await, expected);
    // Das andere hat noch niemand geöffnet; seine übrigen Mails bleiben, wo sie sind.
    assert_eq!(labeled(&account, "Label_2").await, ["a-120"]);
    assert!(labels_to_load(&account).await.is_empty());
    setup.pair.close().await;
}

#[tokio::test]
async fn unknown_mail_that_gets_an_opened_label_is_fetched_but_not_new() {
    let setup = Setup::new("gmail-label-unbekannt").await;
    let gmail = &setup.gmail;
    name_labels(gmail, &[("Label_1", "Verein"), ("Label_2", "Reise")]);
    for id in ["a-1", "a-2", "a-3"] {
        gmail.add(id, &["UNREAD"]);
    }
    gmail.add("weg", &["TRASH", "Label_1"]);
    gmail.add("m-1", &["INBOX", "Label_1"]);
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();
    account.sync_folder_locked("Label_1").await.unwrap();
    with_rules(&setup).await;
    gmail.take_requests();

    gmail.label("a-1", &["Label_1"]);
    gmail.label("a-2", &["Label_2"]);
    gmail.label("a-3", &["Label_1"]);
    gmail.unlabel("a-3", &["Label_1"]);
    // Von den Labels einer Mail, die aus dem Papierkorb kommt, sagt Gmail hier nichts.
    gmail.unlabel("weg", &["TRASH"]);
    let sync = account.sync_mail_now().await.unwrap();
    assert!(super::gmail_changes_tests::new(&sync).is_empty());
    assert_eq!(sorted(gmail.take_fetched()), ["a-1", "weg"]);
    assert_eq!(labeled(&account, "Label_1").await, ["m-1", "weg", "a-1"]);
    assert!(marked_for_rules(&setup).await.is_empty());
    setup.pair.close().await;
}

#[tokio::test]
async fn without_an_opened_label_nothing_unknown_is_fetched() {
    let setup = Setup::new("gmail-label-ungeoeffnet").await;
    let gmail = &setup.gmail;
    name_labels(gmail, &[("Label_1", "Verein")]);
    gmail.add("a-1", &[]);
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();
    gmail.take_requests();
    gmail.label("a-1", &["Label_1"]);
    account.sync_mail_now().await.unwrap();
    assert!(gmail.take_fetched().is_empty());
    setup.pair.close().await;
}

/// Vom Archiv fehlen noch viele; eine davon bekommt ein Label, das gerade jemand ansieht.
#[tokio::test]
async fn a_missing_mail_goes_first_once_it_gets_an_opened_label() {
    let setup = Setup::new("gmail-label-vorziehen").await;
    let gmail = &setup.gmail;
    name_labels(gmail, &[("Label_1", "Verein")]);
    gmail.fill("a", 130, &[]);
    gmail.attach_to("a-1");
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();
    account.sync_folder_locked("#archive").await.unwrap();
    account.sync_folder_locked("Label_1").await.unwrap();
    assert_eq!(field(&account, "olderMissing").await, [false]);
    gmail.take_requests();

    gmail.label("a-1", &["Label_1"]);
    let sync = account.sync_mail_now().await.unwrap();
    assert!(super::gmail_changes_tests::new(&sync).is_empty());
    assert_eq!(gmail.take_fetched(), ["a-1"]);
    let rows = account.labeled_messages("Label_1", 10).await.unwrap();
    assert_eq!(rows.len(), 1);
    assert!(rows[0].has_attachments);
    setup.load_older(&account).await;
    assert_eq!(setup.mails("#archive").await.len(), 130);
    setup.pair.close().await;
}

#[tokio::test]
async fn a_renamed_label_keeps_its_mails_and_a_deleted_one_leaves_nothing() {
    let setup = Setup::new("gmail-label-geloescht").await;
    let gmail = &setup.gmail;
    name_labels(gmail, &[("Label_1", "Verein"), ("Label_2", "Reise")]);
    gmail.fill("a", 120, &["Label_1"]);
    gmail.fill("r", 120, &["Label_2"]);
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();
    for id in ["Label_1", "Label_2"] {
        account.sync_folder_locked(id).await.unwrap();
    }
    name_labels(gmail, &[("Label_1", "Chor"), ("Label_2", "Reise")]);
    account.sync_mail_now().await.unwrap();
    assert_eq!(field(&account, "name").await, ["Chor", "Reise"]);
    assert_eq!(labeled(&account, "Label_1").await.len(), 50);

    // Gelöscht, während Daylane nachlädt: Die übrigen gehen weiter.
    name_labels(gmail, &[("Label_2", "Reise")]);
    for n in 1..=120 {
        gmail.mailbox().forget_label(&format!("a-{n}"), "Label_1");
    }
    let account = setup.after_restart().await;
    db::clear_delta_link(setup.db(), &setup.id, &db::messages_resource("Label_1"))
        .await
        .unwrap();
    let error = refused(&account, "Label_1").await;
    assert_eq!(error.message, crate::texts::folders::label_gone());
    setup.load_older(&account).await;
    assert_eq!(labeled(&account, "Label_2").await.len(), 120);
    assert!(labeled(&account, "Label_1").await.is_empty());
    assert_eq!(field(&account, "name").await, ["Reise"]);
    let left: i64 = sqlx::query_scalar(
        "SELECT (SELECT COUNT(*) FROM sync_state
                 WHERE account_id = ?1 AND resource LIKE '%Label_1')
              + (SELECT COUNT(*) FROM gmail_missing
                 WHERE account_id = ?1 AND folder_id = 'Label_1')",
    )
    .bind(&setup.id)
    .fetch_one(setup.db())
    .await
    .unwrap();
    assert_eq!(left, 0);
    setup.pair.close().await;
}

/// Zwischen zwei Abschnitten des Nachladens verschwindet ein Label.
#[tokio::test]
async fn a_label_deleted_while_loading_holds_up_no_other() {
    let setup = Setup::new("gmail-label-unterwegs").await;
    let gmail = &setup.gmail;
    name_labels(gmail, &[("Label_1", "Verein"), ("Label_2", "Reise")]);
    gmail.fill("a", 120, &["Label_1"]);
    gmail.fill("r", 120, &["Label_2"]);
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();
    for id in ["Label_1", "Label_2"] {
        account.sync_folder_locked(id).await.unwrap();
    }
    let mut turn = vec!["Label_2".to_owned(), "Label_1".to_owned()];
    name_labels(gmail, &[("Label_2", "Reise")]);
    account.sync_mail_now().await.unwrap();
    assert!(
        account
            .next_older_section(&mut turn)
            .await
            .unwrap()
            .is_some()
    );
    assert!(turn.is_empty());
    assert_eq!(labeled(&account, "Label_2").await.len(), 100);
    setup.pair.close().await;
}

#[tokio::test]
async fn a_label_opened_without_a_connection_arrives_later() {
    let setup = Setup::new("gmail-label-offline").await;
    let gmail = &setup.gmail;
    name_labels(gmail, &[("Label_1", "Verein")]);
    gmail.fill("a", 70, &["Label_1"]);
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();
    let broken = |_: &Request| std::io::Error::from(std::io::ErrorKind::ConnectionReset);
    Mock::given(path_regex("^/gmail/"))
        .respond_with_err(broken)
        .up_to_n_times(1)
        .with_priority(1)
        .mount(&setup.google)
        .await;
    let error = refused(&account, "Label_1").await;
    assert_eq!(error.kind, ErrorKind::Network);
    assert_eq!(field(&account, "olderMissing").await, [true]);

    let (following, reported) = follow_older(&account);
    account.older_mail.notify_one();
    until(|| reported.lock().unwrap().iter().sum::<usize>() == 70).await;
    assert_eq!(labeled(&account, "Label_1").await, ids("a", 70, 1));
    setup.pair.state.dismiss(&setup.id).await.unwrap();
    following.await.unwrap();
    setup.pair.close().await;
}

/// Ein Fehler von Gmail ist noch kein gelöschtes Label.
#[tokio::test]
async fn a_refused_list_does_not_remove_a_label() {
    let setup = Setup::new("gmail-label-abgelehnt").await;
    let gmail = &setup.gmail;
    name_labels(gmail, &[("Label_1", "Verein")]);
    gmail.add("m", &["INBOX", "Label_1"]);
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();
    let refuses = std::sync::Arc::new(AtomicBool::new(true));
    gmail.mailbox().refuse = Some(Box::new({
        let refuses = refuses.clone();
        move |path| {
            let refused = refuses.load(Relaxed) && path.contains("Label_1");
            refused.then(|| refusal(400, "invalidArgument"))
        }
    }));
    let error = refused(&account, "Label_1").await;
    assert_ne!(error.message, crate::texts::folders::label_gone());
    assert_eq!(labeled(&account, "Label_1").await, ["m"]);
    refuses.store(false, Relaxed);
    account.sync_folder_locked("Label_1").await.unwrap();
    assert_eq!(field(&account, "olderMissing").await, [false]);
    setup.pair.close().await;
}

/// Die Grenze ist weit über dem, was eine Abfrage braucht; ohne Index dauerte es Minuten.
#[tokio::test]
async fn a_label_with_very_many_mails_stays_fast() {
    const MAILS: i64 = 50_000;
    let setup = Setup::new("gmail-label-gross").await;
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();
    let labels = ["Label_1", "Label_2"].map(|id| GmailLabel {
        id: id.to_owned(),
        name: id.to_owned(),
        kind: Some("user".to_owned()),
        ..GmailLabel::default()
    });
    db::set_gmail_labels(setup.db(), &setup.id, &labels)
        .await
        .unwrap();
    for sql in [
        "WITH RECURSIVE n (n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM n WHERE n < ?2)
         INSERT INTO message (account_id, id, folder_id, conversation_id, received_at, is_read)
         SELECT ?1, 'm-' || n, CASE n % 3 WHEN 0 THEN 'INBOX' ELSE '#archive' END,
                't-' || (n / 2), strftime('%Y-%m-%dT%H:%M:%SZ', 1700000000 + 60 * n, 'unixepoch'),
                n % 50 <> 0 FROM n",
        "WITH RECURSIVE n (n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM n WHERE n < ?2)
         INSERT INTO message_label (account_id, message_id, label_id)
         SELECT ?1, 'm-' || n, 'Label_1' FROM n",
    ] {
        let query = sqlx::query(sql).bind(&setup.id).bind(MAILS);
        query.execute(setup.db()).await.unwrap();
    }

    // Dazu warten noch viele eigene Änderungen.
    sqlx::query(
        "WITH RECURSIVE n (n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM n WHERE n < 2000)
         INSERT INTO pending_op (account_id, id, seq, entity, kind, target_id, label, payload)
         SELECT ?1, 'op-' || n, n, 'mail', 'label', 'm-' || n, '',
                '{\"op\":\"label\",\"add\":[\"Label_2\"],\"remove\":[]}' FROM n",
    )
    .bind(&setup.id)
    .execute(setup.db())
    .await
    .unwrap();

    let start = Instant::now();
    assert_eq!(
        account
            .labeled_messages("Label_1", 100)
            .await
            .unwrap()
            .len(),
        100
    );
    let messages = start.elapsed();
    assert_eq!(
        account
            .labeled_conversations("Label_1", 100)
            .await
            .unwrap()
            .len(),
        100
    );
    let conversations = start.elapsed() - messages;
    assert_eq!(field(&account, "unreadCount").await, [MAILS / 50, 40]);
    let total = start.elapsed();
    println!(
        "{messages:?} {conversations:?} {:?}",
        total - messages - conversations
    );
    assert!(total < Duration::from_secs(10), "{total:?}");
    let given = account.labeled_messages("Label_2", 5_000).await.unwrap();
    assert_eq!(given.len(), 2_000);
    setup.pair.close().await;
}
