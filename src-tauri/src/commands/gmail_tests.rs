//! Der Abgleich eines Gmail-Postfachs, von der Anfrage bis zur Datenbank. Gmail ist
//! nachgebaut (`google::test_server`), die Mails sind erfunden.

use std::collections::HashSet;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::time::Duration;

use tauri::Manager;
use tauri::test::MockRuntime;
use tokio::task::JoinHandle;
use tokio::time::timeout;
use wiremock::matchers::path_regex;
use wiremock::{Mock, Request, ResponseTemplate};

use super::accounts_tests::{app_state, snapshot};
use super::google_tests::Setup;
use super::*;
use crate::db::Db;
use crate::google::test_server::{Gmail, refusal};
use crate::model::MailAction;
use crate::provider::MailProvider;
use crate::sync::SyncError;

impl Setup {
    pub(super) fn db(&self) -> &Db {
        &self.pair.state.db
    }

    /// IDs der Mails an einem Platz, die neueste zuerst.
    pub(super) async fn mails(&self, folder_id: &str) -> Vec<String> {
        let sql = "SELECT id FROM message WHERE account_id = ? AND folder_id = ?
                   ORDER BY received_at DESC";
        let query = sqlx::query_scalar(sql).bind(&self.id).bind(folder_id);
        query.fetch_all(self.db()).await.unwrap()
    }

    pub(super) async fn count(&self, table: &'static str) -> i64 {
        let sql = format!("SELECT COUNT(*) FROM {table} WHERE account_id = ?");
        let query = sqlx::query_scalar(sqlx::AssertSqlSafe(sql)).bind(&self.id);
        query.fetch_one(self.db()).await.unwrap()
    }

    /// Vergleicht, was zu vergleichen ist, und gibt zurück, was sich dabei änderte.
    pub(super) async fn compare(&self, account: &AccountState) -> usize {
        let mut changed = 0;
        while let Some(section) = account.next_comparison_section().await.unwrap() {
            assert!(section.new_in_inbox.is_none());
            changed += section.summary.messages_changed;
        }
        changed
    }

    /// Holt nach, was fehlt, und gibt zurück, was dabei als neu galt.
    pub(super) async fn load_older(&self, account: &AccountState) -> Vec<String> {
        let (mut turn, mut new) = (Vec::new(), Vec::new());
        while let Some(section) = account.next_older_section(&mut turn).await.unwrap() {
            new.extend(section.new_in_inbox.map(|(_, ids)| ids).unwrap_or_default());
        }
        new
    }
}

/// `{prefix}-{from}` bis `{prefix}-{to}`, absteigend.
pub(super) fn ids(prefix: &str, from: usize, to: usize) -> Vec<String> {
    (to..=from).rev().map(|n| format!("{prefix}-{n}")).collect()
}

pub(super) fn sorted(mut ids: Vec<String>) -> Vec<String> {
    ids.sort();
    ids
}

#[tokio::test]
async fn the_newest_mail_comes_first_and_nothing_comes_twice() {
    let setup = Setup::new("gmail-abschnitte").await;
    let gmail = &setup.gmail;
    gmail.fill("m", 130, &["INBOX", "UNREAD"]);
    gmail.add("selbst", &["SENT", "INBOX"]);
    gmail.attach_to("m-3");
    let account = setup.added().await;

    let sync = account.sync_mail_now().await.unwrap();
    assert!(sync.is_partial && sync.new_in_inbox.unwrap().1.is_empty());
    let mut newest = vec!["selbst".to_owned()];
    newest.extend(ids("m", 130, 82));
    assert_eq!(setup.mails("INBOX").await, newest);
    let requests = gmail.take_requests();
    let first = |what: &str| requests.iter().position(|r| r.starts_with(what)).unwrap();
    assert!(first("profile") < first("messages?"), "{requests:?}");
    let mut fetched: Vec<String> = requests
        .iter()
        .filter_map(|r| r.strip_prefix("messages/").map(str::to_owned))
        .collect();
    let folders = account.shown_folders().await.unwrap();
    let missing: Vec<&str> = folders
        .iter()
        .filter(|f| f.older_missing)
        .map(|f| f.id.as_str())
        .collect();
    assert_eq!(missing, ["INBOX"]);

    // Mitten in einem Abschnitt fällt die Verbindung aus; danach startet Daylane neu.
    gmail.mailbox().refuse = Some(Box::new(|path| {
        (path == "messages/m-60").then(|| refusal(503, "backendError"))
    }));
    account.next_older_section(&mut Vec::new()).await.unwrap();
    let kept = setup.mails("INBOX").await.len();
    assert!((51..100).contains(&kept), "{kept}");
    gmail.mailbox().refuse = None;
    let interrupted = gmail.take_fetched();
    fetched.extend(interrupted.into_iter().filter(|id| id != "m-60"));

    let account = setup.after_restart().await;
    assert!(setup.load_older(&account).await.is_empty());
    assert_eq!(setup.mails("INBOX").await.len(), 131);
    fetched.extend(gmail.take_fetched());
    let unique: HashSet<&String> = fetched.iter().collect();
    assert_eq!((fetched.len(), unique.len()), (131, 131));

    let folders = account.shown_folders().await.unwrap();
    assert!(folders.iter().all(|f| !f.older_missing));
    for (id, expected) in [("m-3", true), ("m-4", false)] {
        let mail = db::get_message(setup.db(), &setup.id, id).await.unwrap();
        assert_eq!(mail.unwrap().has_attachments, Some(expected), "{id}");
    }

    // Danach ändert ein Abruf ohne Neues nichts.
    gmail.take_requests();
    let sync = account.sync_mail_now().await.unwrap();
    let summary = sync.summary;
    assert_eq!((summary.folders_changed, summary.messages_changed), (0, 0));
    let requests = gmail.take_requests();
    let others: Vec<_> = requests
        .iter()
        .filter(|r| !r.starts_with("labels"))
        .collect();
    assert!(
        others.len() == 1 && others[0].starts_with("history?"),
        "{others:?}"
    );
    assert_eq!(setup.count("gmail_missing").await, 0);
    setup.pair.close().await;
}

#[tokio::test]
async fn new_mail_goes_before_older_and_only_new_mail_counts_as_new() {
    let setup = Setup::new("gmail-neu").await;
    let gmail = &setup.gmail;
    gmail.fill("m", 160, &["INBOX", "UNREAD"]);
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();
    // Als gälten Regeln schon; auch dann sind nachgeholte Mails nicht vorgemerkt.
    sqlx::query("UPDATE account SET rules_since = '2020-01-01T00:00:00Z' WHERE id = ?")
        .bind(&setup.id)
        .execute(setup.db())
        .await
        .unwrap();
    gmail.take_requests();

    gmail.fill("neu", 2, &["INBOX", "UNREAD"]);
    let section = account.next_older_section(&mut Vec::new()).await.unwrap();
    let new = section.unwrap().new_in_inbox.unwrap();
    assert_eq!(new, ("INBOX".to_owned(), ids("neu", 2, 1)));
    let mut fetched = gmail.take_fetched();
    assert_eq!(fetched.len(), 52, "danach ältere");
    fetched.truncate(2);
    assert_eq!(sorted(fetched), ["neu-1", "neu-2"]);

    gmail.fill("spaet", 1, &["INBOX"]);
    let sync = account.sync_mail_now().await.unwrap();
    assert_eq!(sync.new_in_inbox.unwrap().1, ["spaet-1"]);
    assert!(sync.is_partial);
    assert!(setup.load_older(&account).await.is_empty());
    assert_eq!(setup.mails("INBOX").await.len(), 163);

    let marked: Vec<String> =
        sqlx::query_scalar("SELECT message_id FROM rule_pending WHERE account_id = ? ORDER BY 1")
            .bind(&setup.id)
            .fetch_all(setup.db())
            .await
            .unwrap();
    assert_eq!(marked, ["neu-1", "neu-2", "spaet-1"]);
    setup.pair.close().await;
}

/// Die Listen von Mails, nach denen gefragt wurde, ohne die mit Anhang.
fn listed(gmail: &Gmail) -> usize {
    let requests = gmail.take_requests();
    let lists = requests.iter().filter(|r| r.starts_with("messages?"));
    lists.filter(|r| !r.contains("attachment")).count()
}

#[tokio::test]
async fn long_lists_are_read_page_by_page() {
    let setup = Setup::new("gmail-lang").await;
    let gmail = &setup.gmail;
    gmail.fill("s", 1_120, &["SENT"]);
    // Steht unter denen mit Anhang ganz oben, unter allen erst auf der dritten Seite.
    gmail.attach_to("s-90");
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();
    assert_eq!(setup.count("gmail_missing").await, 500);
    gmail.take_requests();

    let section = async || {
        account.next_older_section(&mut Vec::new()).await.unwrap();
        let missing = setup.count("gmail_missing").await;
        (listed(gmail), missing)
    };
    // Ein Vermerk verschwindet einen Abschnitt, nachdem die Mail gespeichert ist.
    assert_eq!(section().await, (1, 950));
    assert_eq!(setup.mails("SENT").await, ids("s", 1_120, 1_021));
    // Gmail kennt die Marke nicht mehr: Von vorn, und nichts steht doppelt.
    let once = AtomicBool::new(true);
    gmail.mailbox().refuse = Some(Box::new(move |path| {
        let is_next = path.contains("pageToken") && !path.contains("attachment");
        (is_next && once.swap(false, Relaxed)).then(|| refusal(400, "invalidArgument"))
    }));
    assert_eq!(section().await, (2, 900));

    // Nach einem Neustart ebenso.
    let account = setup.after_restart().await;
    let mut missing = Vec::new();
    for _ in 0..3 {
        account.sync_mail_now().await.unwrap();
        missing.push(setup.count("gmail_missing").await);
        assert_eq!(listed(gmail), 1);
    }
    // Auf der dritten Seite standen 120, die noch niemand kannte.
    assert_eq!(missing, [850, 800, 870]);
    account.sync_mail_now().await.unwrap();
    assert_eq!(listed(gmail), 0);
    let with_attachments: Vec<String> = sqlx::query_scalar(
        "SELECT message_id FROM gmail_missing WHERE account_id = ? AND has_attachments = 1",
    )
    .bind(&setup.id)
    .fetch_all(setup.db())
    .await
    .unwrap();
    assert_eq!(with_attachments, ["s-90"]);
    setup.pair.close().await;
}

/// Zwischen zwei Seiten zieht eine Mail dorthin, wo die Liste schon vorbei ist. Auf keiner der
/// übrigen Seiten steht sie mehr.
#[tokio::test]
async fn mail_that_moves_behind_a_list_is_not_lost() {
    let setup = Setup::new("gmail-vorbei").await;
    let gmail = &setup.gmail;
    gmail.fill("weg", 520, &["TRASH"]);
    gmail.fill("m", 520, &["INBOX"]);
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();
    account.sync_folder_locked("TRASH").await.unwrap();

    gmail.label("m-3", &["TRASH"]);
    gmail.unlabel("m-3", &["INBOX"]);
    account.sync_folder_locked("TRASH").await.unwrap();
    assert_eq!(setup.mails("TRASH").await[0], "m-3");
    setup.pair.close().await;
}

#[tokio::test]
async fn every_folder_and_label_arrives_and_follows() {
    let setup = Setup::new("gmail-ordner").await;
    let gmail = &setup.gmail;
    let own = |id: &str, name: &str| (id.to_owned(), name.to_owned());
    gmail.mailbox().labels = vec![own("Label_1", "Verein"), own("Label_2", "Reise")];
    for (id, labels) in [
        ("eingang", &["INBOX", "UNREAD", "Label_1", "Label_9"][..]),
        ("gesendet", &["SENT"]),
        ("entwurf", &["DRAFT"]),
        ("spam", &["SPAM", "UNREAD"]),
        ("papierkorb", &["TRASH", "INBOX"]),
        ("archiv", &["Label_2"]),
        ("archiv-2", &[]),
    ] {
        gmail.add(id, labels);
    }
    let account = setup.added().await;
    // So steht es bei Konten aus der Zeit, als das Postfach noch leer blieb.
    let mut conn = setup.db().acquire().await.unwrap();
    db::set_delta_link(&mut conn, &setup.id, db::MAIL_FOLDERS_RESOURCE, "")
        .await
        .unwrap();
    drop(conn);

    let sync = account.sync_mail_now().await.unwrap();
    assert_eq!(sync.summary.folders_changed, 6);
    // Die übrigen Ordner kommen erst beim Öffnen.
    assert_eq!(sync.summary.messages_changed, 2);
    let mut found = Vec::new();
    for folder in account.shown_folders().await.unwrap() {
        account.sync_folder_locked(&folder.id).await.unwrap();
        let mails = setup.mails(&folder.id).await.join(" ");
        let role = folder.role.unwrap();
        found.push((role, folder.total_count, folder.unread_count, mails));
    }
    found.sort();
    let expected = [
        ("archive", 0, 0, "archiv-2 archiv"),
        ("deleteditems", 1, 0, "papierkorb"),
        ("drafts", 1, 0, "entwurf"),
        ("inbox", 2, 1, "eingang"),
        ("junkemail", 1, 1, "spam"),
        ("sentitems", 1, 0, "gesendet"),
    ];
    let expected = expected
        .map(|(role, total, unread, mails)| (role.to_owned(), total, unread, mails.to_owned()));
    assert_eq!(found, expected);
    let labels = db::gmail_labels(setup.db(), &setup.id).await.unwrap();
    assert_eq!(labels.len(), 9);
    let of = async |mail: &str| db::message_labels(setup.db(), &setup.id, mail).await;
    assert_eq!(
        of("eingang").await,
        ["INBOX", "Label_1", "Label_9", "UNREAD"]
    );

    // Unverändert, dann eines umbenannt und eines gelöscht: Die Ordner betrifft beides nicht.
    let folders_changed = async || {
        let sync = account.sync_mail_now().await.unwrap();
        sync.summary.folders_changed
    };
    assert_eq!(folders_changed().await, 0);
    gmail.mailbox().labels = vec![own("Label_1", "Chor")];
    assert_eq!(folders_changed().await, 0);
    let labels = db::gmail_labels(setup.db(), &setup.id).await.unwrap();
    let names: Vec<&str> = labels
        .iter()
        .filter(|l| l.kind.as_deref() == Some("user"))
        .map(|l| l.name.as_str())
        .collect();
    assert_eq!(names, ["Chor"]);
    assert!(of("archiv").await.is_empty());

    gmail.add("eingang-2", &["INBOX"]);
    assert_eq!(folders_changed().await, 1);
    setup.pair.close().await;
}

#[tokio::test]
async fn mail_that_is_gone_or_unreadable_stops_nothing() {
    let setup = Setup::new("gmail-luecken").await;
    let gmail = &setup.gmail;
    gmail.fill("m", 5, &["INBOX"]);
    gmail.mailbox().refuse = Some(Box::new(|path| match path {
        "messages/m-2" => Some(refusal(404, "notFound")),
        "messages/m-4" => Some(ResponseTemplate::new(200).set_body_string("kaputt")),
        _ => None,
    }));
    let account = setup.added().await;
    let sync = account.sync_mail_now().await.unwrap();
    assert_eq!(setup.mails("INBOX").await, ["m-5", "m-3", "m-1"]);
    assert!(!sync.is_partial);
    gmail.take_requests();
    account.sync_mail_now().await.unwrap();
    let again = gmail.take_fetched();
    assert!(!again.contains(&"m-4".to_owned()), "{again:?}");
    setup.pair.close().await;
}

/// Bis Daylane Texte und Anhänge von Gmail holen kann, scheitert das. „Gibt es nicht mehr“
/// hieße es sonst, und die Mail verschwände.
#[tokio::test]
async fn mail_stays_when_its_text_cannot_be_read() {
    let mut setup = Setup::new("gmail-bleibt").await;
    setup.gmail.fill("m", 3, &["INBOX", "UNREAD"]);
    setup.gmail.add("entwurf", &["DRAFT"]);
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();
    account.sync_folder_locked("DRAFT").await.unwrap();
    let before = snapshot(setup.db(), &setup.id).await;

    account.prefetch_bodies().await;
    let client = account.client().unwrap();
    let body = crate::sync::message_body(setup.db(), &client, &setup.id, "m-1").await;
    assert!(matches!(
        body,
        Err(SyncError::Provider(ProviderError::Unsupported))
    ));
    let app: tauri::App<MockRuntime> = tauri::test::mock_app();
    let spare = app_state(&setup.pair.server, setup.db().clone()).await;
    app.manage(std::mem::replace(&mut setup.pair.state, spare));
    let state = || app.state::<AppState>();
    let of = |id: &str| (setup.id.clone(), id.to_owned());
    let (account_id, mail) = of("m-1");
    assert!(message_detail(state(), account_id, mail).await.is_err());
    let (account_id, mail) = of("m-2");
    let files = attachments::message_attachments(state(), account_id, mail).await;
    assert!(files.is_err());
    let (account_id, mail) = of("entwurf");
    assert!(
        drafts::adopt_draft(state(), account_id, mail)
            .await
            .is_err()
    );

    assert_eq!(snapshot(setup.db(), &setup.id).await, before);
    setup.pair.close().await;
}

#[tokio::test]
async fn changes_are_refused_before_anything_happens() {
    let setup = Setup::new("gmail-nur-lesen").await;
    setup.gmail.fill("m", 2, &["INBOX", "UNREAD"]);
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();
    let before = snapshot(setup.db(), &setup.id).await;
    assert!(!account.capabilities().changes_mail);
    assert!(!account.applies_rules(), "Regeln und Vorschläge");

    let mails = ["m-1".to_owned()];
    let to_folder = MailAction::Move {
        folder_id: "SENT".into(),
    };
    for action in [
        MailAction::MarkRead,
        MailAction::Archive,
        MailAction::Delete,
        to_folder,
    ] {
        let result = account.mail_to_change("INBOX", &mails, true, &action).await;
        let error = result.err().unwrap();
        assert_eq!(error.kind, ErrorKind::Invalid, "{action:?}");
        assert_eq!(error.message, texts::mail::read_only());
    }
    let start = "2027-01-04T09:00:00Z";
    assert!(account.plan_mail("m-1", start).await.is_err());
    assert!(account.unplan_mail("m-1").await.is_err());
    let folders = account
        .change_folders(|_| async { panic!("Ordner geändert") as Result<(), _> })
        .await;
    assert_eq!(folders.err().unwrap().kind, ErrorKind::Invalid);
    assert!(setup.pair.state.changeable(&setup.id).is_err());
    assert!(setup.pair.state.changeable(&setup.pair.a).is_ok());

    assert_eq!(snapshot(setup.db(), &setup.id).await, before);
    setup.pair.close().await;
}

#[tokio::test]
async fn waiting_blocks_nobody_and_ends_with_the_sign_out() {
    let setup = Setup::new("gmail-warten").await;
    let gmail = &setup.gmail;
    gmail.fill("m", 60, &["INBOX"]);
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();

    // Google verlangt eine Stunde Pause.
    let slow = || refusal(429, "rateLimitExceeded").insert_header("retry-after", "3600");
    gmail.mailbox().refuse = Some(Box::new(move |_| Some(slow())));
    let syncing = tokio::spawn({
        let account = account.clone();
        async move { account.sync_mail_now().await.err().unwrap().kind }
    });
    let waiting = Duration::from_millis(300);
    tokio::time::sleep(waiting).await;
    assert!(!syncing.is_finished());
    syncing.abort();
    let _ = syncing.await;

    // Ältere Mails warten darauf, ohne den Abgleich zu sperren.
    let older = tokio::spawn({
        let account = account.clone();
        async move {
            let section = account.next_older_section(&mut Vec::new()).await;
            section.err().unwrap().kind
        }
    });
    tokio::time::sleep(waiting).await;
    assert!(!older.is_finished());
    assert!(account.sync_lock.try_lock().is_ok());
    // Ein Abruf wartet in der Anfrage selbst.
    let syncing = tokio::spawn({
        let account = account.clone();
        async move { account.sync_mail_now().await.err().unwrap().kind }
    });
    tokio::time::sleep(waiting).await;
    assert!(account.sync_lock.try_lock().is_err());

    let dismissed = setup.pair.state.dismiss(&setup.id);
    timeout(Duration::from_secs(5), dismissed)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(older.await.unwrap(), ErrorKind::SignedOut);
    assert_eq!(syncing.await.unwrap(), ErrorKind::SignedOut);
    setup.pair.close().await;
}

/// Holt im Hintergrund nach, was fehlt, bis das Konto abgemeldet wird. Dazu, wie viele Mails
/// jeder gemeldete Abschnitt änderte.
pub(super) fn follow_older(
    account: &Arc<AccountState>,
) -> (JoinHandle<()>, Arc<Mutex<Vec<usize>>>) {
    let reported = Arc::new(Mutex::new(Vec::new()));
    let following = tokio::spawn({
        let (account, reported) = (account.clone(), reported.clone());
        async move {
            let report = |section: crate::background::mail::MailSync| {
                let changed = section.summary.messages_changed;
                reported.lock().unwrap().push(changed);
                std::future::ready(())
            };
            let first_pause = Duration::from_millis(20);
            account.follow_older_mail(first_pause, report).await;
        }
    });
    (following, reported)
}

pub(super) async fn until(done: impl Fn() -> bool) {
    let done = async {
        while !done() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    timeout(Duration::from_secs(20), done).await.unwrap();
}

#[tokio::test]
async fn older_mail_follows_by_itself_even_after_an_outage() {
    let setup = Setup::new("gmail-nachholen").await;
    let gmail = &setup.gmail;
    gmail.fill("m", 170, &["INBOX"]);
    let account = setup.added().await;
    let (following, reported) = follow_older(&account);
    account.sync_mail_now().await.unwrap();

    // Zweimal bricht die Verbindung ab.
    let broken = |_: &Request| std::io::Error::from(std::io::ErrorKind::ConnectionReset);
    Mock::given(path_regex("^/gmail/"))
        .respond_with_err(broken)
        .up_to_n_times(2)
        .with_priority(1)
        .mount(&setup.google)
        .await;
    // Danach antwortet Google dreimal mit einem Fehler.
    let errors = AtomicUsize::new(3);
    gmail.mailbox().refuse = Some(Box::new(move |_| {
        let left = errors.try_update(Relaxed, Relaxed, |n| n.checked_sub(1));
        left.ok().map(|_| refusal(503, "backendError"))
    }));
    account.older_mail.notify_one();
    until(|| reported.lock().unwrap().iter().sum::<usize>() == 120).await;
    assert_eq!(setup.mails("INBOX").await.len(), 170);
    setup.pair.state.dismiss(&setup.id).await.unwrap();
    following.await.unwrap();
    assert_eq!(*reported.lock().unwrap(), [50, 50, 20]);
    setup.pair.close().await;
}

#[tokio::test]
async fn a_rejected_token_is_renewed_once() {
    let setup = Setup::new("gmail-token").await;
    let gmail = &setup.gmail;
    gmail.add("m-1", &["INBOX"]);
    let account = setup.added().await;
    let asked = setup.token_requests().await;

    let rejections = AtomicUsize::new(1);
    let once = move |_: &str| {
        let left = rejections.try_update(Relaxed, Relaxed, |n| n.checked_sub(1));
        left.ok().map(|_| refusal(401, "authError"))
    };
    gmail.mailbox().refuse = Some(Box::new(once));
    account.sync_mail_now().await.unwrap();
    assert_eq!(setup.token_requests().await, asked + 1);
    assert_eq!(setup.mails("INBOX").await, ["m-1"]);

    gmail.mailbox().refuse = Some(Box::new(|_| Some(refusal(401, "authError"))));
    let client = account.client().unwrap();
    let error = client.mail_folders_delta(None).await.unwrap_err();
    assert!(matches!(error, ProviderError::Unauthorized(_)), "{error}");
    assert_eq!(setup.token_requests().await, asked + 2);

    for (reason, kind, message) in [
        (
            "domainPolicy",
            ErrorKind::Denied,
            AuthError::GoogleBlockedByAdmin.to_string(),
        ),
        (
            "accessNotConfigured",
            ErrorKind::Other,
            texts::provider::gmail_api_disabled().to_owned(),
        ),
    ] {
        gmail.mailbox().refuse = Some(Box::new(move |_| Some(refusal(403, reason))));
        let error = account.sync_mail_now().await.err().unwrap();
        assert_eq!((error.kind, error.message), (kind, message));
    }
    setup.pair.close().await;
}
