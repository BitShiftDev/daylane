//! Suche im ganzen Postfach bei Gmail, neben dem Abgleich her. Gmail ist nachgebaut
//! (`google::test_server`), die Mails sind erfunden.

use std::cell::Cell;
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::Duration;

use tokio::task::JoinHandle;
use tokio::time::timeout;
use wiremock::matchers::path_regex;
use wiremock::{Mock, Request, ResponseTemplate};

use super::gmail_changes_tests::{changed, marked_for_rules, new, shown, state, with_rules};
use super::gmail_tests::{ids, sorted, until};
use super::google_tests::Setup;
use super::*;
use crate::google::test_server::refusal;

/// IDs der Treffer, alphabetisch.
pub(super) async fn found(account: &AccountState, query: &str) -> Vec<String> {
    let found = account.search_at_provider(query).await.unwrap();
    sorted(found.into_iter().map(|m| m.id).collect())
}

fn search(account: &Arc<AccountState>, query: &str) -> JoinHandle<CommandResult<Vec<Message>>> {
    let (account, query) = (account.clone(), query.to_owned());
    tokio::spawn(async move { account.search_at_provider(&query).await })
}

/// Wartet, bis Daylane `count` Mails abgefragt hat.
async fn fetched(setup: &Setup, count: usize) {
    let fetched = Cell::new(0);
    until(|| {
        fetched.set(fetched.get() + setup.gmail.take_fetched().len());
        fetched.get() == count
    })
    .await;
}

impl Setup {
    /// Wie viele Einheiten die Anfragen seit dem letzten Mal kosteten und welche Mails sie holten.
    fn cost(&self) -> (usize, Vec<String>) {
        assert!(self.gmail.take_whole().is_empty());
        let requests = self.gmail.take_requests();
        let lists = requests.iter().filter(|r| r.starts_with("messages?"));
        let mails = requests.iter().filter_map(|r| r.strip_prefix("messages/"));
        let mails: Vec<String> = mails.map(str::to_owned).collect();
        let lists = lists.count();
        assert_eq!(lists + mails.len(), requests.len(), "{requests:?}");
        (5 * lists + 20 * mails.len(), sorted(mails))
    }

    /// Bei Gmail steht dasselbe wie hier.
    async fn agrees_with_gmail(&self, account: &AccountState, mails: &[&str]) {
        let before: Vec<_> = self.all_shown(mails).await;
        // Ein Vergleich sieht alles, was ein Abgleich übersah.
        let state = state(self).await;
        db::restart_gmail_lists(self.db(), &self.id, &state, "begun")
            .await
            .unwrap();
        assert_eq!(self.compare(account).await, 0, "{before:?}");
        assert_eq!(self.all_shown(mails).await, before);
    }

    async fn all_shown(&self, mails: &[&str]) -> Vec<Option<String>> {
        let mut all = Vec::new();
        for id in mails {
            all.push(shown(self, id).await);
        }
        all
    }
}

#[tokio::test]
async fn every_word_has_to_occur_and_nothing_is_an_operator() {
    let setup = Setup::new("gmail-suche-woerter").await;
    let gmail = &setup.gmail;
    for (id, labels, text) in [
        ("m-1", &["SENT"][..], "Grüße aus Köln"),
        ("m-2", &[], "Köln, von lea@example.net"),
        ("m-3", &["TRASH"], "Ein \"Angebot\" aus Köln"),
        ("m-4", &["SPAM"], "from:x OR in:trash"),
    ] {
        gmail.add(id, labels);
        gmail.write(id, text);
    }
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();
    for (query, expected) in [
        ("köln", &["m-1", "m-2", "m-3"][..]),
        ("KÖLN Grüße", &["m-1"]),
        ("lea@example.net", &["m-2"]),
        ("\"Angebot\" Köln\"", &["m-3"]),
        ("from:x OR in:trash", &["m-4"]),
        ("in:trash", &["m-4"]),
        ("-Köln", &["m-1", "m-2", "m-3"]),
        ("{Grüße Angebot}", &[]),
        ("Hamburg", &[]),
    ] {
        assert_eq!(found(&account, query).await, expected, "{query}");
    }
    gmail.take_requests();
    assert!(found(&account, "\" - (!)").await.is_empty());
    assert!(gmail.take_requests().is_empty());
    setup.pair.close().await;
}

#[tokio::test]
async fn only_unknown_hits_cost_something() {
    let setup = Setup::new("gmail-suche-einheiten").await;
    let gmail = &setup.gmail;
    gmail.fill("alt", 60, &["Label_1"]);
    gmail.fill("m", 3, &["INBOX"]);
    gmail.attach_to("alt-60");
    gmail.attach_to("m-1");
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();
    gmail.take_requests();

    // Bekannt: nur die Liste, auch während ein Abgleich läuft.
    let sync = account.sync_lock.lock().await;
    assert_eq!(found(&account, "Rechnung m").await, ["m-1", "m-2", "m-3"]);
    drop(sync);
    assert_eq!(setup.cost(), (5, vec![]));

    // Gemischt. Die Liste nennt die 50 neuesten.
    let hits = found(&account, "Rechnung").await;
    assert_eq!(hits.len(), 50);
    let (cost, fetched) = setup.cost();
    assert_eq!((cost, fetched), (10 + 47 * 20, sorted(ids("alt", 60, 14))));
    for (id, expected) in [("alt-60", true), ("alt-59", false), ("m-1", true)] {
        let mail = db::get_message(setup.db(), &setup.id, id).await.unwrap();
        assert_eq!(mail.unwrap().has_attachments, Some(expected), "{id}");
    }
    found(&account, "Rechnung").await;
    assert_eq!(setup.cost(), (5, vec![]));
    assert_eq!(found(&account, "alt 1").await, ["alt-1"]);
    assert_eq!(setup.cost(), (30, vec!["alt-1".to_owned()]));
    assert!(found(&account, "Hamburg").await.is_empty());
    assert_eq!(setup.cost(), (5, vec![]));

    // Die Liste des Archivs wird beim Öffnen trotzdem vollständig, ohne etwas doppelt zu holen.
    account.sync_folder_locked("#archive").await.unwrap();
    setup.load_older(&account).await;
    assert_eq!(setup.mails("#archive").await, ids("alt", 60, 1));
    assert_eq!(gmail.take_fetched().len(), 12);
    account.sync_folder_locked("#archive").await.unwrap();
    account.sync_mail_now().await.unwrap();
    assert!(gmail.take_fetched().is_empty());
    assert_eq!(setup.count("gmail_missing").await, 0);
    setup.pair.close().await;
}

/// Die Änderungen, die ein Abgleich an Mails sieht, die es nur als Treffer gibt.
fn change_everything(setup: &Setup) {
    let gmail = &setup.gmail;
    gmail.unlabel("a-1", &["UNREAD"]);
    gmail.label("a-2", &["TRASH"]);
    gmail.delete("a-3");
    gmail.label("a-4", &["STARRED", "Label_1"]);
    gmail.unlabel("a-4", &["STARRED"]);
    gmail.unlabel("a-5", &["DRAFT"]);
}

const CHANGED: [&str; 6] = ["a-1", "a-2", "a-3", "a-4", "a-5", "a-6"];

fn expected() -> [Option<String>; 6] {
    [
        Some("DRAFT gelesen notFlagged [DRAFT]"),
        Some("TRASH ungelesen notFlagged [DRAFT TRASH UNREAD]"),
        None,
        Some("DRAFT ungelesen notFlagged [DRAFT Label_1 UNREAD]"),
        Some("#archive ungelesen notFlagged [UNREAD]"),
        Some("DRAFT ungelesen notFlagged [DRAFT UNREAD]"),
    ]
    .map(|shown| shown.map(str::to_owned))
}

/// Sechs Mails in einem Ordner, den noch niemand geöffnet hat.
async fn with_unknown_mail(test: &str) -> (Setup, Arc<AccountState>) {
    let setup = Setup::new(test).await;
    let gmail = &setup.gmail;
    gmail.mailbox().labels = vec![("Label_1".to_owned(), "Verein".to_owned())];
    gmail.fill("a", 6, &["DRAFT", "UNREAD"]);
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();
    assert_eq!(setup.all_shown(&CHANGED).await, [const { None }; 6]);
    gmail.take_requests();
    (setup, account)
}

/// Was Gmail zu den Treffern schon gesagt hat, ändert sich, und ein Abgleich ist schneller
/// beim Speichern als die Suche.
async fn sync_overtakes_search(
    setup: &Setup,
    account: &Arc<AccountState>,
    change: impl FnOnce(&Setup),
) -> Vec<String> {
    let held = account.sync_lock.lock().await;
    let syncing = tokio::spawn({
        let account = account.clone();
        async move { account.sync_mail_now().await.map(|_| ()) }
    });
    // Erst der Abgleich, dann die Suche: Die Sperre geht der Reihe nach.
    tokio::time::sleep(Duration::from_millis(50)).await;
    let searching = search(account, "Rechnung a");
    fetched(setup, 6).await;
    // Die letzte Antwort soll angekommen sein.
    tokio::time::sleep(Duration::from_millis(50)).await;
    change(setup);
    drop(held);
    syncing.await.unwrap().unwrap();
    let found = searching.await.unwrap().unwrap();
    sorted(found.into_iter().map(|m| m.id).collect())
}

#[tokio::test]
async fn a_sync_during_the_search_loses_no_change() {
    let (setup, account) = with_unknown_mail("gmail-suche-abgleich").await;
    let hits = sync_overtakes_search(&setup, &account, change_everything).await;
    assert_eq!(hits, ["a-1", "a-2", "a-4", "a-5", "a-6"]);
    assert_eq!(setup.all_shown(&CHANGED).await, expected());
    // Die Suche las nur die Änderungen nach. Eine Mail holte der Abgleich: Wo sie ohne das Label
    // liegt, weiß er sonst nicht.
    assert_eq!(setup.gmail.take_fetched(), ["a-5"]);
    assert_eq!(changed(&account).await, 0);
    setup.agrees_with_gmail(&account, &CHANGED).await;
    setup.pair.close().await;
}

/// Wie eben, aber das Buch über die Änderungen reicht nicht mehr zurück.
#[tokio::test]
async fn an_expired_state_during_the_search_loses_no_change() {
    let (setup, account) = with_unknown_mail("gmail-suche-verfallen").await;
    let hits = sync_overtakes_search(&setup, &account, |setup| {
        change_everything(setup);
        setup.gmail.expire();
    });
    assert_eq!(hits.await, ["a-1", "a-2", "a-4", "a-5", "a-6"]);
    assert_eq!(setup.all_shown(&CHANGED).await, expected());
    assert_eq!(setup.compare(&account).await, 0);
    setup.agrees_with_gmail(&account, &CHANGED).await;
    setup.pair.close().await;
}

#[tokio::test]
async fn changes_after_the_search_reach_its_hits() {
    let (setup, account) = with_unknown_mail("gmail-suche-danach").await;
    // Hier kommt die Änderung, bevor die Suche speichert, und der Abgleich erst danach.
    let held = account.sync_lock.lock().await;
    let searching = search(&account, "Rechnung a");
    fetched(&setup, 6).await;
    change_everything(&setup);
    drop(held);
    assert_eq!(searching.await.unwrap().unwrap().len(), 6);
    assert_eq!(changed(&account).await, 5);
    assert_eq!(setup.all_shown(&CHANGED).await, expected());
    setup.agrees_with_gmail(&account, &CHANGED).await;
    setup.pair.close().await;
}

#[tokio::test]
async fn new_mail_found_first_is_reported_exactly_once() {
    let setup = Setup::new("gmail-suche-neu").await;
    let gmail = &setup.gmail;
    gmail.fill("alt", 2, &[]);
    gmail.add("m-1", &["INBOX"]);
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();
    with_rules(&setup).await;

    gmail.add("neu", &["INBOX", "UNREAD"]);
    gmail.add("gesendet", &["SENT"]);
    let all = ["alt-1", "alt-2", "gesendet", "m-1", "neu"];
    for _ in 0..2 {
        assert_eq!(found(&account, "Rechnung").await, all);
    }
    assert!(marked_for_rules(&setup).await.is_empty());
    gmail.take_requests();
    let sync = account.sync_mail_now().await.unwrap();
    assert_eq!(new(&sync), ["neu"]);
    // Auch die alten holt niemand noch einmal.
    assert!(gmail.take_fetched().is_empty());
    assert_eq!(marked_for_rules(&setup).await, ["neu"]);
    assert_eq!(setup.count("gmail_missing").await, 0);
    found(&account, "Rechnung").await;
    assert_eq!(changed(&account).await, 0);

    // Der Abgleich kennt sie schon als neu, kann sie aber gerade nicht holen.
    gmail.add("neu-2", &["INBOX", "UNREAD"]);
    gmail.mailbox().refuse = Some(Box::new(|path| {
        (path == "messages/neu-2").then(|| refusal(503, "backendError"))
    }));
    assert!(account.sync_mail_now().await.is_err());
    gmail.mailbox().refuse = None;
    assert_eq!(found(&account, "neu 2").await, ["neu-2"]);
    gmail.take_requests();
    let sync = account.sync_mail_now().await.unwrap();
    assert_eq!(new(&sync), ["neu-2"]);
    assert!(gmail.take_fetched().is_empty());
    assert_eq!(changed(&account).await, 0);
    setup.pair.close().await;
}

/// Lässt Gmail auf jede Anfrage eine Stunde Pause verlangen.
fn refuse_for_an_hour(setup: &Setup) {
    let slow = || refusal(429, "rateLimitExceeded").insert_header("retry-after", "3600");
    setup.gmail.mailbox().refuse = Some(Box::new(move |_| Some(slow())));
}

#[tokio::test]
async fn a_new_search_or_the_sign_out_ends_the_previous_one() {
    let setup = Setup::new("gmail-suche-tippen").await;
    let gmail = &setup.gmail;
    gmail.fill("m", 40, &[]);
    gmail.write("m-1", "Köln");
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();
    gmail.take_requests();

    // Jede Mail braucht eine Weile; bis dahin tippt jemand weiter.
    let slow = AtomicUsize::new(5);
    gmail.mailbox().refuse = Some(Box::new(move |path| {
        let is_mail = path.starts_with("messages/");
        let left = || slow.try_update(Relaxed, Relaxed, |n| n.checked_sub(1));
        (is_mail && left().is_ok())
            .then(|| ResponseTemplate::new(503).set_delay(Duration::from_millis(400)))
    }));
    let first = search(&account, "Rechnung");
    fetched(&setup, 5).await;
    assert_eq!(found(&account, "Rechnung Köln").await.len(), 1);
    let error = first.await.unwrap().unwrap_err();
    assert_eq!(error.kind, ErrorKind::Cancelled);
    // Die Mails der ersten Suche fragt danach niemand mehr ab.
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(gmail.take_fetched(), ["m-1"]);

    refuse_for_an_hour(&setup);
    let error = account.search_at_provider("Hamburg").await.unwrap_err();
    assert_eq!(error.kind, ErrorKind::Network);
    let waiting = search(&account, "Bonn");
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(!waiting.is_finished());
    // Der Abgleich wartet nicht auf die Suche.
    assert!(account.sync_lock.try_lock().is_ok());
    let dismissed = setup.pair.state.dismiss(&setup.id);
    timeout(Duration::from_secs(5), dismissed)
        .await
        .unwrap()
        .unwrap();
    let error = waiting.await.unwrap().unwrap_err();
    assert_eq!(error.kind, ErrorKind::SignedOut);
    setup.pair.close().await;
}

#[tokio::test]
async fn one_bad_mail_stops_nothing_but_an_outage_is_told() {
    let setup = Setup::new("gmail-suche-fehler").await;
    let gmail = &setup.gmail;
    gmail.fill("m", 20, &[]);
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();

    gmail.mailbox().refuse = Some(Box::new(|path| match path {
        "messages/m-2" => Some(refusal(404, "notFound")),
        "messages/m-4" => Some(ResponseTemplate::new(200).set_body_string("kaputt")),
        "messages/m-9" => Some(refusal(503, "backendError")),
        _ => None,
    }));
    // Mittendrin: Wer sucht, erfährt es. Was schon da ist, bleibt.
    let error = account.search_at_provider("Rechnung").await.unwrap_err();
    assert_eq!(error.kind, ErrorKind::Unavailable);
    let kept: BTreeSet<String> = setup.mails("#archive").await.into_iter().collect();
    assert!(kept.contains("m-20") && !kept.contains("m-9"), "{kept:?}");

    gmail.take_requests();
    gmail.mailbox().refuse = Some(Box::new(|path| match path {
        "messages/m-2" => Some(refusal(404, "notFound")),
        "messages/m-4" => Some(ResponseTemplate::new(200).set_body_string("kaputt")),
        _ => None,
    }));
    let mut expected = ids("m", 20, 1);
    expected.retain(|id| id != "m-2" && id != "m-4");
    assert_eq!(found(&account, "Rechnung").await, sorted(expected));
    let again: BTreeSet<String> = gmail.take_fetched().into_iter().collect();
    assert!(again.is_disjoint(&kept), "{again:?}");

    let broken = |_: &Request| std::io::Error::from(std::io::ErrorKind::ConnectionReset);
    Mock::given(path_regex("^/gmail/"))
        .respond_with_err(broken)
        .with_priority(1)
        .mount(&setup.google)
        .await;
    let error = account.search_at_provider("Rechnung").await.unwrap_err();
    assert_eq!(error.kind, ErrorKind::Network);
    setup.pair.close().await;
}

#[tokio::test]
async fn searching_works_before_the_first_sync_and_during_a_comparison() {
    let setup = Setup::new("gmail-suche-anfang").await;
    let gmail = &setup.gmail;
    gmail.fill("m", 60, &["INBOX", "UNREAD"]);
    gmail.fill("alt", 3, &["UNREAD"]);
    let account = setup.added().await;
    assert_eq!(found(&account, "m 60").await, ["m-60"]);
    assert_eq!(found(&account, "alt 1").await, ["alt-1"]);
    // Seit der Suche hat sich etwas getan, und der erste Abgleich weiß davon.
    gmail.unlabel("m-60", &["UNREAD"]);
    gmail.delete("alt-1");
    gmail.add("neu", &["INBOX", "UNREAD"]);
    let sync = account.sync_mail_now().await.unwrap();
    assert_eq!(new(&sync), ["neu"]);
    assert_eq!(shown(&setup, "alt-1").await, None);
    let read = "INBOX gelesen notFlagged [INBOX]";
    assert_eq!(shown(&setup, "m-60").await.as_deref(), Some(read));

    // Der erste Abgleich ist noch nicht zu Ende.
    assert_eq!(found(&account, "m 1").await, ["m-1"]);
    assert!(setup.load_older(&account).await.is_empty());
    assert_eq!(setup.mails("INBOX").await.len(), 61);

    gmail.expire();
    assert_eq!(changed(&account).await, 0);
    // Zwischen zwei Abschnitten findet die Suche eine Mail, die der Vergleich nicht kennt.
    account.next_comparison_section().await.unwrap().unwrap();
    assert_eq!(found(&account, "alt 2").await, ["alt-2"]);
    gmail.unlabel("alt-2", &["UNREAD"]);
    setup.compare(&account).await;
    account.sync_mail_now().await.unwrap();
    let read = "#archive gelesen notFlagged []";
    assert_eq!(shown(&setup, "alt-2").await.as_deref(), Some(read));
    setup
        .agrees_with_gmail(&account, &["alt-2", "m-1", "m-60"])
        .await;
    setup.pair.close().await;
}
