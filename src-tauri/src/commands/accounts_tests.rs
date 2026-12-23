//! Zwei Konten nebeneinander, mit absichtlich gleichen IDs für Mails, Ordner,
//! Termine und Kontakte: Was eins tut, darf beim anderen nichts ändern. Graph
//! und Anmeldeserver sind nachgebaut (wiremock), der Schlüsselbund liegt im
//! Speicher.

use std::collections::BTreeMap;
use std::sync::{Arc, Once};
use std::time::Duration;

use serde_json::json;
use sqlx::{Column, Row, TypeInfo, ValueRef};
use tauri::Manager;
use tauri::test::MockRuntime;
use url::Url;
use wiremock::matchers::any;
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

use super::accounts::AccountEvent;
use super::*;
use crate::auth::{SecretStore, Session, tests_support::http_client};
use crate::model::{
    Calendar, Contact, ContactFolder, EditScope, Event, FileInfo, MailAction, MailFolder,
};
use crate::rules::{Condition, Definition, RuleAction, TextMatch};
use crate::sync::{contact_ops, mail_ops, mail_plan, pending};

const CLIENT_ID: &str = "0b6f2c1e-1d2a-4c3b-9e8f-123456789abc";
const NEXT_YEAR: &str = "2027-06-01T09:00:00Z";

/// Zwei angemeldete Konten. Der Schlüsselbund gilt für alle Tests zugleich,
/// deshalb tragen die Konto-IDs den Namen des Tests.
struct Pair {
    state: AppState,
    server: MockServer,
    a: String,
    b: String,
    dir: PathBuf,
}

impl Drop for Pair {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn keyring() -> Arc<KeyringStore> {
    static MOCK: Once = Once::new();
    MOCK.call_once(|| {
        keyring_core::set_default_store(keyring_core::mock::Store::new().unwrap());
    });
    Arc::new(KeyringStore)
}

fn config(server: &MockServer) -> AuthConfig {
    let mut config = AuthConfig::new(CLIENT_ID, None).unwrap();
    config.login_base = Url::parse(&server.uri()).unwrap();
    config.graph_base = Url::parse(&format!("{}/v1.0/", server.uri())).unwrap();
    config
}

/// Zustand der App ohne Konten, außer denen, die schon in `db` stehen.
async fn app_state(server: &MockServer, db: Db) -> AppState {
    let state = AppState {
        db,
        set_aside: None,
        config: Ok(config(server)),
        config_path: PathBuf::new(),
        store: Ok(keyring()),
        http: http_client(),
        accounts: Accounts::default(),
        browser_round: std::sync::Mutex::new(None),
        settings: std::sync::RwLock::new(SettingsSlot::from(crate::settings::Loaded {
            settings: Settings::default(),
            fresh: false,
            problem: None,
        })),
        settings_path: PathBuf::new(),
        settings_changed: watch::Sender::new(()),
    };
    state.restore_accounts().await.unwrap();
    state
}

impl Pair {
    /// `graph` beantwortet Anfragen an Graph; das erste Argument ist das
    /// Konto, dessen Token sie tragen.
    async fn new(
        test: &str,
        graph: impl Fn(&str, &Request) -> ResponseTemplate + Send + Sync + 'static,
    ) -> Self {
        let server = MockServer::start().await;
        let (a, b) = (format!("{test}-a"), format!("{test}-b"));
        Mock::given(any())
            .respond_with(move |request: &Request| {
                if request.url.path().ends_with("/token") {
                    return token_for(request);
                }
                let auth = request.headers["authorization"].to_str().unwrap();
                graph(auth.strip_prefix("Bearer at-").unwrap(), request)
            })
            .mount(&server)
            .await;
        // Eine Datei wie in der App: mit mehreren Verbindungen zugleich.
        let dir = std::env::temp_dir().join(format!("daylane-{test}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let key = db::DbKey::random();
        let opened = db::open(&dir.join("test.sqlite"), &key, true).await;
        let db = opened.unwrap().db;
        for id in [&a, &b] {
            let email = format!("{id}@example.org");
            db::upsert_account(&db, id, &email, None).await.unwrap();
            keyring().save(id, &format!("rt-{id}")).unwrap();
            fill(&db, id).await;
        }
        let state = app_state(&server, db).await;
        Self {
            state,
            server,
            a,
            b,
            dir,
        }
    }

    /// Am Ende jedes Tests: Verbindungen, die beim Beenden des Testlaufs noch
    /// offen sind, lassen SQLCipher abstürzen.
    async fn close(self) {
        self.state.db.close().await;
    }

    fn account(&self, id: &str) -> Arc<AccountState> {
        self.state.account(id).unwrap()
    }
}

/// Der Anmeldeserver: Das Refresh-Token `rt-x` ergibt das Access-Token `at-x`.
fn token_for(request: &Request) -> ResponseTemplate {
    let form: BTreeMap<String, String> = url::form_urlencoded::parse(&request.body)
        .into_owned()
        .collect();
    let refresh = &form["refresh_token"];
    if refresh.ends_with("abgelaufen") {
        return ResponseTemplate::new(400).set_body_json(json!({ "error": "invalid_grant" }));
    }
    ResponseTemplate::new(200).set_body_json(json!({
        "token_type": "Bearer",
        "expires_in": 3600,
        "access_token": refresh.replacen("rt-", "at-", 1),
        "refresh_token": refresh,
    }))
}

fn content(subject: &str) -> DraftContent {
    DraftContent {
        subject: subject.into(),
        to: vec![Recipient {
            name: None,
            address: Some("jana@example.org".into()),
        }],
        cc: vec![],
        bcc: vec![],
        body_html: "<p>Hallo</p>".into(),
    }
}

/// Legt in jedem Konto dasselbe an: gleiche IDs, nur der Text nennt das Konto.
async fn fill(db: &Db, account_id: &str) {
    let text = |what: &str| Some(format!("{what} von {account_id}"));
    let mut conn = db.acquire().await.unwrap();
    for id in ["inbox", "archive", "deleteditems", "projekt"] {
        let folder = MailFolder {
            id: id.into(),
            display_name: Some(id.into()),
            ..MailFolder::default()
        };
        db::upsert_folder(&mut conn, account_id, &folder)
            .await
            .unwrap();
    }
    for id in ["m-1", "m-2"] {
        let message = Message {
            id: id.into(),
            folder_id: "inbox".into(),
            conversation_id: Some("c-1".into()),
            subject: text("Mail"),
            from: Some(Recipient {
                name: None,
                address: Some("jana@example.org".into()),
            }),
            received_at: Some("2026-12-20T08:00:00Z".into()),
            is_read: Some(false),
            ..Message::default()
        };
        db::upsert_message(&mut conn, account_id, &message)
            .await
            .unwrap();
    }
    let calendar = Calendar {
        id: "cal".into(),
        is_default: true,
        can_edit: Some(true),
        ..Calendar::default()
    };
    db::upsert_calendar(&mut conn, account_id, &calendar, 0)
        .await
        .unwrap();
    let event = Event {
        id: "e-1".into(),
        calendar_id: "cal".into(),
        subject: text("Termin"),
        start: Some(NEXT_YEAR.into()),
        end: Some("2027-06-01T10:00:00Z".into()),
        ..Event::default()
    };
    db::upsert_event(&mut conn, account_id, &event)
        .await
        .unwrap();
    let folder = ContactFolder {
        id: "kontakte".into(),
        is_default: true,
        ..ContactFolder::default()
    };
    db::upsert_contact_folder(&mut conn, account_id, &folder, 0)
        .await
        .unwrap();
    let contact = Contact {
        id: "k-1".into(),
        folder_id: "kontakte".into(),
        display_name: text("Jana"),
        ..Contact::default()
    };
    db::upsert_contact(&mut conn, account_id, &contact)
        .await
        .unwrap();
    drop(conn);

    for role in ["inbox", "archive", "deleteditems"] {
        db::set_well_known_folder(db, account_id, role, role)
            .await
            .unwrap();
    }
    let subject = text("Ausgang").unwrap();
    db::insert_outbox(
        db,
        account_id,
        "o-1",
        ComposeKind::New,
        None,
        &content(&subject),
        None,
    )
    .await
    .unwrap();
    db::save_draft(
        db,
        account_id,
        "d-1",
        ComposeKind::New,
        None,
        &content("Entwurf"),
    )
    .await
    .unwrap();
    let file = FileInfo {
        name: "Plan.txt",
        content_type: "text/plain",
        content_id: None,
    };
    db::add_attachment(db, account_id, "d-1", "an-1", file, b"Plan")
        .await
        .unwrap();
    for id in ["r-1", "r-2"] {
        db::insert_mail_rule(db, account_id, id, "Rechnungen", &definition())
            .await
            .unwrap();
    }
}

fn definition() -> Definition {
    Definition {
        version: 1,
        when: Condition::Subject {
            matching: TextMatch::Contains,
            values: vec!["Rechnung".into()],
        },
        actions: vec![RuleAction::Move {
            folder_id: "projekt".into(),
        }],
        stop: false,
        wait: None,
    }
}

/// Alles, was die Datenbank zu einem Konto weiß, Zeile für Zeile. Neue Tabellen
/// sind von selbst dabei.
async fn snapshot(db: &Db, account_id: &str) -> BTreeMap<String, Vec<String>> {
    let tables: Vec<(String, String)> = sqlx::query_as(
        "SELECT t.name, c.name FROM sqlite_master t, pragma_table_info(t.name) c
         WHERE t.type = 'table'
           AND (c.name = 'account_id' OR (t.name = 'account' AND c.name = 'id'))",
    )
    .fetch_all(db)
    .await
    .unwrap();
    assert!(tables.len() > 15, "{tables:?}");
    let mut all = BTreeMap::new();
    for (table, key) in tables {
        let sql = format!("SELECT * FROM \"{table}\" WHERE \"{key}\" = ? ORDER BY 1, 2");
        let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(account_id)
            .fetch_all(db)
            .await
            .unwrap();
        all.insert(table, rows.iter().map(show).collect());
    }
    all
}

fn show(row: &sqlx::sqlite::SqliteRow) -> String {
    (0..row.len())
        .map(|i| {
            let raw = row.try_get_raw(i).unwrap();
            let value = match raw.type_info().name() {
                "NULL" => "NULL".to_owned(),
                "INTEGER" => row.get::<i64, _>(i).to_string(),
                "REAL" => row.get::<f64, _>(i).to_string(),
                "BLOB" => format!("{:?}", row.get::<Vec<u8>, _>(i)),
                _ => row.get::<String, _>(i),
            };
            format!("{}={value}", row.column(i).name())
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn no_graph(account: &str, request: &Request) -> ResponseTemplate {
    panic!("{account}: {} {}", request.method, request.url)
}

/// Prüft nach jedem Schritt: Bei `a` hat sich etwas getan, bei `b` nichts.
struct Watch<'a> {
    pair: &'a Pair,
    a: BTreeMap<String, Vec<String>>,
    b: BTreeMap<String, Vec<String>>,
}

impl<'a> Watch<'a> {
    async fn new(pair: &'a Pair) -> Self {
        Self {
            a: snapshot(&pair.state.db, &pair.a).await,
            b: snapshot(&pair.state.db, &pair.b).await,
            pair,
        }
    }

    async fn after(&mut self, step: &str) {
        let a = snapshot(&self.pair.state.db, &self.pair.a).await;
        assert_ne!(a, self.a, "{step} hat bei a nichts geändert");
        self.a = a;
        let b = snapshot(&self.pair.state.db, &self.pair.b).await;
        assert_eq!(b, self.b, "{step} hat b verändert");
    }
}

/// Die Aktionen, die ihre Kommandos im Hintergrund weiterschicken, hier ohne
/// Fenster: Mails, Termine, Kontakte, Entwürfe.
#[tokio::test]
async fn actions_change_only_their_account() {
    let pair = Pair::new("aktionen", no_graph).await;
    let (db, a) = (&pair.state.db, pair.a.as_str());
    let mut watch = Watch::new(&pair).await;
    let mut n = 0;
    let mut next_id = move || {
        n += 1;
        format!("op-{n}")
    };

    for (action, whole) in [
        (MailAction::MarkRead, false),
        (MailAction::MarkRead, true),
        (MailAction::Archive, true),
    ] {
        let folder = "inbox";
        let ids = ["m-1".to_owned()];
        let mails = mail_ops::affected_messages(db, a, folder, &ids, whole, &action)
            .await
            .unwrap();
        assert_eq!(mails.len(), if whole { 2 } else { 1 });
        let changed = mail_ops::queue_action(db, a, &mails, &action, &mut next_id)
            .await
            .unwrap();
        assert!(changed > 0);
        watch.after(&format!("{action:?}")).await;
    }

    let event = db::get_event(db, a, "e-1").await.unwrap().unwrap();
    pending::queue_delete(db, a, "op-termin", &event, EditScope::Occurrence)
        .await
        .unwrap();
    watch.after("Termin löschen").await;

    let contact = db::get_contact(db, a, "k-1").await.unwrap().unwrap();
    contact_ops::queue_delete(db, a, "op-kontakt", &contact, "Jana")
        .await
        .unwrap();
    watch.after("Kontakt löschen").await;

    let kind = ComposeKind::New;
    db::save_draft(db, a, "d-1", kind, None, &content("Neu"))
        .await
        .unwrap();
    watch.after("Entwurf speichern").await;
    assert!(
        db::queue_draft(db, a, "d-1", &content("Neu"), Some(NEXT_YEAR))
            .await
            .unwrap()
    );
    watch.after("Entwurf senden").await;
    pair.close().await;
}

#[tokio::test]
async fn planning_a_mail_changes_only_its_account() {
    let pair = Pair::new("einplanen", no_graph).await;
    let mut watch = Watch::new(&pair).await;
    let db = &pair.state.db;
    assert!(
        mail_plan::plan(db, &pair.a, "m-1", NEXT_YEAR, "op-1")
            .await
            .unwrap()
    );
    watch.after("Einplanen").await;
    assert!(mail_plan::unplan(db, &pair.a, "m-1", "op-2").await.unwrap());
    watch.after("Ausplanen").await;
    pair.close().await;
}

/// So kommt es in der Oberfläche an.
fn text_of(value: &impl Serialize) -> String {
    serde_json::to_string(value).unwrap()
}

/// Kommandos, wie die Oberfläche sie aufruft.
#[tokio::test]
async fn commands_reach_only_the_account_they_name() {
    let mut pair = Pair::new("kommandos", no_graph).await;
    let (a, b) = (pair.a.clone(), pair.b.clone());
    let app: tauri::App<MockRuntime> = tauri::test::mock_app();
    let spare = app_state(&pair.server, pair.state.db.clone()).await;
    app.manage(std::mem::replace(&mut pair.state, spare));
    let state = || app.state::<AppState>();

    // Lesen: jedes Konto sieht seine Fassung.
    for id in [&a, &b] {
        let mails = folder_messages(state(), id.clone(), "inbox".into(), 10)
            .await
            .unwrap();
        let conversation = conversation_messages(state(), id.clone(), "inbox".into(), "m-1".into())
            .await
            .unwrap();
        let found = search_messages(state(), id.clone(), "Mail".into(), false)
            .await
            .unwrap();
        let outbox = outbox_items(state(), id.clone()).await.unwrap();
        let days = ("2027-05-31T00:00:00Z", "2027-06-02T00:00:00Z");
        let events = calendar_events(state(), id.clone(), days.0.into(), days.1.into())
            .await
            .unwrap();
        let people = contacts(state(), id.clone(), None, None).await.unwrap();
        assert_eq!((mails.len(), conversation.len(), found.len()), (2, 2, 2));
        for (what, text) in [
            ("Mail", text_of(&mails)),
            ("Mail", text_of(&conversation)),
            ("Mail", text_of(&found)),
            ("Ausgang", text_of(&outbox)),
            ("Termin", text_of(&events)),
            ("Jana", text_of(&people)),
        ] {
            assert!(text.contains(&format!("{what} von {id}")), "{text}");
            let other = if *id == a { &b } else { &a };
            assert!(!text.contains(other.as_str()), "{text}");
        }
    }

    // Schreiben: nur bei `a`.
    let mut watch = Watch::new(&pair).await;
    let id = || a.clone();
    set_sender_group(state(), id(), "jana@example.org".into(), false)
        .await
        .unwrap();
    watch.after("set_sender_group").await;
    set_done_folder(state(), id(), "projekt".into())
        .await
        .unwrap();
    watch.after("set_done_folder").await;
    enable_mail_rule(state(), id(), "r-1".into(), false)
        .await
        .unwrap();
    watch.after("enable_mail_rule").await;
    order_mail_rules(state(), id(), vec!["r-2".into(), "r-1".into()])
        .await
        .unwrap();
    watch.after("order_mail_rules").await;
    save_mail_rule(
        state(),
        id(),
        Some("r-1".into()),
        "Neu".into(),
        definition(),
    )
    .await
    .unwrap();
    watch.after("save_mail_rule").await;
    delete_mail_rule(state(), id(), "r-1".into()).await.unwrap();
    watch.after("delete_mail_rule").await;
    decline_rule_suggestion(state(), id(), "jana@example.org".into())
        .await
        .unwrap();
    watch.after("decline_rule_suggestion").await;
    remove_attachment(state(), id(), "d-1".into(), "an-1".into())
        .await
        .unwrap();
    watch.after("remove_attachment").await;
    discard_outbox_item(state(), id(), "o-1".into())
        .await
        .unwrap();
    watch.after("discard_outbox_item").await;

    // Ein unbekanntes Konto fällt nicht auf ein anderes zurück.
    let unknown = folder_messages(state(), "fremd".into(), "inbox".into(), 10).await;
    assert_eq!(unknown.unwrap_err().kind, ErrorKind::SignedOut);

    // Abmelden trifft ein Konto; das andere bleibt samt Reihenfolge.
    let status = auth_status(state()).await.unwrap();
    let ids: Vec<_> = status.accounts.iter().map(|a| &a.id).collect();
    assert_eq!(ids, [&a, &b]);
    sign_out(state(), id()).await.unwrap();
    watch.after("sign_out").await;
    assert!(watch.a.values().all(Vec::is_empty), "{:?}", watch.a);
    assert_eq!(keyring().load(&a).unwrap(), None);
    assert!(keyring().load(&b).unwrap().is_some());
    let status = auth_status(state()).await.unwrap();
    let ids: Vec<_> = status.accounts.iter().map(|a| &a.id).collect();
    assert_eq!(ids, [&b]);
    let gone = outbox_items(state(), id()).await.unwrap_err();
    assert_eq!(gone.kind, ErrorKind::SignedOut);
    // Ein zweites Mal ist folgenlos.
    sign_out(state(), id()).await.unwrap();
    pair.close().await;
}

/// Ein Postfach mit einem Ordner und einer Mail; beide Konten haben dieselben IDs.
fn mailbox(account: &str, request: &Request) -> ResponseTemplate {
    let path = request.url.path();
    let base = request.url.origin().ascii_serialization();
    let page = |value: serde_json::Value| {
        ResponseTemplate::new(200).set_body_json(json!({
            "value": value,
            "@odata.deltaLink": format!("{base}{path}?$deltatoken=1"),
        }))
    };
    match (request.method.as_str(), path) {
        ("GET", "/v1.0/me/mailFolders/delta") => {
            page(json!([{ "id": "inbox", "displayName": "Posteingang" }]))
        }
        ("GET", "/v1.0/me/mailFolders/inbox/messages/delta") => page(json!([{
            "id": "m-9",
            "parentFolderId": "inbox",
            "subject": format!("Neu bei {account}"),
            "receivedDateTime": "2026-12-22T08:00:00Z",
        }])),
        ("GET", "/v1.0/me/mailFolders/inbox") => {
            ResponseTemplate::new(200).set_body_json(json!({ "id": "inbox" }))
        }
        ("GET", "/v1.0/me/messages") => {
            ResponseTemplate::new(200).set_body_json(json!({ "value": [] }))
        }
        ("POST", "/v1.0/me/messages") => {
            ResponseTemplate::new(201).set_body_json(json!({ "id": "beim-anbieter" }))
        }
        ("PATCH", _) => ResponseTemplate::new(200).set_body_json(json!({ "id": "x" })),
        ("POST", p) if p.ends_with("/send") => ResponseTemplate::new(202),
        _ => ResponseTemplate::new(404),
    }
}

/// Anfragen an Graph mit dem Token dieses Kontos.
async fn requests_of(server: &MockServer, account_id: &str) -> Vec<String> {
    let token = format!("Bearer at-{account_id}");
    let requests = server.received_requests().await.unwrap();
    requests
        .iter()
        .filter(|r| {
            r.headers
                .get("authorization")
                .is_some_and(|h| h.to_str().unwrap() == token)
        })
        .map(|r| format!("{} {}", r.method, r.url.path()))
        .collect()
}

#[tokio::test]
async fn background_work_uses_the_token_of_its_account() {
    let pair = Pair::new("abruf", mailbox).await;
    let mut watch = Watch::new(&pair).await;
    let a = pair.account(&pair.a);

    a.sync_mail_now().await.unwrap();
    watch.after("Abruf").await;
    let mails = db::list_messages(&pair.state.db, &pair.a, "inbox", 10)
        .await
        .unwrap();
    assert_eq!(
        mails[0].subject.as_deref(),
        Some(format!("Neu bei {}", pair.a).as_str())
    );

    let report = a.process_outbox_now().await.unwrap();
    assert_eq!(report.sent, 1);
    watch.after("Senden").await;

    let mail = db::get_message(&pair.state.db, &pair.a, "m-9").await;
    let mail = [mail.unwrap().unwrap()];
    mail_ops::queue_action(&pair.state.db, &pair.a, &mail, &MailAction::Flag, || {
        "op-1".into()
    })
    .await
    .unwrap();
    assert!(a.process_pending_now().await.unwrap().mail_changed);
    watch.after("Kennzeichnen").await;

    let requests = requests_of(&pair.server, &pair.a).await;
    assert!(requests.contains(&"PATCH /v1.0/me/messages/m-9".to_owned()));
    assert_eq!(
        requests_of(&pair.server, &pair.b).await,
        Vec::<String>::new()
    );
    pair.close().await;
}

#[tokio::test]
async fn expired_sign_in_of_one_account_does_not_stop_the_other() {
    let pair = Pair::new("abgelaufen", mailbox).await;
    keyring().save(&pair.a, "rt-abgelaufen").unwrap();
    let (a, b) = (pair.account(&pair.a), pair.account(&pair.b));
    let (failed, synced) = tokio::join!(a.sync_mail_now(), b.sync_mail_now());
    assert_eq!(failed.err().unwrap().kind, ErrorKind::ReauthRequired);
    assert!(synced.unwrap().summary.messages_changed > 0);
    pair.close().await;
}

#[tokio::test]
async fn signing_out_stops_only_the_syncs_of_that_account() {
    // Beide Postfächer lassen sich Zeit; `b` muss trotzdem fertig werden.
    let pair = Pair::new("abmelden", |account, request| {
        let delay = if account.ends_with("-a") { 60_000 } else { 200 };
        mailbox(account, request).set_delay(Duration::from_millis(delay))
    })
    .await;
    let (a, b) = (pair.account(&pair.a), pair.account(&pair.b));
    let sync = |account: Arc<AccountState>| {
        tokio::spawn(async move { account.sync_mail_now().await.map(|s| s.summary) })
    };
    let (of_a, of_b) = (sync(a.clone()), sync(b.clone()));
    while a.sync_lock.try_lock().is_ok() || b.sync_lock.try_lock().is_ok() {
        tokio::task::yield_now().await;
    }

    tokio::time::timeout(Duration::from_secs(10), pair.state.dismiss(&pair.a))
        .await
        .expect("Abmelden wartet auf den Abgleich")
        .unwrap();
    assert_eq!(of_a.await.unwrap().unwrap_err().kind, ErrorKind::SignedOut);
    assert!(of_b.await.unwrap().unwrap().messages_changed > 0);
    // Wer das Konto noch in der Hand hat, kommt damit nicht mehr an Graph.
    assert_eq!(a.graph().err().unwrap().kind, ErrorKind::SignedOut);
    assert!(b.graph().is_ok());
    pair.close().await;
}

#[tokio::test]
async fn signing_in_again_keeps_locks_and_another_account_replaces_the_data() {
    let pair = Pair::new("anmelden", no_graph).await;
    let state = &pair.state;
    let sign_in = |id: &str, tenant: &str| {
        let mut config = config(&pair.server);
        config.tenant = tenant.into();
        let account = Account {
            id: id.into(),
            email: "neu@example.org".into(),
            display_name: None,
        };
        let session = Session::restore(config, http_client(), keyring(), id.into());
        async move { state.admit(&account, session).await.unwrap() }
    };
    // Noch bleibt nach einer Anmeldung genau ein Konto (Phase 1).
    let before = pair.account(&pair.b);
    assert!(sign_in(&pair.b, "example.org").await.is_none());
    assert!(Arc::ptr_eq(&before, &pair.account(&pair.b)));
    assert_eq!(before.session().unwrap().config().tenant, "example.org");
    assert!(state.account(&pair.a).is_err());
    let stored = db::list_accounts(&state.db).await.unwrap();
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].account.email, "neu@example.org");
    assert!(!snapshot(&state.db, &pair.b).await["message"].is_empty());

    let added = sign_in("anmelden-c", "common").await.unwrap();
    assert_eq!(added.id(), "anmelden-c");
    assert!(before.session().is_err());
    assert!(snapshot(&state.db, &pair.b).await["message"].is_empty());
    pair.close().await;
}

#[tokio::test]
async fn restart_uses_the_registration_an_account_signed_in_with() {
    let pair = Pair::new("neustart", no_graph).await;
    let db = &pair.state.db;
    // Beim ersten Start nach dem Update kam die geltende Einrichtung dazu.
    for stored in db::list_accounts(db).await.unwrap() {
        assert_eq!(stored.registration.unwrap().client_id, CLIENT_ID);
    }
    let own = auth::Registration {
        client_id: "11111111-2222-3333-4444-555555555555".into(),
        tenant: "example.org".into(),
    };
    db::set_registration(db, &pair.b, &own).await.unwrap();

    let restarted = app_state(&pair.server, db.clone()).await;
    let registration = |id: &str| {
        let session = restarted.account(id).unwrap().session().unwrap();
        session.config().registration()
    };
    assert_eq!(registration(&pair.a).client_id, CLIENT_ID);
    assert_eq!(registration(&pair.b), own);
    pair.close().await;
}

#[test]
fn events_name_their_account() {
    let bare = AccountEvent {
        account_id: "user-1",
        content: (),
    };
    assert_eq!(text_of(&bare), r#"{"accountId":"user-1"}"#);
    let failed = AccountEvent {
        account_id: "user-1",
        content: CommandError::new(ErrorKind::Network, "weg"),
    };
    assert_eq!(
        serde_json::to_value(failed).unwrap(),
        json!({ "accountId": "user-1", "kind": "network", "message": "weg" })
    );
}
