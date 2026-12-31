//! Texte und Anhänge von Gmail, von der Anfrage bis zur Datenbank. Gmail ist nachgebaut
//! (`google::test_server`), die Mails sind erfunden.

use serde_json::{Value, json};
use tauri::Manager;
use tauri::test::MockRuntime;
use wiremock::ResponseTemplate;

use super::accounts_tests::{app_state, snapshot};
use super::gmail_tests::ids;
use super::google_tests::Setup;
use super::*;
use crate::google::test_server::{file, multipart, part, refusal, with_header};
use crate::provider::MailProvider;
use crate::sync::{self, SyncError};

const LOGO: &[u8] = b"\x89PNG";

/// HTML mit einem Bild, dazu zwei Dateien mit demselben Namen und eine Mail.
fn full_mail() -> Value {
    let logo = file("0.1", "image/png; name=logo.png", LOGO);
    let related = multipart(
        "0",
        "related",
        &[
            part(
                "0.0",
                "text/html; charset=utf-8",
                "<p>Grüße</p><img src=\"cid:logo@x\">".as_bytes(),
            ),
            with_header(logo, "Content-ID", "<logo@x>"),
        ],
    );
    let plan = |id, content: &[u8]| {
        let file = file(id, "application/pdf", content);
        with_header(
            file,
            "Content-Disposition",
            "attachment; filename=\"Übersicht.pdf\"",
        )
    };
    let mail = file("3", "message/rfc822", b"Subject: Innen\r\n\r\nInnen");
    let parts = [related, plan("1", b"eins"), plan("2", b"zwei"), mail];
    multipart("", "mixed", &parts)
}

impl Setup {
    async fn has_attachments(&self, id: &str) -> Option<bool> {
        let mail = db::get_message(self.db(), &self.id, id).await.unwrap();
        mail.unwrap().has_attachments
    }

    async fn text(&self, account: &AccountState, id: &str) -> Result<Option<String>, SyncError> {
        let client = account.client().unwrap();
        let body = sync::message_body(self.db(), &client, &self.id, id).await?;
        Ok(body.map(|body| body.content))
    }
}

#[tokio::test]
async fn opening_a_mail_asks_for_it_only_once() {
    let mut setup = Setup::new("gmail-oeffnen").await;
    let gmail = setup.gmail.clone();
    gmail.add("m-1", &["INBOX", "UNREAD"]);
    gmail.fill_in("m-1", full_mail());
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();
    assert_eq!(setup.has_attachments("m-1").await, Some(false));
    gmail.take_requests();

    let app: tauri::App<MockRuntime> = tauri::test::mock_app();
    let spare = app_state(&setup.pair.server, setup.db().clone()).await;
    let db = setup.db().clone();
    app.manage(std::mem::replace(&mut setup.pair.state, spare));
    let state = || app.state::<AppState>();
    let of = |id: &str| (setup.id.clone(), id.to_owned());
    // Die Oberfläche fragt alles zugleich.
    let ((a, m), (b, n), (c, o)) = (of("m-1"), of("m-1"), of("m-1"));
    let (detail, files, images) = tokio::join!(
        message_detail(state(), a, m),
        attachments::message_attachments(state(), b, n),
        attachments::message_inline_images(state(), c, o),
    );
    assert_eq!(
        detail.unwrap().body.content,
        "<p>Grüße</p><img src=\"cid:logo@x\">"
    );
    let files = files.unwrap();
    let shown: Vec<_> = files.iter().map(|f| (&f.id[..], &f.name[..])).collect();
    assert_eq!(
        shown,
        [
            ("1", "Übersicht.pdf"),
            ("2", "Übersicht.pdf"),
            ("3", "Anhang")
        ]
    );
    assert_eq!(
        serde_json::to_value(images.unwrap()).unwrap(),
        json!([{ "contentId": "logo@x", "url": "data:image/png;base64,iVBORw==" }])
    );
    let requests = gmail.take_requests();
    assert_eq!(requests.len(), 2, "{requests:?}");
    assert_eq!(requests[0], "messages/m-1");
    assert!(requests[1].starts_with("messages/m-1/attachments/"));
    assert_eq!(gmail.take_whole(), ["m-1"]);
    // Der Aufbau weiß es besser als die Suche. Gelesen ist sie dadurch nicht.
    let mail = db::get_message(&db, &setup.id, "m-1").await.unwrap();
    let mail = mail.unwrap();
    assert_eq!(
        (mail.has_attachments, mail.is_read),
        (Some(true), Some(false))
    );
    setup.pair.close().await;
}

#[tokio::test]
async fn attachments_can_be_saved_although_their_ids_change() {
    let setup = Setup::new("gmail-anhang").await;
    let gmail = &setup.gmail;
    gmail.fill("m", 3, &["INBOX"]);
    gmail.fill_in("m-1", full_mail());
    let only = file("", "application/pdf; name=Plan.pdf", b"%PDF");
    gmail.fill_in("m-2", only);
    // Gmail nennt keinen Inhalt; dann schneidet Daylane ihn aus der ganzen Mail.
    let bare = json!({ "partId": "1", "mimeType": "message/rfc822", "headers": [],
        "body": { "size": 0 } });
    let text = part("0", "text/plain", b"Hallo");
    gmail.fill_in("m-3", multipart("", "mixed", &[text, bare]));
    gmail.set_raw(
        "m-3",
        b"Content-Type: multipart/mixed; boundary=a\r\n\r\n--a\r\n\r\nHallo\r\n--a\r\n\
          Content-Type: message/rfc822\r\n\r\nSubject: Innen\r\n\r\nInnen\r\n--a--\r\n",
    );
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();
    let client = account.client().unwrap();
    let content = async |id: &str, part: &str| client.attachment_content(id, part).await.unwrap();

    assert_eq!(content("m-1", "1").await.unwrap(), b"eins");
    // Die gemerkte `attachmentId` gilt nicht mehr.
    gmail.mailbox().attachments.clear();
    assert_eq!(content("m-1", "2").await.unwrap(), b"zwei");
    let mail = content("m-1", "3").await.unwrap();
    assert_eq!(mail, b"Subject: Innen\r\n\r\nInnen");
    assert_eq!(content("m-1", "9").await, None);
    assert_eq!(content("m-1", "0").await, None, "kein einzelner Teil");

    assert_eq!(content("m-2", "").await.unwrap(), b"%PDF");
    let mail = content("m-3", "1").await.unwrap();
    assert_eq!(mail, b"Subject: Innen\r\n\r\nInnen");
    assert_eq!(content("fehlt", "1").await, None);
    setup.pair.close().await;
}

#[tokio::test]
async fn long_text_comes_with_a_second_request() {
    let setup = Setup::new("gmail-langer-text").await;
    let gmail = &setup.gmail;
    gmail.fill("m", 2, &["INBOX"]);
    let long = "Grüße ".repeat(10_000);
    let own = file("0", "text/plain; charset=utf-8", long.as_bytes());
    let html = part("1", "text/html; charset=utf-8", b"<hr>");
    gmail.fill_in("m-1", multipart("", "mixed", &[own.clone(), html]));
    gmail.fill_in("m-2", own);
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();
    let text = setup.text(&account, "m-1").await.unwrap().unwrap();
    assert!(text.contains(&long) && text.ends_with("<hr>"));

    // Den Inhalt gibt es nicht, die Mail aber schon. Sie darf nicht verschwinden.
    gmail.mailbox().refuse = Some(Box::new(|path| {
        path.contains("/attachments/")
            .then(|| refusal(404, "notFound"))
    }));
    let error = setup.text(&account, "m-2").await.unwrap_err();
    assert!(matches!(
        error,
        SyncError::Provider(ProviderError::InvalidResponse(_))
    ));
    assert_eq!(setup.mails("INBOX").await, ["m-2", "m-1"]);
    setup.pair.close().await;
}

/// Nur wenn Gmail die Mail nicht kennt, verschwindet sie auch hier.
#[tokio::test]
async fn mail_stays_unless_gmail_no_longer_knows_it() {
    let mut setup = Setup::new("gmail-bleibt").await;
    let gmail = setup.gmail.clone();
    gmail.fill("m", 3, &["INBOX", "UNREAD"]);
    gmail.add("entwurf", &["DRAFT"]);
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();
    account.sync_folder_locked("DRAFT").await.unwrap();
    let before = snapshot(setup.db(), &setup.id).await;

    let answers = [
        refusal(403, "insufficientPermissions"),
        refusal(500, "backendError"),
        refusal(503, "backendError"),
        refusal(400, "invalidArgument"),
        ResponseTemplate::new(200).set_body_string("kaputt"),
        ResponseTemplate::new(200).set_body_json(json!({ "payload": {
            "mimeType": "text/plain", "body": { "size": 3, "data": "!!!" } } })),
    ];
    for answer in answers {
        let response = answer.clone();
        gmail.mailbox().refuse = Some(Box::new(move |_| Some(response.clone())));
        account.prefetch_bodies().await;
        assert!(setup.text(&account, "m-1").await.is_err(), "{answer:?}");
    }
    // Gedrosselt; die Pause nennt Gmail selbst.
    let slow = || refusal(429, "rateLimitExceeded").insert_header("retry-after", "3600");
    gmail.mailbox().refuse = Some(Box::new(move |_| Some(slow())));
    let client = account.client().unwrap();
    let error = client.message_body("entwurf").await.unwrap_err();
    assert!(matches!(error, ProviderError::Throttled { .. }));
    assert_eq!(snapshot(setup.db(), &setup.id).await, before);

    gmail.mailbox().refuse = None;
    let account = setup.after_restart().await;
    gmail.delete("m-1");
    assert_eq!(setup.text(&account, "m-1").await.unwrap(), None);
    assert_eq!(setup.mails("INBOX").await, ["m-3", "m-2"]);

    // Entwürfe lassen sich lesen, aber noch nicht weiterschreiben.
    assert_eq!(
        setup.text(&account, "entwurf").await.unwrap().unwrap(),
        "Text von entwurf"
    );
    let app: tauri::App<MockRuntime> = tauri::test::mock_app();
    let spare = app_state(&setup.pair.server, setup.db().clone()).await;
    app.manage(std::mem::replace(&mut setup.pair.state, spare));
    let (account_id, id) = (setup.id.clone(), "entwurf".to_owned());
    let adopted = drafts::adopt_draft(app.state::<AppState>(), account_id, id).await;
    assert!(adopted.is_err());
    setup.pair.close().await;
}

#[tokio::test]
async fn a_few_new_mails_come_with_their_text_and_the_true_paper_clip() {
    let setup = Setup::new("gmail-ganz").await;
    let gmail = &setup.gmail;
    gmail.add("m-1", &["INBOX"]);
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();
    account.prefetch_bodies().await;
    gmail.take_requests();
    gmail.take_whole();

    // Die Suche nach `has:attachment` fände diese nicht.
    gmail.add("anhang", &["INBOX", "UNREAD"]);
    gmail.fill_in("anhang", full_mail());
    gmail.add("ohne", &["INBOX", "UNREAD"]);
    gmail.add("lang", &["INBOX", "UNREAD"]);
    let long = file("", "text/plain; charset=utf-8", "Grüße".as_bytes());
    gmail.fill_in("lang", long);
    // Tiefer verschachtelt, als sich lesen lässt.
    gmail.add("tief", &["INBOX", "UNREAD"]);
    let deep = (0..100).fold(part("0", "text/plain", b"Hallo"), |inner, _| {
        multipart("0", "mixed", &[inner])
    });
    gmail.fill_in("tief", deep);
    let sync = account.sync_mail_now().await.unwrap();
    let new = sync.new_in_inbox.unwrap().1;
    assert_eq!(new, ["tief", "lang", "ohne", "anhang"]);
    assert!(!sync.is_partial);
    let requests = gmail.take_requests();
    assert!(
        !requests.iter().any(|r| r.starts_with("messages?")),
        "{requests:?}"
    );
    for (id, expected) in [("anhang", true), ("ohne", false), ("tief", false)] {
        assert_eq!(setup.has_attachments(id).await, Some(expected), "{id}");
    }
    // Vorab fehlt nur noch der Text, der hinter einer `attachmentId` steht.
    account.prefetch_bodies().await;
    let mut whole = gmail.take_whole();
    whole.retain(|id| !new.contains(id) || id == "lang");
    assert_eq!(whole, ["lang", "lang"]);
    assert_eq!(setup.count("message_body").await, 4);
    let text = setup.text(&account, "ohne").await.unwrap();
    assert_eq!(text.as_deref(), Some("Text von ohne"));
    setup.pair.close().await;
}

/// Kommen bei jedem Abruf einige dazu, ohne dass sie sich holen lassen, werden es zusammen
/// viele. Ein Abschnitt kostet trotzdem nicht mehr als sonst.
#[tokio::test]
async fn whole_mails_do_not_use_up_the_limit() {
    let setup = Setup::new("gmail-ganz-viele").await;
    let gmail = &setup.gmail;
    gmail.add("m-1", &["INBOX"]);
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();
    gmail.mailbox().refuse = Some(Box::new(|path| {
        path.starts_with("messages/")
            .then(|| refusal(503, "backendError"))
    }));
    gmail.fill("a", 16, &["INBOX"]);
    assert!(account.sync_mail_now().await.is_err());
    gmail.fill("b", 14, &["INBOX"]);
    assert!(account.sync_mail_now().await.is_err());
    gmail.mailbox().refuse = None;
    gmail.take_whole();

    let sync = account.sync_mail_now().await.unwrap();
    assert!(sync.is_partial);
    assert_eq!(gmail.take_whole().len(), 16);
    assert_eq!(setup.load_older(&account).await.len(), 14);
    assert_eq!(setup.mails("INBOX").await.len(), 31);
    setup.pair.close().await;
}

#[tokio::test]
async fn older_texts_come_once_the_list_is_complete() {
    let setup = Setup::new("gmail-vorab").await;
    let gmail = &setup.gmail;
    gmail.fill("m", 85, &["INBOX"]);
    let account = setup.added().await;
    assert!(account.sync_mail_now().await.unwrap().is_partial);
    let ahead = async |account: &AccountState| {
        account.prefetch_bodies().await;
        gmail.take_whole()
    };
    assert_eq!(ahead(&account).await, ids("m", 85, 36));
    assert!(ahead(&account).await.is_empty());

    // Mit jedem Neustart ist das Limit wieder frei; sonst wartete der Test eine Minute.
    let account = setup.after_restart().await;
    assert!(setup.load_older(&account).await.is_empty());
    let account = setup.after_restart().await;
    // Auch ein Vergleich geht vor.
    let mut tx = setup.db().begin().await.unwrap();
    db::set_partial_delta_link(&mut tx, &setup.id, "gmail_comparison", "")
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert!(ahead(&account).await.is_empty());
    db::finish_comparison(setup.db(), &setup.id).await.unwrap();
    assert_eq!(ahead(&account).await, ids("m", 35, 1));
    assert!(ahead(&account).await.is_empty());
    setup.pair.close().await;
}

/// Von 6.000 Einheiten in der Minute bleiben 1.200 frei: Nach 80 Mails zu 60 ist Schluss.
#[tokio::test]
async fn older_texts_leave_room_for_clicks_and_end_with_the_sign_out() {
    let setup = Setup::new("gmail-vorab-reserve").await;
    let gmail = &setup.gmail;
    gmail.fill("m", 85, &["INBOX"]);
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();
    assert!(setup.load_older(&account).await.is_empty());
    let account = setup.after_restart().await;
    account.prefetch_bodies().await;
    assert_eq!(gmail.take_whole(), ids("m", 85, 36));

    let loading = tokio::spawn({
        let account = account.clone();
        async move { account.prefetch_bodies().await }
    });
    let soon = std::time::Duration::from_secs(5);
    let all = async {
        while setup.count("message_body").await < 80 {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    };
    tokio::time::timeout(soon, all).await.unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    assert_eq!(gmail.take_whole(), ids("m", 35, 6));
    assert!(!loading.is_finished());
    let click = tokio::time::timeout(soon, setup.text(&account, "m-1")).await;
    assert_eq!(click.unwrap().unwrap().as_deref(), Some("Text von m-1"));

    account.retire().await;
    tokio::time::timeout(soon, loading).await.unwrap().unwrap();
    assert_eq!(gmail.take_whole(), ["m-1"]);
    setup.pair.close().await;
}

#[tokio::test]
async fn unreadable_mails_do_not_hold_up_older_texts() {
    let setup = Setup::new("gmail-vorab-unlesbar").await;
    let gmail = &setup.gmail;
    gmail.fill("m", 55, &["INBOX"]);
    let broken =
        json!({ "mimeType": "text/plain", "headers": [], "body": { "size": 3, "data": "!!!" } });
    for id in ids("m", 55, 6) {
        gmail.fill_in(&id, broken.clone());
    }
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();
    assert!(setup.load_older(&account).await.is_empty());
    let account = setup.after_restart().await;
    for expected in [ids("m", 55, 6), ids("m", 5, 1), Vec::new()] {
        account.prefetch_bodies().await;
        assert_eq!(gmail.take_whole(), expected);
    }

    // Öffnen versucht es wieder.
    assert!(setup.text(&account, "m-55").await.is_err());
    assert_eq!(gmail.take_whole(), ["m-55"]);
    setup.pair.close().await;
}

/// Wer auf das Limit wartet, hält das Abmelden nicht auf.
#[tokio::test]
async fn texts_ahead_of_time_end_with_the_sign_out() {
    let setup = Setup::new("gmail-vorab-abmelden").await;
    let gmail = &setup.gmail;
    gmail.fill("m", 2, &["INBOX"]);
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();
    let slow = || refusal(429, "rateLimitExceeded").insert_header("retry-after", "3600");
    gmail.mailbox().refuse = Some(Box::new(move |_| Some(slow())));
    let loading = tokio::spawn({
        let account = account.clone();
        async move { account.prefetch_bodies().await }
    });
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    assert!(!loading.is_finished());
    setup.pair.state.dismiss(&setup.id).await.unwrap();
    let ended = tokio::time::timeout(std::time::Duration::from_secs(5), loading).await;
    ended.unwrap().unwrap();
    setup.pair.close().await;
}
