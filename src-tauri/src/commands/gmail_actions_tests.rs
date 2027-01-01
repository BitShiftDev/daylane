//! Eigene Änderungen an Mails bei Gmail, von der Aktion bis zum nächsten Abgleich: Was lokal
//! gleich zu sehen ist, was Gmail erfährt und was danach auf beiden Seiten gilt. Gmail ist
//! nachgebaut (`google::test_server`), die Mails sind erfunden.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::Duration;

use serde_json::{Value, json};
use wiremock::matchers::path_regex;
use wiremock::{Mock, Request, ResponseTemplate};

use super::gmail_changes_tests::{changed, marked_for_rules, new, shown, with_rules};
use super::gmail_comparison_tests::synced;
use super::gmail_tests::until;
use super::google_tests::Setup;
use super::pending_changes::ChangeArea;
use super::*;
use crate::db::PendingStatus;
use crate::google::test_server::{Gmail, refusal};
use crate::google::{show_labels, with_changes};
use crate::model::{MailAction, MailOp, Message, PendingChange};
use crate::sync::PendingReport;
use crate::sync::mail_ops::Listed;

/// Lange genug, damit währenddessen etwas anderes geschehen kann.
const ON_THE_WAY: Duration = Duration::from_millis(300);

/// Wendet eine Aktion auf diese Mails an, wie die Oberfläche es tut, ohne sie schon zu senden.
pub(super) async fn act(
    account: &AccountState,
    folder: &str,
    ids: &[&str],
    action: &MailAction,
) -> CommandResult<usize> {
    act_on(account, folder, ids, false, action).await
}

pub(super) async fn act_on(
    account: &AccountState,
    list: impl Into<Listed<'_>>,
    ids: &[&str],
    whole_conversations: bool,
    action: &MailAction,
) -> CommandResult<usize> {
    let list = list.into();
    let ids: Vec<String> = ids.iter().map(|id| (*id).to_owned()).collect();
    let messages = account
        .mail_to_change(list, &ids, whole_conversations, action)
        .await?;
    account
        .queue_mail_action(list, &ids, &messages, action)
        .await
}

pub(super) fn to(folder_id: &str) -> MailAction {
    MailAction::Move {
        folder_id: folder_id.into(),
    }
}

/// Gibt und nimmt Labels; mit `folder_id` zieht die Mail dabei um.
pub(super) fn label(add: &[&str], remove: &[&str], folder_id: Option<&str>) -> MailAction {
    let owned = |ids: &[&str]| ids.iter().map(|id| (*id).to_owned()).collect();
    MailAction::Label {
        add: owned(add),
        remove: owned(remove),
        folder_id: folder_id.map(str::to_owned),
    }
}

/// Schickt, was wartet.
pub(super) async fn send(account: &AccountState) -> PendingReport {
    account.process_pending_now().await.unwrap()
}

pub(super) async fn sent(account: &AccountState) -> usize {
    let report = send(account).await;
    assert_eq!((report.deferred, report.failed), (0, 0));
    report.done
}

/// Was wartet oder abgelehnt ist, soll gleich noch einmal hinaus.
pub(super) async fn retry(account: &AccountState) {
    for op in db::list_pending_ops(&account.db, account.id())
        .await
        .unwrap()
    {
        assert!(
            db::requeue_op(&account.db, account.id(), &op.id)
                .await
                .unwrap()
        );
    }
}

/// Platz, gelesen und Kennzeichnung einer Mail, ohne die Labels.
pub(super) async fn place(setup: &Setup, id: &str) -> String {
    let shown = shown(setup, id).await.unwrap();
    shown.split(" [").next().unwrap().to_owned()
}

/// Alle und ungelesene Mails je Ordner; `None`, wo Gmail keine Zahlen nennt.
pub(super) async fn counts(setup: &Setup) -> BTreeMap<String, (Option<i64>, Option<i64>)> {
    let sql = "SELECT id, total_count, unread_count FROM mail_folder WHERE account_id = ?";
    let rows: Vec<(String, Option<i64>, Option<i64>)> = sqlx::query_as(sql)
        .bind(&setup.id)
        .fetch_all(setup.db())
        .await
        .unwrap();
    rows.into_iter()
        .map(|(id, total, unread)| (id, (total, unread)))
        .collect()
}

/// Nach dem nächsten Abgleich ist alles, wie es schon zu sehen war.
pub(super) async fn assert_settled(setup: &Setup, account: &AccountState, ids: &[&str]) {
    let mut before = Vec::new();
    for id in ids {
        before.push(shown(setup, id).await);
    }
    let counted = counts(setup).await;
    let sync = account.sync_mail_now().await.unwrap();
    assert!(new(&sync).is_empty());
    let summary = sync.summary;
    assert_eq!((summary.folders_changed, summary.messages_changed), (0, 0));
    for (id, before) in ids.iter().zip(before) {
        assert_eq!(shown(setup, id).await, before, "{id}");
        let labels = db::message_labels(setup.db(), &setup.id, id).await;
        assert_eq!(setup.gmail.labels_of(id).unwrap_or_default(), labels);
    }
    assert_eq!(counts(setup).await, counted);
    assert_eq!(setup.count("pending_op").await, 0);
}

/// Gmail braucht für die Antworten auf Anfragen an `path` lange, wirken sie auch schon.
pub(super) fn slow_down(gmail: &Gmail, path: &'static str) {
    gmail.mailbox().rewrite = Some(Box::new(move |asked, answer| {
        if asked.contains(path) {
            answer.set_delay(ON_THE_WAY)
        } else {
            answer
        }
    }));
}

/// Wartet, bis eine Anfrage an `path` bei Gmail ist.
pub(super) async fn asked(gmail: &Gmail, path: &str) {
    until(|| gmail.take_requests().iter().any(|r| r.contains(path))).await;
}

pub(super) fn sending(account: &Arc<AccountState>) -> tokio::task::JoinHandle<PendingReport> {
    let account = account.clone();
    tokio::spawn(async move { send(&account).await })
}

/// Lehnt Änderungen an Mails so ab, die ersten `times`-mal.
pub(super) fn refuse_changes(
    gmail: &Gmail,
    times: usize,
    refusal: impl Fn() -> ResponseTemplate + Send + 'static,
) {
    let refused = AtomicUsize::new(0);
    gmail.mailbox().refuse = Some(Box::new(move |path| {
        let is_due = path.ends_with("/modify") && refused.fetch_add(1, Relaxed) < times;
        is_due.then(&refusal)
    }));
}

/// ID und Labels einer Mail, der Ordner, aus dem heraus eine Aktion sie trifft, was Gmail dazu
/// gefragt wird und wie sie danach dasteht.
type Case = (
    &'static str,
    &'static [&'static str],
    &'static str,
    MailAction,
    Value,
    &'static str,
);

#[tokio::test]
async fn every_action_reaches_gmail_and_stays_as_shown() {
    let setup = Setup::new("gmail-aktionen").await;
    let gmail = &setup.gmail;
    let mails: [Case; 13] = [
        (
            "neu",
            &["INBOX", "UNREAD"],
            "INBOX",
            MailAction::MarkRead,
            json!({ "removeLabelIds": ["UNREAD"] }),
            "INBOX gelesen notFlagged",
        ),
        (
            "gelesen",
            &["INBOX"],
            "INBOX",
            MailAction::MarkUnread,
            json!({ "addLabelIds": ["UNREAD"] }),
            "INBOX ungelesen notFlagged",
        ),
        (
            "markiert",
            &["INBOX"],
            "INBOX",
            MailAction::Flag,
            json!({ "addLabelIds": ["STARRED"] }),
            "INBOX gelesen flagged",
        ),
        (
            "erledigt",
            &["INBOX", "STARRED"],
            "INBOX",
            MailAction::Unflag,
            json!({ "removeLabelIds": ["STARRED"] }),
            "INBOX gelesen notFlagged",
        ),
        (
            "alt",
            &["INBOX", "UNREAD"],
            "INBOX",
            MailAction::Archive,
            json!({ "removeLabelIds": ["INBOX", "SPAM", "TRASH"] }),
            "#archive ungelesen notFlagged",
        ),
        (
            "weg",
            &["INBOX", "UNREAD"],
            "INBOX",
            MailAction::Delete,
            json!({ "addLabelIds": ["TRASH"], "removeLabelIds": ["INBOX", "SPAM"] }),
            "TRASH ungelesen notFlagged",
        ),
        (
            "werbung",
            &["INBOX"],
            "INBOX",
            to("SPAM"),
            json!({ "addLabelIds": ["SPAM"], "removeLabelIds": ["INBOX", "TRASH"] }),
            "SPAM gelesen notFlagged",
        ),
        (
            "kein-spam",
            &["SPAM", "UNREAD"],
            "SPAM",
            to("INBOX"),
            json!({ "addLabelIds": ["INBOX"], "removeLabelIds": ["SPAM", "TRASH"] }),
            "INBOX ungelesen notFlagged",
        ),
        (
            "doch-nicht",
            &["TRASH"],
            "TRASH",
            to("INBOX"),
            json!({ "addLabelIds": ["INBOX"], "removeLabelIds": ["SPAM", "TRASH"] }),
            "INBOX gelesen notFlagged",
        ),
        (
            "aus-dem-archiv",
            &[],
            "#archive",
            to("INBOX"),
            json!({ "addLabelIds": ["INBOX"], "removeLabelIds": ["SPAM", "TRASH"] }),
            "INBOX gelesen notFlagged",
        ),
        (
            "gesendet",
            &["SENT"],
            "SENT",
            MailAction::Delete,
            json!({ "addLabelIds": ["TRASH"], "removeLabelIds": ["INBOX", "SPAM"] }),
            "TRASH gelesen notFlagged",
        ),
        (
            "gesendet-zurueck",
            &["SENT", "TRASH"],
            "TRASH",
            to("SENT"),
            json!({ "removeLabelIds": ["INBOX", "SPAM", "TRASH"] }),
            "SENT gelesen notFlagged",
        ),
        (
            "an-mich",
            &["INBOX", "SENT", "UNREAD"],
            "INBOX",
            MailAction::Archive,
            json!({ "removeLabelIds": ["INBOX", "SPAM", "TRASH"] }),
            "SENT ungelesen notFlagged",
        ),
    ];
    for (id, labels, ..) in &mails {
        gmail.add(id, labels);
    }
    let account = synced(&setup).await;
    for (id, _, folder, action, request, expected) in &mails {
        gmail.take_requests();
        let before = setup.gmail.labels_of(id).unwrap();
        assert_eq!(act(&account, folder, &[id], action).await.unwrap(), 1);
        assert_eq!(place(&setup, id).await, *expected, "{id}, sofort");
        assert!(gmail.take_requests().is_empty());
        let labels = db::message_labels(setup.db(), &setup.id, id).await;
        assert_eq!(labels, before, "{id}: So sagt es Gmail bisher");

        assert_eq!(sent(&account).await, 1);
        let modified = gmail.take_modified();
        assert_eq!(modified, [((*id).to_owned(), request.clone())]);
        assert_eq!(gmail.take_requests(), [format!("messages/{id}/modify")]);
        assert_eq!(place(&setup, id).await, *expected, "{id}, angenommen");
        assert_settled(&setup, &account, &[id]).await;

        // Noch einmal ändert sich nichts, und es geht nichts hinaus.
        if *action != MailAction::Delete {
            let folder = expected.split(' ').next().unwrap();
            assert_eq!(act(&account, folder, &[id], action).await.unwrap(), 0);
        }
    }
    assert_eq!(setup.count("pending_op").await, 0);
    assert_eq!(counts(&setup).await["#archive"], (None, None));
    setup.pair.close().await;
}

#[tokio::test]
async fn sent_mail_has_no_other_archive_and_comes_back_from_the_trash() {
    let setup = Setup::new("gmail-gesendet").await;
    let gmail = &setup.gmail;
    gmail.add("gesendet", &["SENT"]);
    gmail.add("an-mich", &["INBOX", "SENT"]);
    let account = synced(&setup).await;
    let both = ["gesendet", "an-mich"];

    let archived = act(&account, "SENT", &["gesendet"], &MailAction::Archive).await;
    assert_eq!(archived.unwrap(), 0);
    // Die Mail an sich selbst liegt auch in „Gesendet“, bevor sie dorthin kommt.
    assert_eq!(
        act(&account, "INBOX", &["an-mich"], &to("SENT"))
            .await
            .unwrap(),
        1
    );
    assert_eq!(place(&setup, "an-mich").await, "SENT gelesen notFlagged");
    assert_eq!(
        act(&account, "SENT", &both, &MailAction::Delete)
            .await
            .unwrap(),
        2
    );
    assert_eq!(sent(&account).await, 2, "nur das letzte Ziel");
    assert_eq!(setup.mails("TRASH").await, ["an-mich", "gesendet"]);
    assert_settled(&setup, &account, &both).await;

    assert_eq!(act(&account, "TRASH", &both, &to("SENT")).await.unwrap(), 2);
    assert_eq!(sent(&account).await, 2);
    assert_eq!(setup.mails("SENT").await, ["an-mich", "gesendet"]);
    assert_settled(&setup, &account, &both).await;
    setup.pair.close().await;
}

#[tokio::test]
async fn what_happens_in_the_browser_meanwhile_is_not_lost() {
    let setup = Setup::new("gmail-browser").await;
    let gmail = &setup.gmail;
    gmail.mailbox().labels = vec![("Label_1".to_owned(), "Verein".to_owned())];
    for id in ["feld", "anderes", "platz", "label", "fort", "papierkorb"] {
        gmail.add(id, &["INBOX", "UNREAD"]);
    }
    let account = synced(&setup).await;
    let all = ["feld", "anderes", "platz", "label", "fort", "papierkorb"];
    let inbox = "INBOX";
    for (ids, action) in [
        (&["feld", "fort"][..], MailAction::MarkRead),
        (&["anderes", "label", "papierkorb"], MailAction::Archive),
        (&["platz"], MailAction::Flag),
    ] {
        let count = act(&account, inbox, ids, &action).await.unwrap();
        assert_eq!(count, ids.len());
    }

    gmail.unlabel("feld", &["UNREAD"]);
    gmail.label("feld", &["UNREAD"]);
    gmail.label("anderes", &["STARRED"]);
    gmail.unlabel("platz", &["INBOX"]);
    gmail.label("label", &["Label_1"]);
    gmail.delete("fort");
    gmail.unlabel("papierkorb", &["INBOX"]);
    gmail.label("papierkorb", &["TRASH"]);
    // Was noch nicht gesendet ist, gilt weiter; alles andere kommt dazu.
    changed(&account).await;
    let expected = [
        ("feld", Some("INBOX gelesen notFlagged [INBOX UNREAD]")),
        (
            "anderes",
            Some("#archive ungelesen flagged [INBOX STARRED UNREAD]"),
        ),
        ("platz", Some("#archive ungelesen flagged [UNREAD]")),
        (
            "label",
            Some("#archive ungelesen notFlagged [INBOX Label_1 UNREAD]"),
        ),
        ("fort", None),
        (
            "papierkorb",
            Some("#archive ungelesen notFlagged [TRASH UNREAD]"),
        ),
    ];
    for (id, expected) in expected {
        assert_eq!(shown(&setup, id).await.as_deref(), expected, "{id}");
    }

    sent(&account).await;
    let expected = [
        ("feld", "INBOX gelesen notFlagged [INBOX]"),
        ("anderes", "#archive ungelesen flagged [STARRED UNREAD]"),
        ("platz", "#archive ungelesen flagged [STARRED UNREAD]"),
        ("label", "#archive ungelesen notFlagged [Label_1 UNREAD]"),
        ("papierkorb", "#archive ungelesen notFlagged [UNREAD]"),
    ];
    for (id, expected) in expected {
        assert_eq!(shown(&setup, id).await.as_deref(), Some(expected), "{id}");
    }
    account.sync_mail_now().await.unwrap();
    assert_settled(&setup, &account, &all).await;
    setup.pair.close().await;
}

#[tokio::test]
async fn mail_gone_at_gmail_disappears_with_the_change() {
    let setup = Setup::new("gmail-fort").await;
    let gmail = &setup.gmail;
    gmail.fill("m", 2, &["INBOX"]);
    let account = synced(&setup).await;
    act(&account, "INBOX", &["m-1", "m-2"], &MailAction::Archive)
        .await
        .unwrap();
    gmail.delete("m-1");
    assert_eq!(sent(&account).await, 2);
    assert_eq!(shown(&setup, "m-1").await, None);
    assert_eq!(setup.mails("#archive").await, ["m-2"]);
    account.sync_mail_now().await.unwrap();
    assert_settled(&setup, &account, &["m-1", "m-2"]).await;
    setup.pair.close().await;
}

#[tokio::test]
async fn older_changes_do_not_undo_a_newer_own_one() {
    let setup = Setup::new("gmail-ueberholt").await;
    let gmail = &setup.gmail;
    gmail.add("m", &["INBOX", "UNREAD"]);
    let account = synced(&setup).await;
    gmail.unlabel("m", &["UNREAD"]);

    // Der Abgleich weiß schon, dass sie gelesen ist, und hat es noch nicht gespeichert.
    slow_down(gmail, "history");
    gmail.take_requests();
    let syncing = tokio::spawn({
        let account = account.clone();
        async move { changed(&account).await }
    });
    asked(gmail, "history").await;
    for action in [MailAction::MarkRead, MailAction::MarkUnread] {
        act(&account, "INBOX", &["m"], &action).await.unwrap();
    }
    assert_eq!(sent(&account).await, 1);
    syncing.await.unwrap();
    assert_eq!(gmail.labels_of("m").unwrap(), ["INBOX", "UNREAD"]);
    assert_eq!(
        shown(&setup, "m").await.unwrap(),
        "INBOX ungelesen notFlagged [INBOX UNREAD]"
    );
    setup.pair.close().await;
}

#[tokio::test]
async fn an_older_answer_does_not_undo_newer_changes() {
    let setup = Setup::new("gmail-alte-antwort").await;
    let gmail = &setup.gmail;
    gmail.add("m", &["INBOX", "UNREAD"]);
    let account = synced(&setup).await;
    act(&account, "INBOX", &["m"], &MailAction::MarkRead)
        .await
        .unwrap();

    slow_down(gmail, "modify");
    gmail.take_requests();
    let sending = sending(&account);
    asked(gmail, "modify").await;
    gmail.label("m", &["STARRED"]);
    account.sync_mail_now().await.unwrap();
    assert_eq!(sending.await.unwrap().done, 1);
    assert_eq!(
        shown(&setup, "m").await.unwrap(),
        "INBOX gelesen flagged [INBOX STARRED]"
    );
    assert_settled(&setup, &account, &["m"]).await;
    setup.pair.close().await;
}

/// Ein Vergleich steht aus, und lokal fehlt noch, dass `m` gelesen ist.
async fn with_comparison_due(test: &str) -> (Setup, Arc<AccountState>) {
    let setup = Setup::new(test).await;
    setup.gmail.add("m", &["INBOX", "UNREAD"]);
    let account = synced(&setup).await;
    setup.gmail.unlabel("m", &["UNREAD"]);
    setup.gmail.expire();
    account.sync_mail_now().await.unwrap();
    assert!(place(&setup, "m").await.contains("ungelesen"));
    (setup, account)
}

#[tokio::test]
async fn an_older_comparison_does_not_undo_a_newer_own_change() {
    let (setup, account) = with_comparison_due("gmail-alter-vergleich").await;
    let gmail = &setup.gmail;
    slow_down(gmail, "history");
    gmail.take_requests();
    let comparing = tokio::spawn({
        let account = account.clone();
        async move { while account.next_comparison_section().await.unwrap().is_some() {} }
    });
    // Die Listen sind gelesen, gespeichert ist noch nichts.
    asked(gmail, "history").await;
    for action in [MailAction::MarkRead, MailAction::MarkUnread] {
        act(&account, "INBOX", &["m"], &action).await.unwrap();
    }
    assert_eq!(sent(&account).await, 1);
    comparing.await.unwrap();
    assert_eq!(
        shown(&setup, "m").await.unwrap(),
        "INBOX ungelesen notFlagged [INBOX UNREAD]"
    );
    account.sync_mail_now().await.unwrap();
    assert_settled(&setup, &account, &["m"]).await;
    setup.pair.close().await;
}

#[tokio::test]
async fn an_older_answer_does_not_undo_a_newer_comparison() {
    let (setup, account) = with_comparison_due("gmail-neuer-vergleich").await;
    let gmail = &setup.gmail;
    act(&account, "INBOX", &["m"], &MailAction::Delete)
        .await
        .unwrap();
    slow_down(gmail, "modify");
    gmail.take_requests();
    let sending = sending(&account);
    asked(gmail, "modify").await;
    gmail.label("m", &["STARRED"]);
    setup.compare(&account).await;
    assert_eq!(sending.await.unwrap().done, 1);
    assert_eq!(
        shown(&setup, "m").await.unwrap(),
        "TRASH gelesen flagged [STARRED TRASH]"
    );
    account.sync_mail_now().await.unwrap();
    assert_settled(&setup, &account, &["m"]).await;
    setup.pair.close().await;
}

#[tokio::test]
async fn toggling_sends_once_and_the_last_one_counts() {
    let setup = Setup::new("gmail-umschalten").await;
    let gmail = &setup.gmail;
    gmail.add("m", &["INBOX", "UNREAD"]);
    let account = synced(&setup).await;
    for action in [
        MailAction::MarkRead,
        MailAction::MarkUnread,
        MailAction::MarkRead,
    ] {
        assert_eq!(act(&account, "INBOX", &["m"], &action).await.unwrap(), 1);
    }
    for folder in ["SPAM", "TRASH", "#archive"] {
        act(&account, "INBOX", &["m"], &to(folder)).await.unwrap();
    }
    assert_eq!(sent(&account).await, 2);
    assert_eq!(gmail.take_modified().len(), 2);
    assert_settled(&setup, &account, &["m"]).await;

    // Während die eine unterwegs ist, folgt schon die nächste.
    act(&account, "#archive", &["m"], &MailAction::MarkUnread)
        .await
        .unwrap();
    slow_down(gmail, "modify");
    gmail.take_requests();
    let sending = sending(&account);
    asked(gmail, "modify").await;
    act(&account, "#archive", &["m"], &MailAction::MarkRead)
        .await
        .unwrap();
    assert_eq!(sending.await.unwrap().done, 1);
    assert_eq!(
        shown(&setup, "m").await.unwrap(),
        "#archive gelesen notFlagged [UNREAD]"
    );
    gmail.mailbox().rewrite = None;
    assert_eq!(sent(&account).await, 1);
    assert_settled(&setup, &account, &["m"]).await;
    assert!(gmail.labels_of("m").unwrap().is_empty());
    setup.pair.close().await;
}

#[tokio::test]
async fn answers_without_labels_are_asked_for() {
    let setup = Setup::new("gmail-wortkarg").await;
    let gmail = &setup.gmail;
    gmail.fill("m", 2, &["INBOX", "UNREAD"]);
    let account = synced(&setup).await;
    gmail.mailbox().hides_labels = true;
    gmail.label("m-1", &["STARRED"]);
    act(&account, "INBOX", &["m-1"], &MailAction::Archive)
        .await
        .unwrap();
    gmail.take_requests();
    assert_eq!(sent(&account).await, 1);
    assert_eq!(
        gmail.take_requests(),
        ["messages/m-1/modify", "messages/m-1"]
    );
    assert_eq!(
        shown(&setup, "m-1").await.unwrap(),
        "#archive ungelesen flagged [STARRED UNREAD]"
    );

    // Unleserlich ist auch angenommen.
    gmail.mailbox().rewrite = Some(Box::new(|path, answer| {
        if path.ends_with("/modify") {
            ResponseTemplate::new(200).set_body_string("kaputt")
        } else {
            answer
        }
    }));
    act(&account, "INBOX", &["m-2"], &MailAction::Delete)
        .await
        .unwrap();
    assert_eq!(sent(&account).await, 1);
    account.sync_mail_now().await.unwrap();
    assert_settled(&setup, &account, &["m-1", "m-2"]).await;
    setup.pair.close().await;
}

#[tokio::test]
async fn outages_delay_a_change_but_lose_nothing() {
    let setup = Setup::new("gmail-ausfall").await;
    let gmail = &setup.gmail;
    gmail.fill("m", 2, &["INBOX", "UNREAD"]);
    let account = synced(&setup).await;
    let expected = "#archive ungelesen notFlagged";
    let both = ["m-1", "m-2"];
    act(&account, "INBOX", &both, &MailAction::Archive)
        .await
        .unwrap();
    let waits = async |reason: &str| {
        let report = send(&account).await;
        assert_eq!((report.done, report.deferred), (0, 1), "{reason}");
        account.sync_mail_now().await.unwrap();
        for id in both {
            assert_eq!(place(&setup, id).await, expected, "{reason}");
        }
        assert_eq!(setup.count("pending_op").await, 2, "{reason}");
        retry(&account).await;
    };

    refuse_changes(gmail, 1, || refusal(503, "backendError"));
    waits("Störung").await;
    refuse_changes(gmail, 1, || refusal(429, "rateLimitExceeded"));
    waits("gedrosselt").await;
    let broken = |_: &Request| std::io::Error::from(std::io::ErrorKind::ConnectionReset);
    Mock::given(path_regex("/modify$"))
        .respond_with_err(broken)
        .up_to_n_times(1)
        .with_priority(1)
        .mount(&setup.google)
        .await;
    waits("ohne Verbindung").await;
    // Gmail hat sie angenommen, nur die Antwort geht verloren.
    gmail.mailbox().rewrite = Some(Box::new(|path, answer| {
        if path.ends_with("/modify") {
            refusal(502, "backendError")
        } else {
            answer
        }
    }));
    waits("Antwort verloren").await;
    gmail.mailbox().rewrite = None;

    // Nach einem Neustart geht es weiter; ein abgelaufenes Token stört nicht.
    let account = setup.after_restart().await;
    refuse_changes(gmail, 1, || refusal(401, "authError"));
    assert_eq!(sent(&account).await, 2);
    for id in both {
        assert_eq!(gmail.labels_of(id).unwrap(), ["UNREAD"]);
    }
    account.sync_mail_now().await.unwrap();
    assert_settled(&setup, &account, &both).await;
    setup.pair.close().await;
}

#[tokio::test]
async fn refused_changes_can_be_tried_again_or_dropped() {
    let setup = Setup::new("gmail-abgewiesen").await;
    let gmail = &setup.gmail;
    gmail.fill("m", 2, &["INBOX", "UNREAD"]);
    let account = synced(&setup).await;
    let counted = counts(&setup).await;
    let both = ["m-1", "m-2"];
    act(&account, "INBOX", &both, &MailAction::Delete)
        .await
        .unwrap();
    refuse_changes(gmail, 2, || refusal(400, "invalidArgument"));
    assert_eq!(send(&account).await.failed, 2);
    gmail.label("m-2", &["STARRED"]);
    changed(&account).await;
    let waiting = account.waiting_changes(ChangeArea::Mail).await.unwrap();
    let waiting = serde_json::to_value(waiting).unwrap();
    for (change, id) in waiting.as_array().unwrap().iter().zip(both) {
        assert_eq!(change["action"], "move");
        assert_eq!(change["folderRole"], "deleteditems");
        assert_eq!(change["status"], "failed");
        assert!(place(&setup, id).await.starts_with("TRASH"), "{id}");
    }

    let first = waiting[0]["id"].as_str().unwrap();
    assert!(db::requeue_op(setup.db(), &setup.id, first).await.unwrap());
    assert_eq!(sent(&account).await, 1);
    let second = waiting[1]["id"].as_str().unwrap();
    account.discard_change(second).await.unwrap();
    assert_eq!(
        shown(&setup, "m-2").await.unwrap(),
        "INBOX ungelesen flagged [INBOX STARRED UNREAD]"
    );
    assert_eq!(gmail.labels_of("m-1").unwrap(), ["TRASH", "UNREAD"]);
    // Verwerfen ändert die Zahlen der Ordner nicht, das tut der nächste Abruf.
    account.sync_mail_now().await.unwrap();
    assert_eq!(counts(&setup).await["INBOX"], (Some(1), Some(1)));
    assert_eq!(counted["INBOX"], (Some(2), Some(2)));
    assert_settled(&setup, &account, &both).await;
    setup.pair.close().await;
}

#[tokio::test]
async fn an_answer_for_mail_that_is_gone_creates_nothing() {
    let setup = Setup::new("gmail-geist").await;
    let gmail = &setup.gmail;
    gmail.add("m", &["INBOX"]);
    let account = synced(&setup).await;
    act(&account, "INBOX", &["m"], &MailAction::Archive)
        .await
        .unwrap();
    slow_down(gmail, "modify");
    gmail.take_requests();
    let sending = sending(&account);
    asked(gmail, "modify").await;
    let mut conn = setup.db().acquire().await.unwrap();
    db::delete_message_anywhere(&mut conn, &setup.id, "m")
        .await
        .unwrap();
    drop(conn);
    sending.await.unwrap();
    for table in ["message", "message_label", "pending_op"] {
        assert_eq!(setup.count(table).await, 0, "{table}");
    }
    setup.pair.close().await;
}

#[tokio::test]
async fn whole_conversations_leave_drafts_and_own_replies_alone() {
    let setup = Setup::new("gmail-unterhaltung").await;
    let gmail = &setup.gmail;
    gmail.add("frage", &["INBOX", "UNREAD"]);
    gmail.reply("frage", "antwort", &["SENT"]);
    gmail.reply("frage", "nachtrag", &["INBOX", "UNREAD"]);
    gmail.reply("frage", "entwurf", &["DRAFT", "UNREAD"]);
    let account = synced(&setup).await;
    let all = ["frage", "antwort", "nachtrag", "entwurf"];

    for (action, count) in [(MailAction::MarkRead, 2), (MailAction::Archive, 2)] {
        let changed = act_on(&account, "INBOX", &["nachtrag"], true, &action).await;
        assert_eq!(changed.unwrap(), count, "{action:?}");
    }
    assert_eq!(sent(&account).await, 4);
    let modified = gmail.take_modified();
    assert!(
        modified
            .iter()
            .all(|(id, _)| id == "frage" || id == "nachtrag")
    );
    assert_eq!(setup.mails("#archive").await, ["nachtrag", "frage"]);
    assert_eq!(setup.mails("SENT").await, ["antwort"]);
    assert_eq!(
        shown(&setup, "entwurf").await.unwrap(),
        "DRAFT ungelesen notFlagged [DRAFT UNREAD]"
    );
    // Auch einzeln ändert sich an ihm nichts; löschen lässt er sich nur, wenn er selbst gemeint ist.
    for action in [MailAction::MarkRead, MailAction::Flag, MailAction::Archive] {
        let changed = act(&account, "DRAFT", &["entwurf"], &action).await;
        assert_eq!(changed.unwrap(), 0, "{action:?}");
    }
    assert_settled(&setup, &account, &all).await;
    setup.pair.close().await;
}

#[tokio::test]
async fn planning_marks_the_mail_and_filing_ends_it() {
    let setup = Setup::new("gmail-einplanen").await;
    let gmail = &setup.gmail;
    gmail.fill("m", 2, &["INBOX"]);
    gmail.add("an-mich", &["INBOX", "SENT"]);
    let account = synced(&setup).await;
    for id in ["m-1", "m-2", "an-mich"] {
        let start = "2027-01-04T09:00:00Z";
        assert!(account.plan_mail(id, start).await.unwrap());
    }
    assert_eq!(sent(&account).await, 3);
    assert_eq!(gmail.labels_of("m-1").unwrap(), ["INBOX", "STARRED"]);
    assert_settled(&setup, &account, &["m-1", "m-2"]).await;
    assert_eq!(setup.count("mail_plan").await, 3);

    assert!(account.unplan_mail("m-1").await.unwrap());
    act(&account, "INBOX", &["m-2", "an-mich"], &MailAction::Archive)
        .await
        .unwrap();
    sent(&account).await;
    assert_eq!(setup.count("mail_plan").await, 0);
    assert_eq!(gmail.labels_of("m-1").unwrap(), ["INBOX"]);
    assert!(gmail.labels_of("m-2").unwrap().is_empty());
    assert_eq!(gmail.labels_of("an-mich").unwrap(), ["SENT"]);
    assert_settled(&setup, &account, &["m-1", "m-2", "an-mich"]).await;
    setup.pair.close().await;
}

#[tokio::test]
async fn done_ends_the_plan_of_mail_archived_in_the_browser() {
    let setup = Setup::new("gmail-erledigt").await;
    let gmail = &setup.gmail;
    gmail.add("m", &["INBOX"]);
    gmail.add("an-mich", &["INBOX", "SENT"]);
    gmail.add("frage", &["INBOX", "SENT"]);
    let account = synced(&setup).await;
    let all = ["m", "an-mich", "frage"];
    for id in all {
        let start = "2027-01-04T09:00:00Z";
        assert!(account.plan_mail(id, start).await.unwrap());
    }
    sent(&account).await;
    for id in all {
        gmail.unlabel(id, &["INBOX"]);
    }
    gmail.reply("frage", "nachtrag", &["INBOX"]);
    account.sync_mail_now().await.unwrap();
    assert_eq!(setup.mails("SENT").await, ["frage", "an-mich"]);

    // Die Ansicht zeigt sie noch im Posteingang.
    let archive = MailAction::Archive;
    let done = act(&account, "INBOX", &["m", "an-mich"], &archive).await;
    assert_eq!(done.unwrap(), 2);
    let done = act_on(&account, "INBOX", &["nachtrag"], true, &archive).await;
    assert_eq!(done.unwrap(), 2);
    assert_eq!(setup.count("mail_plan").await, 0);
    sent(&account).await;
    assert!(gmail.labels_of("m").unwrap().is_empty());
    assert_eq!(gmail.labels_of("an-mich").unwrap(), ["SENT"]);
    assert_eq!(gmail.labels_of("frage").unwrap(), ["SENT"]);
    assert_settled(&setup, &account, &["m", "an-mich", "frage", "nachtrag"]).await;
    setup.pair.close().await;
}

#[tokio::test]
async fn moving_mail_into_the_inbox_is_no_news() {
    let setup = Setup::new("gmail-zurueck").await;
    let gmail = &setup.gmail;
    gmail.add("archiv", &["UNREAD"]);
    gmail.add("spam", &["SPAM", "UNREAD"]);
    let account = synced(&setup).await;
    with_rules(&setup).await;
    for (id, folder) in [("archiv", "#archive"), ("spam", "SPAM")] {
        act(&account, folder, &[id], &to("INBOX")).await.unwrap();
        // Der Abgleich kommt dem Senden zuvor.
        assert!(new(&account.sync_mail_now().await.unwrap()).is_empty());
        assert_eq!(sent(&account).await, 1);
    }
    assert!(new(&account.sync_mail_now().await.unwrap()).is_empty());
    assert_settled(&setup, &account, &["archiv", "spam"]).await;
    assert!(marked_for_rules(&setup).await.is_empty());
    setup.pair.close().await;
}

/// Immer dieselbe Folge scheinbar zufälliger Zahlen (Xorshift).
pub(super) struct Dice(pub(super) u64);

impl Dice {
    pub(super) fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % sides as u64).unwrap()
    }

    pub(super) fn pick<'a, T: ?Sized>(&mut self, from: &[&'a T]) -> &'a T {
        from[self.roll(from.len())]
    }
}

/// An jeder Mail stimmen Platz, gelesen und markiert mit dem überein, was Gmail zuletzt sagte,
/// samt den eigenen Änderungen, die noch ausstehen.
async fn assert_consistent(setup: &Setup, history: &[String]) {
    let ops = db::list_pending_ops(setup.db(), &setup.id).await.unwrap();
    for id in db::message_ids(setup.db(), &setup.id).await.unwrap() {
        let labels = db::message_labels(setup.db(), &setup.id, &id).await;
        let waiting: Vec<MailOp> = ops
            .iter()
            .filter(|op| op.target_id == id)
            .filter_map(|op| match &op.op {
                PendingChange::Mail(op) => Some(op.clone()),
                _ => None,
            })
            .collect();
        let labels: BTreeSet<String> = labels.into_iter().collect();
        let mut expected = Message::default();
        let labels = with_changes(&labels, &waiting);
        show_labels(&mut expected, &labels);
        let mail = db::get_message(setup.db(), &setup.id, &id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            (&mail.folder_id, mail.is_read, &mail.flag_status),
            (&expected.folder_id, expected.is_read, &expected.flag_status),
            "{id}: {history:#?}"
        );
        let own = labels.into_iter().filter(|l| l.starts_with("Label_"));
        let own: Vec<String> = own.collect();
        assert_eq!(own_labels_of(setup, &id).await, own, "{id}: {history:#?}");
    }
}

/// Die eigenen Labels, die eine Mail zeigt.
pub(super) async fn own_labels_of(setup: &Setup, id: &str) -> Vec<String> {
    let labels = db::own_labels_of_messages(setup.db(), &setup.id, &[id]).await;
    let labels = labels.unwrap().remove(id).unwrap_or_default();
    BTreeSet::from_iter(labels).into_iter().collect()
}

#[tokio::test]
async fn both_sides_agree_after_whatever_happened() {
    for seed in 1..=8_u64 {
        let setup = Setup::new(&format!("gmail-zufall-{seed}")).await;
        let gmail = &setup.gmail;
        let own = |id: &str| (id.to_owned(), format!("Eigenes {id}"));
        gmail.mailbox().labels = vec![own("Label_1"), own("Label_2")];
        gmail.mailbox().hides_labels = seed % 2 == 0;
        let places: [&[&str]; 8] = [
            &["INBOX", "UNREAD"],
            &["INBOX"],
            &["INBOX", "SENT"],
            &["SENT"],
            &["TRASH"],
            &["SPAM", "UNREAD"],
            &["STARRED", "Label_1"],
            &["SENT", "TRASH", "Label_2"],
        ];
        for (n, labels) in places.iter().enumerate() {
            gmail.add(&format!("m-{n}"), labels);
        }
        let account = synced(&setup).await;
        let mut dice = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let mut history = Vec::new();
        for _ in 0..40 {
            let n = dice.roll(places.len());
            let id = format!("m-{n}");
            match dice.roll(10) {
                0..=3 => {
                    let Some(mail) = db::get_message(setup.db(), &setup.id, &id).await.unwrap()
                    else {
                        continue;
                    };
                    let action = match dice.roll(9) {
                        0 => MailAction::MarkRead,
                        1 => MailAction::MarkUnread,
                        2 => MailAction::Flag,
                        3 => MailAction::Unflag,
                        n @ 4..=6 => {
                            let (add, remove) = *dice.pick(&[
                                &(&["Label_1"][..], &[][..]),
                                &(&["Label_2"], &["Label_1"]),
                                &(&[], &["Label_2"]),
                                &(&["Label_1", "Label_2"], &[]),
                            ]);
                            let place = *dice.pick(&[&"INBOX", &"#archive", &"SPAM", &"TRASH"]);
                            label(add, remove, (n == 4).then_some(place))
                        }
                        _ => to(dice.pick(&["INBOX", "#archive", "SPAM", "TRASH", "SENT"])),
                    };
                    let done = act(&account, &mail.folder_id, &[&id], &action).await;
                    history.push(format!("{id} {action:?} {}", done.is_ok()));
                }
                4..=6 => {
                    if gmail.labels_of(&id).is_none() {
                        continue;
                    }
                    let label = dice.pick(&[
                        "INBOX", "SPAM", "TRASH", "UNREAD", "STARRED", "Label_1", "Label_2",
                    ]);
                    let gives = dice.roll(2) == 0;
                    history.push(format!("Gmail: {id} {label} {gives}"));
                    match dice.roll(40) {
                        0 => gmail.delete(&id),
                        _ if gives => gmail.label(&id, &[label]),
                        _ => gmail.unlabel(&id, &[label]),
                    }
                }
                7 => {
                    let status = *dice.pick(&[&400, &503, &200]);
                    history.push(format!("Senden: {status}"));
                    if status != 200 {
                        refuse_changes(gmail, 1, move || refusal(status, "backendError"));
                    }
                    send(&account).await;
                    gmail.mailbox().refuse = None;
                }
                8 => {
                    let late = dice.pick(&["modify", "history"]);
                    history.push(format!("Beides zugleich, {late} ist langsam"));
                    gmail.mailbox().rewrite = Some(Box::new(move |path, answer| {
                        let is_late = path.contains(late);
                        answer.set_delay(Duration::from_millis(if is_late { 20 } else { 0 }))
                    }));
                    let (_, sync) = tokio::join!(send(&account), account.sync_mail_now());
                    sync.unwrap();
                    gmail.mailbox().rewrite = None;
                }
                _ if dice.roll(3) == 0 => {
                    history.push("Vergleich".to_owned());
                    gmail.expire();
                    account.sync_mail_now().await.unwrap();
                    setup.compare(&account).await;
                }
                _ => {
                    history.push("Abgleich".to_owned());
                    account.sync_mail_now().await.unwrap();
                }
            }
            assert_consistent(&setup, &history).await;
        }

        // Abgelehntes geht teils noch einmal hinaus, der Rest wird verworfen.
        for op in db::list_pending_ops(setup.db(), &setup.id).await.unwrap() {
            if op.status == PendingStatus::Failed && dice.roll(2) == 0 {
                account.discard_change(&op.id).await.unwrap();
            }
        }
        retry(&account).await;
        sent(&account).await;
        account.sync_mail_now().await.unwrap();
        setup.load_older(&account).await;
        assert_consistent(&setup, &history).await;
        for n in 0..places.len() {
            let id = format!("m-{n}");
            let is_here = shown(&setup, &id).await.is_some();
            let labels = db::message_labels(setup.db(), &setup.id, &id).await;
            let there = gmail.labels_of(&id);
            assert_eq!(is_here, there.is_some(), "{seed} {id}: {history:#?}");
            assert_eq!(
                there.unwrap_or_default(),
                labels,
                "{seed} {id}: {history:#?}"
            );
        }
        assert_eq!(setup.count("pending_op").await, 0);
        setup.pair.close().await;
    }
}
