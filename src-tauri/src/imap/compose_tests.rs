//! Antworten und Weiterleitungen auf Mails, die auf einem echten Server liegen.

use super::mailbox_tests::{ACCOUNT, Setup, mail};
use super::test_proxy::Quirks;
use super::test_server::USER;
use crate::compose::ReadyMail;
use crate::db::{self, OutboxEntry};
use crate::model::{ComposeKind, DraftContent, FileInfo, Recipient, RemoteAttachment};
use crate::provider::{DeliveryError, MailProvider, OutgoingMail, ProviderError};

const SENT_AT: i64 = 1_798_189_200; // 2026-12-25T09:00:00Z

/// Text mit Bild, eine Datei, eine angehängte Mail; selbst schon eine Antwort.
const RICH: &str = "From: Bernd <bernd@example.org>\nTo: anna@example.org\n\
    Subject: Mail 2\nMessage-ID: <2@example.org>\nReferences: <0@example.org> <1@example.org>\n\
    Date: Fri, 25 Dec 2026 10:00:00 +0100\nMIME-Version: 1.0\n\
    Content-Type: multipart/mixed; boundary=a\n\n--a\n\
    Content-Type: multipart/related; boundary=b\n\n--b\n\
    Content-Type: text/html; charset=iso-8859-1\nContent-Transfer-Encoding: quoted-printable\n\n\
    <p>Sch=F6n <img src=3D\"cid:logo@x\"></p>\n--b\n\
    Content-Type: image/png; name=logo.png\nContent-ID: <logo@x>\n\
    Content-Transfer-Encoding: base64\n\niVBORw==\n--b--\n--a\n\
    Content-Type: application/pdf\nContent-Disposition: attachment; filename=plan.pdf\n\
    Content-Transfer-Encoding: base64\n\nUERG\n--a\n\
    Content-Type: message/rfc822\n\nSubject: Innen\n\nHallo\n--a--\n";

impl Setup {
    /// Legt eine Mail in die Outbox, als Bezug die Mail mit diesem Betreff im Posteingang.
    async fn outgoing(&self, id: &str, kind: ComposeKind, source: &str) -> OutboxEntry {
        let source = &self.mails("INBOX").await[source].id;
        let content = DraftContent {
            subject: format!("AW: {id}"),
            to: vec![Recipient {
                name: None,
                address: Some("bernd@example.org".into()),
            }],
            cc: Vec::new(),
            bcc: Vec::new(),
            body_html: "<p>Meine Antwort</p>".into(),
        };
        db::save_draft(&self.db, ACCOUNT, id, kind, Some(source), &content)
            .await
            .unwrap();
        self.entry(id).await
    }

    async fn entry(&self, id: &str) -> OutboxEntry {
        let entry = db::get_outbox(&self.db, ACCOUNT, id).await;
        entry.unwrap().unwrap()
    }

    async fn compose(&self, entry: &OutboxEntry) -> Result<ReadyMail, DeliveryError> {
        let mail = OutgoingMail {
            db: &self.db,
            account_id: ACCOUNT,
            entry,
        };
        self.mailbox.compose(&mail, SENT_AT).await
    }

    /// Legt die Mail so in „Gesendet“, wie sie nach dem Senden dort läge.
    async fn keep(&self, mail: &ReadyMail) {
        let copy = String::from_utf8(mail.own_copy()).unwrap();
        self.server.deliver("Sent", &copy.replace("\r\n", "\n"));
        self.sync("Sent").await;
    }

    async fn files(&self, message_id: &str) -> Vec<RemoteAttachment> {
        let files = self.mailbox.list_attachments(message_id).await;
        files.unwrap().unwrap()
    }
}

async fn with_mails(mails: &[&str]) -> Option<Setup> {
    let setup = Setup::new("").await?;
    for mail in mails {
        setup.server.deliver("", mail);
    }
    setup.folders().await;
    setup.sync("INBOX").await;
    Some(setup)
}

#[tokio::test]
async fn an_answer_joins_the_conversation_and_quotes_the_mail() {
    let Some(setup) = with_mails(&[&mail(1, &[]), RICH]).await else {
        return;
    };
    let entry = setup.outgoing("o-1", ComposeKind::Reply, "Mail 2").await;
    let picture = FileInfo {
        name: "foto.png",
        content_type: "image/png",
        content_id: None,
    };
    db::add_attachment(&setup.db, ACCOUNT, "o-1", "a-1", picture, b"Foto")
        .await
        .unwrap();
    let ready = setup.compose(&entry).await.unwrap();
    assert_eq!(ready.sender, USER);
    let text = String::from_utf8(ready.content.clone()).unwrap();
    assert!(text.contains("References: <0@example.org> <1@example.org> <2@example.org>\r\n"));
    assert_eq!(setup.server.untouched(""), 2);

    setup.keep(&ready).await;
    let sent = &setup.mails("Sent").await["AW: o-1"];
    let source = &setup.mails("INBOX").await["Mail 2"];
    assert_eq!(sent.conversation_id, source.conversation_id);
    assert_eq!(sent.internet_message_id, Some(ready.message_id));
    let body = setup.mailbox.message_body(&sent.id).await.unwrap().unwrap();
    let html = body.content;
    let positions = ["Meine Antwort", "<hr>", "bernd@example.org", "Schön"];
    let positions = positions.map(|part| html.find(part).expect(part));
    assert!(positions.is_sorted(), "{html}");

    // Das Bild im Zitat geht mit, die Anhänge der Bezugsmail nicht.
    let files = setup.files(&sent.id).await;
    let names: Vec<_> = files.iter().map(|f| &f.name[..]).collect();
    assert_eq!(names, ["logo.png", "foto.png"]);
    assert_eq!(files[0].content_id.as_deref(), Some("logo@x"));
    let logo = setup.mailbox.attachment_content(&sent.id, &files[0].id);
    assert_eq!(logo.await.unwrap().unwrap(), b"\x89PNG");
}

#[tokio::test]
async fn a_forwarded_mail_takes_its_attachments_along() {
    let Some(setup) = with_mails(&[RICH]).await else {
        return;
    };
    let entry = setup.outgoing("o-1", ComposeKind::Forward, "Mail 2").await;
    let ready = setup.compose(&entry).await.unwrap();
    setup.keep(&ready).await;
    let sent = &setup.mails("Sent").await["AW: o-1"];
    assert_eq!(sent.has_attachments, Some(true));
    let mut found = Vec::new();
    for file in setup.files(&sent.id).await {
        let content = setup.mailbox.attachment_content(&sent.id, &file.id).await;
        found.push((file.content_type.unwrap(), content.unwrap().unwrap()));
    }
    assert_eq!(
        found,
        [
            ("image/png".to_owned(), b"\x89PNG".to_vec()),
            ("application/pdf".to_owned(), b"PDF".to_vec()),
            (
                "message/rfc822".to_owned(),
                b"Subject: Innen\r\n\r\nHallo".to_vec()
            ),
        ]
    );
}

#[tokio::test]
async fn a_second_attempt_sends_the_same_mail() {
    let Some(setup) = with_mails(&[RICH]).await else {
        return;
    };
    let entry = setup.outgoing("o-1", ComposeKind::Reply, "Mail 2").await;
    let first = setup.compose(&entry).await.unwrap();
    let entry = setup.entry("o-1").await;
    let quoted = entry.quoted_html.clone().expect("Zitat gemerkt");

    // Inzwischen gibt es die Bezugsmail nicht mehr: Das Zitat bleibt, nur sein Bild fehlt.
    setup
        .elsewhere(&["SELECT INBOX", "STORE 1 +FLAGS (\\Deleted)", "EXPUNGE"])
        .await;
    let second = setup.compose(&entry).await.unwrap();
    assert_eq!(second.message_id, first.message_id);
    let text = String::from_utf8(second.content).unwrap();
    assert!(text.contains("In-Reply-To: <2@example.org>\r\n"));
    assert!(quoted.contains("Schön") && !text.contains("logo.png"));

    // Eine Weiterleitung ohne ihre Anhänge ginge dagegen unbemerkt unvollständig hinaus.
    let forward = setup.outgoing("o-2", ComposeKind::Forward, "Mail 2").await;
    let error = setup.compose(&forward).await.unwrap_err();
    assert!(
        matches!(error, DeliveryError::Provider(ProviderError::NotFound(_))),
        "{error:?}"
    );
}

#[tokio::test]
async fn answers_a_mail_whose_structure_the_server_refuses() {
    let Some(mut setup) = with_mails(&[RICH]).await else {
        return;
    };
    setup
        .with(Quirks {
            answer: |command| {
                let refused = command.contains("BODYSTRUCTURE");
                refused.then_some("NO [SERVERBUG] Internal error occurred")
            },
            ..Quirks::default()
        })
        .await;
    let entry = setup.outgoing("o-1", ComposeKind::Forward, "Mail 2").await;
    let ready = setup.compose(&entry).await.unwrap();
    setup.keep(&ready).await;
    let text = String::from_utf8(ready.content).unwrap();
    assert!(text.contains("<1@example.org> <2@example.org>\r\n"));
    assert!(text.contains("filename=\"plan.pdf\"") && text.contains("\r\nUERG\r\n"));
}
