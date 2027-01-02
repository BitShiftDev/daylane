//! Gmail weiß nicht mehr, was sich geändert hat, und Daylane vergleicht das ganze Postfach.
//! Gmail ist nachgebaut (`google::test_server`), die Mails sind erfunden.

use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::Duration;

use serde_json::json;
use tokio::time::timeout;
use wiremock::ResponseTemplate;

use super::gmail_changes_tests::{changed, marked_for_rules, new, shown, state, with_rules};
use super::gmail_tests::{follow_older, ids, sorted, until};
use super::google_tests::Setup;
use super::*;
use crate::google::test_server::refusal;
use crate::model::{BodyType, MessageBody};

const ALL_MAILS: &str = "messages?includeSpamTrash=true&maxResults";

fn list_of(label: &str) -> String {
    format!("messages?includeSpamTrash=true&labelIds={label}&")
}

/// Antwortet auf Anfragen, die so beginnen, nur mit diesem Fehler.
fn refuse(setup: &Setup, start: &str, status: u16) {
    let start = start.to_owned();
    setup.gmail.mailbox().refuse = Some(Box::new(move |path| {
        path.starts_with(&start)
            .then(|| refusal(status, "erfunden"))
    }));
}

fn refuse_nothing(setup: &Setup) {
    setup.gmail.mailbox().refuse = None;
}

/// Das Konto mit allen Mails; danach kennt Gmail keine Änderungen mehr.
pub(super) async fn synced(setup: &Setup) -> Arc<AccountState> {
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();
    for folder in ["#archive", "TRASH", "SPAM", "DRAFT"] {
        account.sync_folder_locked(folder).await.unwrap();
    }
    assert!(setup.load_older(&account).await.is_empty());
    assert_eq!(setup.compare(&account).await, 0);
    account
}

#[tokio::test]
async fn whatever_happened_in_the_meantime_shows_up() {
    let setup = Setup::new("gmail-vergleich").await;
    let gmail = &setup.gmail;
    let own = |id: &str| (id.to_owned(), "Eigenes".to_owned());
    gmail.mailbox().labels = vec![own("Label_1"), own("Label_2")];
    gmail.fill("m", 9, &["INBOX", "UNREAD"]);
    gmail.label("m-8", &["Label_1", "Label_2"]);
    gmail.add("archiviert", &["STARRED"]);
    gmail.add("gesendet", &["SENT"]);
    gmail.add("spam", &["SPAM"]);
    let account = synced(&setup).await;
    with_rules(&setup).await;
    let body = MessageBody {
        content: "Text".into(),
        content_type: BodyType::Text,
    };
    for id in ["m-3", "m-9"] {
        db::store_message_body(setup.db(), &setup.id, id, &body)
            .await
            .unwrap();
    }

    gmail.unlabel("m-1", &["UNREAD"]);
    gmail.label("m-2", &["STARRED"]);
    gmail.unlabel("m-3", &["INBOX"]);
    gmail.unlabel("m-4", &["INBOX"]);
    gmail.label("m-4", &["TRASH"]);
    gmail.delete("m-5");
    gmail.delete("gesendet");
    gmail.label("m-6", &["Label_1"]);
    gmail.unlabel("m-8", &["Label_1"]);
    gmail.mailbox().labels = vec![own("Label_1")];
    gmail.unlabel("archiviert", &["STARRED"]);
    gmail.unlabel("spam", &["SPAM"]);
    gmail.label("spam", &["INBOX"]);
    gmail.fill("neu", 2, &["INBOX", "UNREAD"]);
    gmail.add("neu-im-archiv", &[]);
    gmail.expire();

    // Neues kommt sofort, alles andere mit dem Vergleich.
    let sync = account.sync_mail_now().await.unwrap();
    assert!(new(&sync).is_empty() && sync.is_partial);
    assert_eq!(sync.summary.messages_changed, 2);
    assert!(shown(&setup, "m-5").await.is_some());
    gmail.take_requests();
    assert_eq!(setup.compare(&account).await, 10);
    // Nachgefragt wird nur, was in keiner Liste steht.
    assert_eq!(sorted(gmail.take_fetched()), ["gesendet", "m-5"]);
    assert!(setup.load_older(&account).await.is_empty());

    let expected = [
        ("m-1", "INBOX gelesen notFlagged [INBOX]"),
        ("m-2", "INBOX ungelesen flagged [INBOX STARRED UNREAD]"),
        ("m-3", "#archive ungelesen notFlagged [UNREAD]"),
        ("m-4", "TRASH ungelesen notFlagged [TRASH UNREAD]"),
        ("m-6", "INBOX ungelesen notFlagged [INBOX Label_1 UNREAD]"),
        ("m-7", "INBOX ungelesen notFlagged [INBOX UNREAD]"),
        ("m-8", "INBOX ungelesen notFlagged [INBOX UNREAD]"),
        ("archiviert", "#archive gelesen notFlagged []"),
        ("spam", "INBOX gelesen notFlagged [INBOX]"),
        ("neu-1", "INBOX ungelesen notFlagged [INBOX UNREAD]"),
        ("neu-im-archiv", "#archive gelesen notFlagged []"),
    ];
    for (id, expected) in expected {
        assert_eq!(shown(&setup, id).await.as_deref(), Some(expected), "{id}");
    }
    for id in ["m-5", "gesendet"] {
        assert_eq!(shown(&setup, id).await, None, "{id}");
    }
    for id in ["m-3", "m-9"] {
        let text = db::message_body(setup.db(), &setup.id, id).await.unwrap();
        assert_eq!(text.as_ref(), Some(&body), "{id}");
    }
    assert_eq!(marked_for_rules(&setup).await, ["neu-1", "neu-2"]);

    // Erledigt; von hier an gilt wieder jede Änderung.
    gmail.unlabel("m-2", &["STARRED"]);
    let sync = account.sync_mail_now().await.unwrap();
    assert_eq!((sync.summary.messages_changed, sync.is_partial), (1, false));
    assert_eq!(state(&setup).await, gmail.mailbox().history_id.to_string());
    assert!(account.next_comparison_section().await.unwrap().is_none());
    setup.pair.close().await;
}

#[tokio::test]
async fn an_error_in_any_list_deletes_nothing() {
    let setup = Setup::new("gmail-vergleich-fehler").await;
    let gmail = &setup.gmail;
    gmail.fill("m", 12, &["INBOX", "UNREAD"]);
    let account = synced(&setup).await;
    gmail.unlabel("m-1", &["UNREAD"]);
    gmail.delete("m-2");
    gmail.expire();
    account.sync_mail_now().await.unwrap();

    let labels = [
        "TRASH", "SPAM", "DRAFT", "INBOX", "SENT", "UNREAD", "STARRED",
    ];
    let mut stops = vec![
        "profile".to_owned(),
        "labels".to_owned(),
        ALL_MAILS.to_owned(),
    ];
    stops.extend(labels.map(list_of));
    stops.extend(["history".to_owned(), "messages/m-2".to_owned()]);
    for stop in &stops {
        refuse(&setup, stop, 503);
        let error = loop {
            match account.next_comparison_section().await {
                Ok(section) => assert!(section.is_some(), "zu Ende trotz {stop}"),
                Err(e) => break e,
            }
        };
        assert_eq!(error.kind, ErrorKind::Unavailable, "{stop}");
        assert_eq!(setup.mails("INBOX").await, ids("m", 12, 1), "{stop}");
    }
    // Was gelang, liest er nicht noch einmal.
    let requests = gmail.take_requests();
    let lists = requests.iter().filter(|r| r.starts_with(ALL_MAILS));
    assert_eq!(lists.count(), 2, "{requests:?}");
    refuse_nothing(&setup);
    assert_eq!(setup.compare(&account).await, 1);
    assert_eq!(shown(&setup, "m-2").await, None);
    assert_eq!(
        shown(&setup, "m-1").await.unwrap(),
        "INBOX gelesen notFlagged [INBOX]"
    );
    setup.pair.close().await;
}

/// Solche Antworten können nicht stimmen, oder es geht damit nicht weiter. Der nächste
/// Vergleich beginnt von vorn.
#[tokio::test]
async fn an_implausible_answer_deletes_nothing_and_starts_over() {
    let setup = Setup::new("gmail-vergleich-leer").await;
    let gmail = &setup.gmail;
    gmail.fill("m", 510, &["INBOX", "UNREAD"]);
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();
    gmail.delete("m-505");
    gmail.expire();
    account.sync_mail_now().await.unwrap();
    let before = setup.count("message").await;

    let answer = |start: &str, answer: ResponseTemplate| {
        let start = start.to_owned();
        gmail.mailbox().refuse = Some(Box::new(move |path| {
            path.starts_with(&start).then(|| answer.clone())
        }));
    };
    let nothing = ResponseTemplate::new(200).set_body_json(json!({ "resultSizeEstimate": 0 }));
    let broken = ResponseTemplate::new(200).set_body_string("kaputt");
    let next_page = "messages?includeSpamTrash=true&maxResults=500&pageToken";
    let history = "history";
    for (start, response, works_before) in [
        (ALL_MAILS, nothing, 0),
        (ALL_MAILS, broken, 0),
        // Die Seitenmarke gilt nicht mehr.
        (next_page, refusal(400, "invalidArgument"), 1),
        (&list_of("INBOX"), refusal(400, "invalidArgument"), 5),
        // So weit reicht das Buch inzwischen nicht mehr zurück.
        (history, refusal(404, "notFound"), 11),
    ] {
        answer(start, response);
        for _ in 0..works_before {
            assert!(account.next_comparison_section().await.unwrap().is_some());
        }
        let error = account.next_comparison_section().await.err().unwrap();
        assert_eq!(error.kind, ErrorKind::Other, "{start}: {}", error.message);
        assert_eq!(setup.count("message").await, before, "{start}");
        // Er steht weiter aus.
        assert!(db::comparison_is_due(setup.db(), &setup.id).await.unwrap());
    }
    refuse_nothing(&setup);
    assert_eq!(setup.compare(&account).await, 1);
    assert_eq!(setup.count("message").await, before - 1);
    assert_eq!(shown(&setup, "m-505").await, None);
    setup.pair.close().await;
}

/// Eine Liste, die sich beim Blättern ändert, lässt vielleicht eine Mail aus.
#[tokio::test]
async fn mail_missing_from_every_list_stays_if_gmail_still_knows_it() {
    let setup = Setup::new("gmail-vergleich-luecke").await;
    let gmail = &setup.gmail;
    gmail.fill("m", 4, &["INBOX", "UNREAD"]);
    let account = synced(&setup).await;
    gmail.unlabel("m-1", &["UNREAD"]);
    gmail.expire();
    account.sync_mail_now().await.unwrap();
    gmail.take_requests();
    gmail.mailbox().refuse = Some(Box::new(|path| {
        let others = json!({ "messages": ids("m", 4, 3).iter().map(|id| json!({ "id": id }))
            .collect::<Vec<_>>() });
        let is_list = [ALL_MAILS, &list_of("INBOX"), &list_of("UNREAD")]
            .iter()
            .any(|list| path.starts_with(*list));
        match path {
            _ if is_list => Some(ResponseTemplate::new(200).set_body_json(others)),
            "messages/m-2" => Some(ResponseTemplate::new(200).set_body_string("kaputt")),
            _ => None,
        }
    }));
    assert_eq!(setup.compare(&account).await, 1);
    assert_eq!(sorted(gmail.take_fetched()), ["m-1", "m-2"]);
    assert_eq!(setup.mails("INBOX").await, ids("m", 4, 1));
    assert_eq!(
        shown(&setup, "m-1").await.unwrap(),
        "INBOX gelesen notFlagged [INBOX]"
    );
    setup.pair.close().await;
}

/// Antwortet auf die Liste dieses Labels immer mit diesen Mails.
fn list_only(setup: &Setup, label: &str, ids: &[&str]) {
    let start = list_of(label);
    let ids: Vec<_> = ids.iter().map(|id| json!({ "id": id })).collect();
    let mut answer = json!({ "resultSizeEstimate": ids.len() });
    if !ids.is_empty() {
        answer["messages"] = json!(ids);
    }
    setup.gmail.mailbox().refuse = Some(Box::new(move |path| {
        path.starts_with(&start)
            .then(|| ResponseTemplate::new(200).set_body_json(&answer))
    }));
}

/// Aus dem Posteingang fiele eine ausgelassene Mail ins Archiv, ohne `UNREAD` gälte sie als
/// gelesen, und aus dem Papierkorb käme sie zurück.
#[tokio::test]
async fn a_mail_missing_from_the_list_of_a_label_keeps_it() {
    let setup = Setup::new("gmail-vergleich-kurz").await;
    let gmail = &setup.gmail;
    gmail.fill("m", 5, &["INBOX", "UNREAD"]);
    let account = synced(&setup).await;
    let as_before = "INBOX ungelesen notFlagged [INBOX UNREAD]";
    let mut everything = snapshot_of(&setup).await;
    for label in ["INBOX", "UNREAD"] {
        gmail.expire();
        account.sync_mail_now().await.unwrap();
        list_only(&setup, label, &["m-5", "m-4", "m-3", "m-1"]);
        gmail.take_requests();
        assert_eq!(setup.compare(&account).await, 0, "{label}");
        assert_eq!(gmail.take_fetched(), ["m-2"], "{label}");
        assert_eq!(snapshot_of(&setup).await, everything, "{label}");
    }

    // Eine wurde wirklich gelesen, eine archiviert; die Liste ist trotzdem zu kurz.
    refuse_nothing(&setup);
    gmail.unlabel("m-1", &["UNREAD"]);
    gmail.unlabel("m-3", &["INBOX"]);
    gmail.label("m-4", &["TRASH"]);
    gmail.unlabel("m-4", &["INBOX"]);
    gmail.expire();
    account.sync_mail_now().await.unwrap();
    list_only(&setup, "TRASH", &[]);
    gmail.take_requests();
    // Leer beginnt der Vergleich einmal von vorn und fragt danach einzeln nach.
    let error = loop {
        if let Err(e) = account.next_comparison_section().await {
            break e;
        }
    };
    assert_eq!(error.kind, ErrorKind::Other);
    assert_eq!(snapshot_of(&setup).await, everything);
    assert!(gmail.take_fetched().is_empty());
    assert_eq!(setup.compare(&account).await, 3);
    assert_eq!(sorted(gmail.take_fetched()), ["m-3", "m-4"]);
    everything[0] = "m-1 INBOX gelesen notFlagged [INBOX]".to_owned();
    everything[2] = "m-3 #archive ungelesen notFlagged [UNREAD]".to_owned();
    everything[3] = "m-4 TRASH ungelesen notFlagged [TRASH UNREAD]".to_owned();
    assert_eq!(snapshot_of(&setup).await, everything);
    assert_eq!(everything[4], format!("m-5 {as_before}"));
    setup.pair.close().await;
}

async fn snapshot_of(setup: &Setup) -> Vec<String> {
    let mut mails = Vec::new();
    for n in 1..=5 {
        let id = format!("m-{n}");
        let shown = shown(setup, &id).await.unwrap();
        mails.push(format!("{id} {shown}"));
    }
    mails
}

#[tokio::test]
async fn an_empty_list_of_a_label_changes_nothing() {
    let setup = Setup::new("gmail-vergleich-ohne").await;
    let gmail = &setup.gmail;
    gmail.fill("m", 5, &["INBOX", "UNREAD"]);
    let account = synced(&setup).await;
    let before = snapshot_of(&setup).await;
    for label in ["INBOX", "UNREAD"] {
        gmail.expire();
        account.sync_mail_now().await.unwrap();
        list_only(&setup, label, &[]);
        let error = loop {
            if let Err(e) = account.next_comparison_section().await {
                break e;
            }
        };
        assert_eq!(error.kind, ErrorKind::Other, "{label}");
        assert_eq!(snapshot_of(&setup).await, before, "{label}");
        // Die nächste stimmt.
        refuse_nothing(&setup);
        gmail.take_requests();
        assert_eq!(setup.compare(&account).await, 0, "{label}");
        assert!(gmail.take_fetched().is_empty(), "{label}");
        assert_eq!(snapshot_of(&setup).await, before, "{label}");
    }
    setup.pair.close().await;
}

/// Während eine Liste läuft, liest jemand eine Mail, und eine neue kommt an. Zu kurz ist die
/// Liste deshalb nicht, und niemand fragt etwas nach.
#[tokio::test]
async fn a_list_that_only_changed_is_not_too_short() {
    let setup = Setup::new("gmail-vergleich-lebt").await;
    let gmail = &setup.gmail;
    gmail.fill("m", 5, &["INBOX", "UNREAD"]);
    let account = synced(&setup).await;
    gmail.unlabel("m-1", &["UNREAD"]);
    gmail.expire();
    account.sync_mail_now().await.unwrap();
    gmail.unlabel("m-2", &["UNREAD"]);
    // So stand es vor der Liste.
    let once = AtomicUsize::new(1);
    gmail.mailbox().refuse = Some(Box::new(move |path| {
        let is_count = path == "labels/UNREAD";
        let is_first = is_count && once.swap(0, Relaxed) == 1;
        let answer = json!({ "id": "UNREAD", "messagesTotal": 4 });
        is_first.then(|| ResponseTemplate::new(200).set_body_json(answer))
    }));
    gmail.take_requests();
    assert_eq!(setup.compare(&account).await, 2);
    assert!(gmail.take_fetched().is_empty());
    setup.pair.close().await;
}

/// Zwischen den Abschnitten ist die Sperre frei; Abrufe übernehmen, was geschieht.
#[tokio::test]
async fn changes_during_the_comparison_win() {
    let setup = Setup::new("gmail-vergleich-waehrend").await;
    let gmail = &setup.gmail;
    gmail.fill("m", 6, &["INBOX", "UNREAD"]);
    gmail.add("s-1", &["SENT"]);
    let account = synced(&setup).await;
    gmail.delete("m-6");
    gmail.expire();
    account.sync_mail_now().await.unwrap();

    // Nach jedem Abschnitt geschieht etwas; mal bemerkt es ein Abruf, mal nicht.
    let mut reported = Vec::new();
    let mut step = 0;
    while account.next_comparison_section().await.unwrap().is_some() {
        step += 1;
        match step {
            1 => gmail.add("neu", &["INBOX", "UNREAD"]),
            2 => gmail.unlabel("m-1", &["INBOX"]),
            3 => gmail.label("m-2", &["TRASH"]),
            // Die Liste des Posteingangs ist gelesen, die der Ungelesenen noch nicht.
            5 => {
                gmail.unlabel("m-3", &["INBOX", "UNREAD"]);
                gmail.delete("m-4");
            }
            7 => gmail.label("m-3", &["INBOX"]),
            8 => gmail.unlabel("m-5", &["UNREAD"]),
            _ => {}
        }
        if step % 2 == 0 {
            let sync = account.sync_mail_now().await.unwrap();
            reported.extend(new(&sync).to_vec());
        }
    }
    assert!(step > 8, "{step}");
    reported.extend(setup.load_older(&account).await);
    let sync = account.sync_mail_now().await.unwrap();
    reported.extend(new(&sync).to_vec());
    assert_eq!(reported, ["neu"], "genau einmal");
    assert!(!sync.is_partial);
    let expected = [
        ("m-1", "#archive ungelesen notFlagged [UNREAD]"),
        ("m-2", "TRASH ungelesen notFlagged [INBOX TRASH UNREAD]"),
        ("m-3", "INBOX gelesen notFlagged [INBOX]"),
        ("m-5", "INBOX gelesen notFlagged [INBOX]"),
        ("neu", "INBOX ungelesen notFlagged [INBOX UNREAD]"),
    ];
    for (id, expected) in expected {
        assert_eq!(shown(&setup, id).await.as_deref(), Some(expected), "{id}");
    }
    assert_eq!(setup.count("message").await, 6);
    assert_eq!(changed(&account).await, 0);
    setup.pair.close().await;
}

#[tokio::test]
async fn an_unfinished_first_sync_goes_on_after_the_comparison() {
    let setup = Setup::new("gmail-vergleich-anfang").await;
    let gmail = &setup.gmail;
    gmail.fill("m", 80, &["INBOX", "UNREAD"]);
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();
    assert_eq!(setup.mails("INBOX").await, ids("m", 80, 31));

    // Je eine, die schon da ist, und eine, die noch fehlt.
    for id in ["m-80", "m-10"] {
        gmail.unlabel(id, &["UNREAD"]);
    }
    for id in ["m-79", "m-9"] {
        gmail.delete(id);
    }
    for id in ["m-78", "m-8"] {
        gmail.unlabel(id, &["INBOX"]);
    }
    gmail.expire();
    // Daylane startet neu, mitten im Vergleich noch einmal.
    let account = {
        drop(account);
        setup.after_restart().await
    };
    account.sync_mail_now().await.unwrap();
    for _ in 0..4 {
        account.next_comparison_section().await.unwrap().unwrap();
    }
    let account = setup.after_restart().await;
    assert!(account.sync_mail_now().await.unwrap().is_partial);
    assert_eq!(setup.compare(&account).await, 3);
    assert!(setup.load_older(&account).await.is_empty());

    assert_eq!(setup.mails("INBOX").await.len(), 76);
    assert_eq!(setup.mails("#archive").await, ["m-78", "m-8"]);
    for id in ["m-80", "m-10"] {
        let shown = shown(&setup, id).await.unwrap();
        assert_eq!(shown, "INBOX gelesen notFlagged [INBOX]", "{id}");
    }
    assert!(!account.sync_mail_now().await.unwrap().is_partial);
    setup.pair.close().await;
}

/// Gmail nennt ein Label, gibt aber seine Liste nicht her.
#[tokio::test]
async fn a_label_without_a_list_stays_as_it_is() {
    let setup = Setup::new("gmail-vergleich-label").await;
    let gmail = &setup.gmail;
    let own = |id: &str| (id.to_owned(), "Eigenes".to_owned());
    gmail.mailbox().labels = vec![own("Label_1"), own("Label_2")];
    gmail.add("m-1", &["INBOX", "Label_1", "Label_2"]);
    let account = synced(&setup).await;
    gmail.unlabel("m-1", &["Label_2"]);
    gmail.expire();
    account.sync_mail_now().await.unwrap();
    refuse(&setup, &list_of("Label_1"), 400);
    assert_eq!(setup.compare(&account).await, 1);
    let labels = db::message_labels(setup.db(), &setup.id, "m-1").await;
    assert_eq!(labels, ["INBOX", "Label_1"]);
    setup.pair.close().await;
}

/// Kein Abschnitt kostet mehr, als vorher frei sein muss. Darauf wartet er ohne Sperre.
#[tokio::test]
async fn the_comparison_leaves_room_for_others() {
    let setup = Setup::new("gmail-vergleich-limit").await;
    let gmail = &setup.gmail;
    gmail.fill("m", 70, &["INBOX"]);
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();
    assert!(setup.load_older(&account).await.is_empty());
    gmail.fill("bleibt", 520, &["INBOX"]);
    for n in 1..=70 {
        gmail.delete(&format!("m-{n}"));
    }
    gmail.expire();
    account.sync_mail_now().await.unwrap();
    gmail.take_requests();
    let mut sections = 0;
    while account.next_comparison_section().await.unwrap().is_some() {
        sections += 1;
        let cost = |request: &String| match request.split(['?', '/']).next().unwrap() {
            "profile" | "labels" => 1,
            "history" => 2,
            _ if request.starts_with("messages?") => 5,
            _ => 20,
        };
        let cost: u32 = gmail.take_requests().iter().map(cost).sum();
        assert!(cost <= 1_012, "{cost}");
        assert!(account.sync_lock.try_lock().is_ok());
    }
    // Zwei Seiten aller Mails und des Posteingangs, sechs übrige Labels, übertragen und
    // zweimal nachfragen.
    assert_eq!(sections, 13);
    assert!(
        setup
            .mails("INBOX")
            .await
            .iter()
            .all(|id| id.starts_with("bleibt"))
    );

    // Google verlangt eine Pause: Der Vergleich wartet, ein Abmelden beendet ihn.
    let account = setup.after_restart().await;
    gmail.expire();
    account.sync_mail_now().await.unwrap();
    gmail.mailbox().refuse = Some(Box::new(|_| {
        Some(refusal(429, "rateLimitExceeded").insert_header("retry-after", "3600"))
    }));
    let error = account.next_comparison_section().await.err().unwrap();
    assert_eq!(error.kind, ErrorKind::Network);
    let waiting = tokio::spawn({
        let account = account.clone();
        async move { account.next_comparison_section().await.err().unwrap().kind }
    });
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(!waiting.is_finished() && account.sync_lock.try_lock().is_ok());
    timeout(Duration::from_secs(5), account.retire())
        .await
        .unwrap();
    assert_eq!(waiting.await.unwrap(), ErrorKind::SignedOut);
    setup.pair.close().await;
}

/// Auch ohne neuen Abruf, und ältere Mails warten nicht auf ihn.
#[tokio::test]
async fn the_comparison_follows_by_itself() {
    let setup = Setup::new("gmail-vergleich-selbst").await;
    let gmail = &setup.gmail;
    gmail.fill("m", 110, &["INBOX", "UNREAD"]);
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();
    gmail.unlabel("m-110", &["UNREAD"]);
    gmail.expire();
    account.sync_mail_now().await.unwrap();
    let errors = AtomicUsize::new(3);
    let list = list_of("STARRED");
    gmail.mailbox().refuse = Some(Box::new(move |path| {
        let left = path
            .starts_with(&list)
            .then(|| errors.try_update(Relaxed, Relaxed, |n| n.checked_sub(1)));
        left?.ok().map(|_| refusal(503, "backendError"))
    }));
    let (following, reported) = follow_older(&account);
    account.older_mail.notify_one();
    until(|| reported.lock().unwrap().iter().sum::<usize>() == 11).await;
    // Erst die älteren, denn der Vergleich kam nicht weiter. Abschnitte ohne Änderung meldet er
    // nicht.
    assert_eq!(*reported.lock().unwrap(), [10, 1]);
    assert_eq!(
        shown(&setup, "m-110").await.unwrap(),
        "INBOX gelesen notFlagged [INBOX]"
    );
    setup.pair.state.dismiss(&setup.id).await.unwrap();
    following.await.unwrap();
    setup.pair.close().await;
}
