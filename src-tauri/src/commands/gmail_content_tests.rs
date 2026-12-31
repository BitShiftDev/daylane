//! Texte und Anhänge von Gmail, von der Anfrage bis zur Datenbank. Gmail ist nachgebaut
//! (`google::test_server`), die Mails sind erfunden.

use serde_json::{Value, json};
use tauri::Manager;
use tauri::test::MockRuntime;
use wiremock::ResponseTemplate;

use super::accounts_tests::{app_state, snapshot};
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
