//! Antworten und Weiterleitungen auf Mails, die bei Gmail liegen. Gmail ist nachgebaut
//! (`google::test_server`), die Mails sind erfunden.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;

use super::google_tests::Setup;
use super::*;
use crate::compose::{Form, ReadyMail, SourceMail, Sources, WholeMail, compose, read_draft};
use crate::google::GoogleClient;
use crate::google::test_server::refusal;
use crate::model::{AttachedFile, FileInfo, RemoteDraftContent};
use crate::provider::{DeliveryError, OutgoingMail};

const SENT_AT: i64 = 1_798_189_200; // 2026-12-25T09:00:00Z

/// Text mit Bild, eine Datei und eine angehängte Mail; selbst schon eine Antwort. `{plan}`
/// steht für den Inhalt der Datei.
const RICH: &str = "From: =?utf-8?q?J=C3=B6rg?= <joerg@example.org>\nTo: jana@example.org\n\
    Subject: =?utf-8?q?Pl=C3=A4ne?=\nMessage-ID: <2@example.org>\n\
    References: <0@example.org>\n <1@example.org>\n\
    Date: Fri, 25 Dec 2026 10:00:00 +0100\nMIME-Version: 1.0\n\
    Content-Type: multipart/mixed; boundary=a\n\n--a\n\
    Content-Type: multipart/related; boundary=b\n\n--b\n\
    Content-Type: text/html; charset=iso-8859-1\nContent-Transfer-Encoding: quoted-printable\n\n\
    <p>Sch=F6ne Gr=FC=DFe <img src=3D\"cid:logo@x\"></p>\n--b\n\
    Content-Type: image/png; name=logo.png\nContent-ID: <logo@x>\n\
    Content-Transfer-Encoding: base64\n\niVBORw==\n--b--\n--a\n\
    Content-Type: application/pdf\n\
    Content-Disposition: attachment; filename*=UTF-8''%C3%9Cbersicht.pdf\n\
    Content-Transfer-Encoding: base64\n\n{plan}\n--a\n\
    Content-Type: message/rfc822\n\nSubject: Innen\n\nHallo\n--a--\n";

pub(super) fn rich(plan: &[u8]) -> Vec<u8> {
    let plan = STANDARD.encode(plan).into_bytes();
    let lines: Vec<_> = plan.chunks(76).map(String::from_utf8_lossy).collect();
    let mail = RICH.replace("{plan}", &lines.join("\n"));
    mail.replace('\n', "\r\n").into_bytes()
}

struct Mailbox {
    setup: Setup,
    client: GoogleClient,
}

impl Mailbox {
    /// Ein Konto, in dessen Posteingang die Mail `m-1` liegt, erst mit ihren Kopfzeilen.
    async fn new(test: &str, mail: &[u8]) -> Self {
        let setup = Setup::new(test).await;
        setup.gmail.add("m-1", &["INBOX"]);
        setup.gmail.set_whole("m-1", mail);
        let account = setup.added().await;
        account.sync_mail_now().await.unwrap();
        setup.gmail.take_requests();
        let client = account.google_client().unwrap();
        Self { setup, client }
    }

    /// Legt eine Mail mit Blindkopie in die Outbox, als Bezug `m-1`.
    async fn outgoing(&self, id: &str, kind: ComposeKind) {
        let to = |address: &str| Recipient {
            name: None,
            address: Some(address.into()),
        };
        let content = DraftContent {
            subject: "AW: Pläne".into(),
            to: vec![to("joerg@example.org")],
            cc: Vec::new(),
            bcc: vec![to("doris@example.org")],
            body_html: "<p>Schöne Idee</p>".into(),
        };
        let (db, account) = (self.setup.db(), &self.setup.id);
        db::save_draft(db, account, id, kind, Some("m-1"), &content)
            .await
            .unwrap();
    }

    async fn compose_from(
        &self,
        sources: &impl Sources,
        id: &str,
    ) -> Result<ReadyMail, DeliveryError> {
        let (db, account_id) = (self.setup.db(), &self.setup.id[..]);
        let entry = db::get_outbox(db, account_id, id).await.unwrap().unwrap();
        let mail = OutgoingMail {
            db,
            account_id,
            entry: &entry,
        };
        compose(sources, &mail, Form::Outgoing, SENT_AT).await
    }

    async fn compose(&self, id: &str) -> Result<ReadyMail, DeliveryError> {
        self.compose_from(&self.client, id).await
    }
}

/// Die Mail, wie Gmail sie bekommt, zum Nachlesen.
async fn sent(mail: &ReadyMail) -> RemoteDraftContent {
    let whole = WholeMail::read(mail.own_copy()).unwrap();
    read_draft(whole, false).await.unwrap()
}

fn files(mail: RemoteDraftContent) -> Vec<(String, String, Vec<u8>)> {
    let files = mail.rest.unwrap().files.into_iter();
    files
        .map(
            |AttachedFile {
                 name,
                 media_type,
                 content,
                 ..
             }| (name, media_type, content),
        )
        .collect()
}

fn logo() -> (String, String, Vec<u8>) {
    ("logo.png".into(), "image/png".into(), b"\x89PNG".into())
}

/// Ein Anbieter, der jede Mail am Stück liefert.
struct InOnePiece(Vec<u8>);

impl Sources for InOnePiece {
    async fn source(
        &self,
        _id: &str,
        _is_forward: bool,
    ) -> Result<Option<impl SourceMail>, ProviderError> {
        Ok(WholeMail::read(self.0.clone()))
    }
}

/// Die Mail ohne ihre Trennzeilen, denn die sind jedes Mal andere.
fn comparable(mail: &ReadyMail) -> String {
    let mut text = String::from_utf8(mail.own_copy()).unwrap();
    while let Some((_, rest)) = text.split_once("boundary=\"") {
        let boundary = rest.split_once('"').unwrap().0.to_owned();
        let named = format!("boundary=\"{boundary}\"");
        text = text.replace(&named, "multipart").replace(&boundary, "x");
    }
    text
}

#[tokio::test]
async fn an_answer_quotes_the_mail_and_leaves_its_files_at_gmail() {
    let mailbox = Mailbox::new("antworten", &rich(b"PDF")).await;
    mailbox.outgoing("o-1", ComposeKind::Reply).await;
    let own = FileInfo {
        name: "Übersicht.txt",
        content_type: "text/plain",
        content_id: None,
    };
    let (db, account) = (mailbox.setup.db(), &mailbox.setup.id);
    db::add_attachment(db, account, "o-1", "a-1", own, "Grüße".as_bytes())
        .await
        .unwrap();
    let ready = mailbox.compose("o-1").await.unwrap();

    let text = String::from_utf8(ready.own_copy()).unwrap();
    assert!(text.starts_with("Bcc: <doris@example.org>\r\n"), "{text}");
    assert!(text.contains("In-Reply-To: <2@example.org>\r\n"));
    assert!(text.contains("References: <0@example.org> <1@example.org> <2@example.org>\r\n"));
    assert!(text.contains("From: \"Jana Beispiel\" <jana@example.org>\r\n"));
    assert_eq!(ready.recipients, ["joerg@example.org", "doris@example.org"]);

    let mail = sent(&ready).await;
    assert_eq!(mail.subject.as_deref(), Some("AW: Pläne"));
    let html = &mail.body.content;
    let positions = ["Schöne Idee", "<hr>", "Jörg", "Pläne", "Schöne Grüße"];
    let positions = positions.map(|part| html.find(part).expect(part));
    assert!(positions.is_sorted(), "{html}");
    let own = (
        "Übersicht.txt".into(),
        "text/plain".into(),
        "Grüße".as_bytes().into(),
    );
    assert_eq!(files(mail), [logo(), own]);

    // Nur der Aufbau und das Bild.
    let requests = mailbox.setup.gmail.take_requests();
    assert_eq!(requests.len(), 2, "{requests:?}");
    assert_eq!(requests[0], "messages/m-1");
    assert!(requests[1].starts_with("messages/m-1/attachments/"));
    assert_eq!(mailbox.setup.gmail.take_whole(), ["m-1"]);
    mailbox.setup.pair.close().await;
}

/// Was hinausgeht, hängt nicht davon ab, wie der Anbieter die Bezugsmail liefert.
#[tokio::test]
async fn gmail_and_other_providers_get_the_same_mail() {
    let mail = rich(b"PDF");
    let mailbox = Mailbox::new("gleich", &mail).await;
    let other = InOnePiece(mail);
    for (id, kind) in [
        ("o-1", ComposeKind::Reply),
        ("o-2", ComposeKind::ReplyAll),
        ("o-3", ComposeKind::Forward),
    ] {
        mailbox.outgoing(id, kind).await;
        let for_gmail = comparable(&mailbox.compose(id).await.unwrap());
        // Auch das Zitat soll noch einmal entstehen.
        db::delete_outbox(mailbox.setup.db(), &mailbox.setup.id, id)
            .await
            .unwrap();
        mailbox.outgoing(id, kind).await;
        let elsewhere = comparable(&mailbox.compose_from(&other, id).await.unwrap());
        let without_ids = |mail: &str| {
            let lines = mail.split("\r\n").filter(|l| !l.starts_with("Message-ID"));
            lines.collect::<Vec<_>>().join("\n")
        };
        assert_eq!(without_ids(&for_gmail), without_ids(&elsewhere), "{id}");
    }
    mailbox.setup.pair.close().await;
}

#[tokio::test]
async fn a_forwarded_mail_takes_its_attachments_along_however_large() {
    let plan: Vec<u8> = (0..12_000_000u32)
        .map(|n| (n.wrapping_mul(n) >> 7) as u8)
        .collect();
    let mailbox = Mailbox::new("weiterleiten", &rich(&plan)).await;
    mailbox.outgoing("o-1", ComposeKind::Forward).await;
    let ready = mailbox.compose("o-1").await.unwrap();
    assert_eq!(mailbox.setup.gmail.take_requests(), ["messages/m-1"]);

    let mail = sent(&ready).await;
    assert!(mail.body.content.contains("Schöne Grüße"));
    let answers = &mail.rest.as_ref().unwrap().answers;
    assert_eq!(answers.in_reply_to, None);
    assert_eq!(answers.references.last().unwrap(), "2@example.org");
    let inner = b"Subject: Innen\r\n\r\nHallo";
    let pdf = ("Übersicht.pdf".into(), "application/pdf".into(), plan);
    let inner = ("Innen.eml".into(), "message/rfc822".into(), inner.into());
    assert!(files(mail) == [logo(), pdf, inner]);

    // Eine Antwort holt den großen Anhang gar nicht erst.
    mailbox.outgoing("o-2", ComposeKind::Reply).await;
    let ready = mailbox.compose("o-2").await.unwrap();
    assert!(ready.content.len() < 10_000);
    assert_eq!(files(sent(&ready).await), [logo()]);
    mailbox.setup.pair.close().await;
}

#[tokio::test]
async fn without_the_mail_an_answer_still_goes_but_a_forward_does_not() {
    let mailbox = Mailbox::new("bezug-weg", &rich(b"PDF")).await;
    let (db, account) = (mailbox.setup.db(), &mailbox.setup.id);
    let body = sync::message_body(db, &mailbox.client, account, "m-1").await;
    assert!(body.unwrap().is_some());
    // Gmail liefert den Aufbau noch, das Bild darin aber nicht mehr.
    mailbox.setup.gmail.delete("m-1");
    for id in ["o-1", "o-2"] {
        mailbox.outgoing(id, ComposeKind::Reply).await;
        let ready = mailbox.compose(id).await.unwrap();
        let mail = sent(&ready).await;
        assert!(mail.body.content.contains("Schöne Grüße"));
        let answers = &mail.rest.as_ref().unwrap().answers;
        assert_eq!(answers.in_reply_to.as_deref(), Some("2@example.org"));
        assert_eq!(files(mail), []);
    }

    mailbox.outgoing("o-3", ComposeKind::Forward).await;
    let error = mailbox.compose("o-3").await.unwrap_err();
    let is_gone = matches!(error, DeliveryError::Provider(ProviderError::NotFound(_)));
    assert!(is_gone, "{error:?}");

    // Ist Gmail nur gerade nicht zu erreichen, wartet auch die Antwort.
    mailbox.setup.gmail.mailbox().refuse = Some(Box::new(|_| Some(refusal(503, "backendError"))));
    let error = mailbox.compose("o-1").await.unwrap_err();
    let waits = matches!(
        error,
        DeliveryError::Provider(ProviderError::Unavailable(_))
    );
    assert!(waits, "{error:?}");
    mailbox.setup.pair.close().await;
}
