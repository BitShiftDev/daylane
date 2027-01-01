//! Geteilte Postfächer: Alles läuft über die Anmeldung ihres Kontos, aber nur
//! im genannten Postfach, und von selbst ändert sich dort nichts.

use std::sync::Arc;

use serde_json::json;
use tauri::Manager;
use tauri::test::MockRuntime;
use wiremock::{Request, ResponseTemplate};

use super::accounts_tests::{
    Pair, admit, app_state, config, keyring, requests_of, snapshot, text_of,
};
use super::*;
use crate::auth::SecretStore;
use crate::db::MailboxOptions;
use crate::model::MailAction;
use crate::rules::{Condition, Definition, RuleAction, TextMatch};
use crate::sync::mail_ops;

const ADDRESS: &str = "info@example.org";

/// Das geteilte Postfach. `denied@…` gibt es, aber ohne Zugriff.
fn shared(_: &str, request: &Request) -> ResponseTemplate {
    let base = format!("http://{}", request.headers["host"].to_str().unwrap());
    let path = request.url.path();
    let page = |value: serde_json::Value| {
        ResponseTemplate::new(200).set_body_json(json!({
            "value": value,
            "@odata.deltaLink": format!("{base}{path}?$deltatoken=1"),
        }))
    };
    let mail = |id: &str, at: &str| {
        json!({
            "id": id,
            "parentFolderId": "inbox",
            "subject": "Rechnung",
            "isRead": false,
            "receivedDateTime": at,
        })
    };
    if path.contains("/users/denied@") {
        return ResponseTemplate::new(403)
            .set_body_json(json!({ "error": { "code": "ErrorAccessDenied" } }));
    }
    let Some(rest) = path.strip_prefix("/v1.0/users/info@example.org/") else {
        return ResponseTemplate::new(404);
    };
    match (request.method.as_str(), rest) {
        ("GET", "mailFolders/delta") => page(json!([
            { "id": "inbox", "displayName": "Posteingang" },
            { "id": "projekt", "displayName": "Projekt" },
        ])),
        ("GET", "mailFolders/inbox") => {
            ResponseTemplate::new(200).set_body_json(json!({ "id": "inbox" }))
        }
        ("GET", "mailFolders/inbox/messages/delta") => {
            // Beim zweiten Abruf kommt eine weitere Mail dazu.
            let again = request.url.query().unwrap_or_default().contains("token");
            page(if again {
                json!([mail("neu-2", "2026-12-22T09:00:00Z")])
            } else {
                json!([mail("neu-1", "2026-12-22T08:00:00Z")])
            })
        }
        ("GET", "messages") => ResponseTemplate::new(200).set_body_json(json!({ "value": [] })),
        ("POST", "messages") => {
            ResponseTemplate::new(201).set_body_json(json!({ "id": "beim-anbieter" }))
        }
        ("PATCH", _) => ResponseTemplate::new(200).set_body_json(json!({ "id": "x" })),
        ("POST", p) if p.ends_with("/send") => ResponseTemplate::new(202),
        _ => ResponseTemplate::new(404),
    }
}

async fn add(pair: &Pair) -> Arc<AccountState> {
    pair.state.add_mailbox(&pair.a, ADDRESS).await.unwrap()
}

fn rules_on() -> MailboxOptions {
    MailboxOptions {
        rules: true,
        ..MailboxOptions::default()
    }
}

fn new_mail() -> DraftContent {
    DraftContent {
        subject: "Angebot".into(),
        to: vec![Recipient {
            name: None,
            address: Some("jana@example.org".into()),
        }],
        cc: vec![],
        bcc: vec![],
        body_html: "<p>Hallo</p>".into(),
    }
}

#[tokio::test]
async fn reads_and_sends_with_the_sign_in_of_its_account() {
    let pair = Pair::new("geteilt", shared).await;
    let db = &pair.state.db;
    let before = (snapshot(db, &pair.a).await, snapshot(db, &pair.b).await);
    let mailbox = add(&pair).await;
    assert_eq!(mailbox.person_id(), pair.a);
    assert!(!mailbox.id().contains("info"), "{}", mailbox.id());

    mailbox.sync_mail_now().await.unwrap();
    let mail = db::get_message(db, mailbox.id(), "neu-1").await.unwrap();
    assert_eq!(mail.unwrap().is_read, Some(false));

    let kind = ComposeKind::New;
    db::insert_outbox(db, mailbox.id(), "o-9", kind, None, &new_mail(), None)
        .await
        .unwrap();
    assert_eq!(mailbox.process_outbox_now().await.unwrap().sent, 1);
    let sent = pair.server.received_requests().await.unwrap();
    let draft = sent
        .iter()
        .find(|r| r.method == "PATCH" || r.method == "POST" && r.url.path().ends_with("/messages"))
        .unwrap();
    assert!(draft.url.path().contains("/users/info@example.org/"));

    let requests = requests_of(&pair.server, &pair.a).await;
    assert!(
        requests
            .iter()
            .all(|r| r.contains("/users/info@example.org/")),
        "{requests:?}"
    );
    assert!(requests_of(&pair.server, &pair.b).await.is_empty());
    let after = (snapshot(db, &pair.a).await, snapshot(db, &pair.b).await);
    assert_eq!(after, before);
    pair.close().await;
}

#[tokio::test]
async fn needs_consent_access_and_a_sensible_address() {
    let pair = Pair::new("hinzufuegen", shared).await;
    let state = &pair.state;
    let refused = async |owner: &str, address: &str| {
        let result = state.add_mailbox(owner, address).await;
        result.err().unwrap().kind
    };
    assert_eq!(refused(&pair.a, "info").await, ErrorKind::Invalid);
    let own = format!("{}@EXAMPLE.org", pair.a);
    assert_eq!(refused(&pair.a, &own).await, ErrorKind::Invalid);
    let denied = refused(&pair.a, "denied@example.org").await;
    assert_eq!(denied, ErrorKind::NoAccess);
    assert_eq!(
        refused(&pair.a, "unbekannt@example.org").await,
        ErrorKind::NoAccess
    );
    keyring().save(&pair.b, "rt-ohne-zustimmung").unwrap();
    assert_eq!(refused(&pair.b, ADDRESS).await, ErrorKind::ConsentRequired);
    assert_eq!(state.accounts.all().len(), 2);

    let mailbox = state.add_mailbox(&pair.a, " Info@Example.org ").await;
    let mailbox = mailbox.unwrap();
    assert_eq!(refused(&pair.a, ADDRESS).await, ErrorKind::Invalid);
    assert_eq!(refused(mailbox.id(), ADDRESS).await, ErrorKind::Invalid);

    // Private Konten kennen keine geteilten Postfächer.
    let private = "00034001b7c2d9e1";
    let account = admit(state, private, config(&pair.server)).await;
    let capabilities = account.unwrap().capabilities();
    assert!(capabilities.calendar && !capabilities.shared_mailboxes);
    assert_eq!(refused(private, ADDRESS).await, ErrorKind::Invalid);
    pair.close().await;
}

#[tokio::test]
async fn changes_nothing_by_itself_until_switched_on() {
    let pair = Pair::new("von-selbst", shared).await;
    let db = &pair.state.db;
    let mailbox = add(&pair).await;
    let id = mailbox.id();
    assert!(!mailbox.notifies());
    mailbox.sync_mail_now().await.unwrap();
    let rule = Definition {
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
    };
    db::insert_mail_rule(db, id, "r-1", "Rechnungen", &rule)
        .await
        .unwrap();
    assert_eq!(mailbox.sync_mail_now().await.unwrap().sorted, 0);

    // Eingeschaltet gelten Regeln erst für das, was danach kommt.
    pair.state.change_mailbox(id, rules_on()).await.unwrap();
    assert!(mailbox.applies_rules() && !mailbox.notifies());
    assert_eq!(mailbox.sync_mail_now().await.unwrap().sorted, 0);
    let late = Message {
        id: "neu-3".into(),
        folder_id: "inbox".into(),
        subject: Some("Rechnung".into()),
        received_at: Some("2026-12-22T10:00:00Z".into()),
        ..Message::default()
    };
    let mut conn = db.acquire().await.unwrap();
    db::upsert_message(&mut conn, id, &late).await.unwrap();
    db::mark_for_rules(&mut conn, id, "neu-3").await.unwrap();
    drop(conn);
    assert_eq!(mailbox.sync_mail_now().await.unwrap().sorted, 1);
    for (mail, folder) in [("neu-1", "inbox"), ("neu-2", "inbox"), ("neu-3", "projekt")] {
        let mail = db::get_message(db, id, mail).await.unwrap().unwrap();
        assert_eq!(mail.folder_id, folder, "{}", mail.id);
    }

    // Das eigene Postfach kennt diese Schalter nicht.
    let error = pair.state.change_mailbox(&pair.a, rules_on()).await;
    assert_eq!(error.unwrap_err().kind, ErrorKind::Invalid);
    let restarted = app_state(&pair.server, db.clone()).await;
    assert!(restarted.account(id).unwrap().applies_rules());
    pair.close().await;
}

/// Entzieht jemand den Zugriff, meldet Graph auch vorhandene Mails als
/// „nicht gefunden“. Sie bleiben, und eigene Änderungen warten.
#[tokio::test]
async fn losing_access_loses_no_mail() {
    let open = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let seen = open.clone();
    let pair = Pair::new("entzogen", move |account, request| {
        if seen.load(std::sync::atomic::Ordering::Relaxed) {
            shared(account, request)
        } else {
            ResponseTemplate::new(404)
                .set_body_json(json!({ "error": { "code": "ErrorItemNotFound" } }))
        }
    })
    .await;
    let db = &pair.state.db;
    let mailbox = add(&pair).await;
    mailbox.sync_mail_now().await.unwrap();
    let mail = db::get_message(db, mailbox.id(), "neu-1").await.unwrap();
    let mail = [mail.unwrap()];
    mail_ops::queue_action(db, mailbox.id(), &mail, &MailAction::MarkRead, || {
        "op-1".into()
    })
    .await
    .unwrap();

    open.store(false, std::sync::atomic::Ordering::Relaxed);
    mailbox.process_pending_now().await.unwrap();
    let waiting = db::list_pending_ops(db, mailbox.id()).await.unwrap();
    assert_eq!(waiting.len(), 1);
    let error = mailbox.sync_mail_now().await.err().unwrap();
    assert_eq!(error.kind, ErrorKind::NoAccess);
    let mail = db::get_message(db, mailbox.id(), "neu-1").await.unwrap();
    assert!(mail.is_some());
    pair.close().await;
}

#[tokio::test]
async fn goes_with_its_account_but_not_the_other_way_round() {
    let pair = Pair::new("mitgehen", shared).await;
    let state = &pair.state;
    let first = add(&pair).await;
    let of_b = state.add_mailbox(&pair.b, ADDRESS).await.unwrap();
    assert_ne!(first.id(), of_b.id());

    // Eine neue Anmeldung des Kontos gilt auch für sein Postfach.
    let own = config(&pair.server)
        .with_own_registration("11111111-2222-3333-4444-555555555555", None)
        .unwrap();
    admit(state, &pair.a, own).await;
    assert!(first.registration().unwrap().own);
    assert!(!of_b.registration().unwrap().own);

    // Entfernt jemand nur das Postfach, bleibt das Konto angemeldet.
    state.dismiss(first.id()).await.unwrap();
    assert!(first.client().is_err());
    assert!(keyring().load(&pair.a).unwrap().is_some());
    assert!(pair.account(&pair.a).client().is_ok());
    let again = add(&pair).await;
    assert_eq!(again.id(), first.id(), "wieder dasselbe Postfach");

    state.dismiss(&pair.a).await.unwrap();
    assert_eq!(again.client().err().unwrap().kind, ErrorKind::SignedOut);
    let left: Vec<_> = state
        .accounts
        .all()
        .iter()
        .map(|a| a.id().to_owned())
        .collect();
    assert_eq!(left, [pair.b.as_str(), of_b.id()]);
    let rows = snapshot(&state.db, again.id()).await;
    assert!(rows.values().all(Vec::is_empty));

    let restarted = app_state(&pair.server, state.db.clone()).await;
    assert_eq!(restarted.account(of_b.id()).unwrap().person_id(), pair.b);
    pair.close().await;
}

/// Kalender und Kontakte sind die des Kontos; am Postfach gibt es sie nicht.
#[tokio::test]
async fn people_come_from_the_account() {
    let mut pair = Pair::new("menschen", shared).await;
    let mailbox = add(&pair).await.id().to_owned();
    let app: tauri::App<MockRuntime> = tauri::test::mock_app();
    let spare = app_state(&pair.server, pair.state.db.clone()).await;
    app.manage(std::mem::replace(&mut pair.state, spare));
    let state = || app.state::<AppState>();

    let error = calendars(state(), mailbox.clone()).await.err().unwrap();
    assert_eq!(error.kind, ErrorKind::Invalid);
    let error = contacts(state(), mailbox.clone(), None, None)
        .await
        .err()
        .unwrap();
    assert_eq!(error.kind, ErrorKind::Invalid);
    sqlx::query("UPDATE contact SET email_addresses = ? WHERE account_id = ?")
        .bind(r#"[{"name":"Jana","address":"jana@example.org"}]"#)
        .bind(&pair.a)
        .execute(&pair.state.db)
        .await
        .unwrap();
    let found = suggest_recipients(state(), mailbox.clone(), "jana".into(), None)
        .await
        .unwrap();
    assert!(text_of(&found).contains("jana@example.org"));

    let status = serde_json::to_value(auth_status(state()).await.unwrap()).unwrap();
    let accounts = &status["accounts"];
    assert_eq!(
        accounts[0]["capabilities"],
        json!({ "calendar": true, "contacts": true, "categories": true,
            "sharedMailboxes": true, "autoReply": true, "changesMail": true,
            "changesFolders": true, "rules": true, "sends": true, "deletesForever": true,
            "labels": false })
    );
    assert_eq!(accounts[0]["mailbox"], json!(null));
    assert_eq!(accounts[2]["email"], ADDRESS);
    assert_eq!(
        accounts[2]["capabilities"],
        json!({ "calendar": false, "contacts": false, "categories": true,
            "sharedMailboxes": false, "autoReply": false, "changesMail": true,
            "changesFolders": true, "rules": true, "sends": true, "deletesForever": true,
            "labels": false })
    );
    assert_eq!(
        accounts[2]["mailbox"],
        json!({ "ownerId": pair.a, "notify": false, "markRead": false, "rules": false,
            "joint": false })
    );
    pair.close().await;
}
