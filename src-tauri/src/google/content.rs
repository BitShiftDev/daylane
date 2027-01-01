//! Text und Anhänge einer Mail.
//!
//! Gmail liefert den Aufbau als Baum (`format=full`), mit kleinen Inhalten gleich darin. Bei
//! größeren steht dort nur eine `attachmentId` für eine zweite Anfrage. Sie wechselt mit jeder
//! Antwort und gilt vielleicht nicht lange. Daylane merkt sich deshalb nur die Nummer eines
//! Teils (`partId`), die sich nie ändert, und fragt die Mail beim Speichern neu ab.
//!
//! Öffnet jemand eine Mail, fragt die Oberfläche Text, Anhänge und Bilder getrennt ab. Die
//! letzten Antworten bleiben dafür kurz im Speicher ([`Recent`]).

use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine;
use base64::alphabet::URL_SAFE;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
use mail_parser::HeaderForm;
use serde::Deserialize;
use tokio::sync::OnceCell;
use tokio::time::Instant;

use super::http::{DOWNLOAD_TIMEOUT, cost};
use super::{GoogleClient, stored};
use crate::db;
use crate::mail_header::{Header, content_key};
use crate::mail_structure::Part;
use crate::model::{MessageBody, RemoteAttachment};
use crate::provider::ProviderError;
use crate::texts;

const MAIL: &str = "message/rfc822";

/// Text einer Mail; `None`, wenn Gmail sie nicht mehr kennt.
pub(super) async fn body(
    client: &GoogleClient,
    id: &str,
) -> Result<Option<MessageBody>, ProviderError> {
    let Some(mail) = open(client, id).await? else {
        return Ok(None);
    };
    if let Some(body) = mail.body_at_hand() {
        return Ok(Some(body));
    }
    let mut contents = HashMap::new();
    for part in mail.root.layout().text {
        let Some(content) = part_content(client, id, &part.section).await? else {
            return Ok(None);
        };
        contents.insert(part.section.clone(), content);
    }
    Ok(Some(mail.root.layout().body(|part| {
        contents.get(&part.section).map_or(&[][..], Vec::as_slice)
    })))
}

/// Kopf einer Mail und woran sie wiederzuerkennen ist, siehe [`content_key`]; `None`, wenn Gmail sie
/// nicht mehr kennt.
pub(super) async fn recognize(
    client: &GoogleClient,
    id: &str,
) -> Result<Option<(Header, i64)>, ProviderError> {
    let Some(body) = body(client, id).await? else {
        return Ok(None);
    };
    let mail = open(client, id).await?;
    Ok(mail.map(|mail| {
        let header = Header::read(mail.header.as_bytes());
        let files = mail.root.layout().files(|part| part.size);
        let key = content_key(&header, &body, &files);
        (header, key)
    }))
}

/// Anhänge einer Mail; `None`, wenn Gmail sie nicht mehr kennt.
pub(super) async fn attachments(
    client: &GoogleClient,
    id: &str,
) -> Result<Option<Vec<RemoteAttachment>>, ProviderError> {
    let mail = open(client, id).await?;
    Ok(mail.map(|mail| mail.attachments()))
}

/// Inhalt eines Teils; `None`, wenn es ihn oder die Mail nicht gibt.
pub(super) async fn part_content(
    client: &GoogleClient,
    id: &str,
    part_id: &str,
) -> Result<Option<Vec<u8>>, ProviderError> {
    let mut is_retry = false;
    loop {
        let Some(mail) = open(client, id).await? else {
            return Ok(None);
        };
        if mail.root.find(part_id).is_none() {
            return Ok(None);
        }
        match mail.content(client, part_id).await {
            // Die `attachmentId` gilt nicht mehr. Die Mail selbst gibt es noch.
            Err(ProviderError::NotFound(_) | ProviderError::Rejected(_)) if !is_retry => {
                client.recent.forget(id);
                is_retry = true;
            }
            Err(ProviderError::NotFound(e) | ProviderError::Rejected(e)) => {
                return Err(ProviderError::InvalidResponse(e));
            }
            result => return result.map(Some),
        }
    }
}

/// Die ganze Mail, wie sie verschickt wurde.
pub(super) async fn whole(client: &GoogleClient, id: &str) -> Result<Vec<u8>, ProviderError> {
    Ok(raw(client, id).await?.content)
}

/// Eine ganze Mail und was Gmail dazu nennt.
pub(super) struct Raw {
    pub content: Vec<u8>,
    pub thread_id: Option<String>,
    pub label_ids: BTreeSet<String>,
}

pub(super) async fn raw(client: &GoogleClient, id: &str) -> Result<Raw, ProviderError> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Answer {
        raw: String,
        thread_id: Option<String>,
        #[serde(default)]
        label_ids: BTreeSet<String>,
    }
    let query = [("format", "raw")];
    let timeout = Some(DOWNLOAD_TIMEOUT);
    let answer: Answer = client
        .get_within(timeout, cost::FULL, &["messages", id], &query)
        .await?;
    Ok(Raw {
        content: decode(&answer.raw).ok_or_else(unreadable)?,
        thread_id: answer.thread_id,
        label_ids: answer.label_ids,
    })
}

pub(super) async fn open(
    client: &GoogleClient,
    id: &str,
) -> Result<Option<Arc<Mail>>, ProviderError> {
    #[derive(Deserialize)]
    struct Whole {
        #[serde(default)]
        payload: Payload,
    }
    let fetch = async {
        let query = [("format", "full")];
        let whole: Whole = client.get(cost::FULL, &["messages", id], &query).await?;
        let mail = Mail::new(id.to_owned(), whole.payload);
        // Die Suche nach `has:attachment` irrt manchmal.
        let has_attachments = mail.has_attachments();
        db::set_has_attachments(&client.db, &client.account_id, id, has_attachments)
            .await
            .map_err(stored)?;
        Ok(Arc::new(mail))
    };
    match client.recent.get(id, fetch).await {
        Ok(mail) => Ok(Some(mail)),
        Err(ProviderError::NotFound(_)) => Ok(None),
        Err(e) => Err(e),
    }
}

// ---------- Aufbau ----------

/// Ein Teil der Mail in der Antwort von Gmail; der oberste ist die Mail selbst.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(super) struct Payload {
    part_id: String,
    mime_type: String,
    filename: String,
    pub headers: Vec<HeaderLine>,
    body: Body,
    parts: Vec<Payload>,
}

#[derive(Debug, Deserialize)]
pub(super) struct HeaderLine {
    name: String,
    #[serde(default)]
    value: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Body {
    attachment_id: Option<String>,
    size: usize,
    data: Option<String>,
}

/// Die Kopfzeilen, wie sie in der Mail stehen. Gmail liefert sie zerlegt.
pub(super) fn raw_headers(headers: &[HeaderLine]) -> String {
    let mut raw = String::new();
    for HeaderLine { name, value } in headers {
        // Ein Umbruch im Wert begänne sonst eine neue Kopfzeile.
        let value = value.replace(['\r', '\n'], " ");
        raw.push_str(&format!("{name}: {value}\r\n"));
    }
    raw.push_str("\r\n");
    raw
}

/// Eine Mail mit ihrem Aufbau.
#[derive(Debug)]
pub(super) struct Mail {
    pub id: String,
    /// Ihre eigenen Kopfzeilen, siehe [`raw_headers`].
    pub header: String,
    root: Part,
    /// Nach Nummer des Teils.
    contents: HashMap<String, Content>,
}

/// Wo der Inhalt eines Teils steht. `quoted-printable` und Base64 hat Gmail schon aufgelöst.
#[derive(Debug)]
enum Content {
    Here(Vec<u8>),
    /// Hinter dieser `attachmentId`.
    Elsewhere(String),
    Unreadable,
    /// Gmail nennt keinen; dann steht er nur in der ganzen Mail.
    Missing,
}

impl Mail {
    pub fn new(id: String, payload: Payload) -> Self {
        let mut contents = HashMap::new();
        let header = raw_headers(&payload.headers);
        let root = part(payload, &mut contents);
        Self {
            id,
            header,
            root,
            contents,
        }
    }

    pub fn has_attachments(&self) -> bool {
        self.root.layout().has_attachments()
    }

    pub fn attachments(&self) -> Vec<RemoteAttachment> {
        let layout = self.root.layout();
        layout.attachments.iter().map(|p| p.attachment()).collect()
    }

    /// Der Text, wenn er ganz in der Antwort stand.
    pub fn body_at_hand(&self) -> Option<MessageBody> {
        let layout = self.root.layout();
        let at_hand = |part: &Part| match self.contents.get(&part.section) {
            Some(Content::Here(content)) => Some(content.as_slice()),
            _ => None,
        };
        let is_complete = layout.text.iter().all(|part| at_hand(part).is_some());
        is_complete.then(|| layout.body(|part| at_hand(part).unwrap_or_default()))
    }

    async fn content(
        &self,
        client: &GoogleClient,
        part_id: &str,
    ) -> Result<Vec<u8>, ProviderError> {
        match self.contents.get(part_id) {
            Some(Content::Here(content)) => Ok(content.clone()),
            Some(Content::Elsewhere(attachment_id)) => {
                #[derive(Deserialize)]
                struct Attachment {
                    #[serde(default)]
                    data: String,
                }
                let path = ["messages", &self.id, "attachments", attachment_id];
                let answer: Attachment = client
                    .get_within(Some(DOWNLOAD_TIMEOUT), cost::ATTACHMENT, &path, &[])
                    .await?;
                decode(&answer.data).ok_or_else(unreadable)
            }
            Some(Content::Unreadable) => Err(unreadable()),
            Some(Content::Missing) | None => self.cut_out(client, part_id).await,
        }
    }

    /// Holt die ganze Mail und schneidet den Teil heraus.
    async fn cut_out(
        &self,
        client: &GoogleClient,
        part_id: &str,
    ) -> Result<Vec<u8>, ProviderError> {
        let mail = whole(client, &self.id).await?;
        let root = Part::of_mail(&mail).ok_or_else(unreadable)?;
        let part = section(part_id).and_then(|section| root.find(&section));
        let part = part.ok_or_else(unreadable)?;
        Ok(part.decode(part.cut(&mail)).into_owned())
    }
}

/// Gmail zählt die Teile ab 0, IMAP und [`Part::of_mail`] ab 1.
fn section(part_id: &str) -> Option<String> {
    if part_id.is_empty() {
        return Some("1".to_owned());
    }
    let numbers = part_id.split('.');
    let numbers: Option<Vec<String>> = numbers
        .map(|n| Some((n.parse::<u32>().ok()?.checked_add(1)?).to_string()))
        .collect();
    Some(numbers?.join("."))
}

fn part(payload: Payload, contents: &mut HashMap<String, Content>) -> Part {
    let mut part = Part::of_header(raw_headers(&payload.headers).as_bytes());
    if !payload.mime_type.is_empty() {
        part.media_type = payload.mime_type.to_ascii_lowercase();
    }
    part.name = part
        .name
        .or_else(|| Some(payload.filename).filter(|name| !name.trim().is_empty()));
    part.section = payload.part_id;
    part.size = payload.body.size;
    part.may_be_utf8 = true;
    if part.is_multipart() {
        let children = payload.parts.into_iter();
        part.children = children.map(|child| self::part(child, contents)).collect();
        return part;
    }
    if part.media_type == MAIL {
        // Wie bei IMAP heißt sie nach ihrem Betreff.
        part.name = payload.parts.first().and_then(subject).or(part.name);
    }
    let is_empty = part.size == 0 && part.media_type != MAIL;
    let content = match (payload.body.data, payload.body.attachment_id) {
        (Some(data), _) if !data.is_empty() => {
            decode(&data).map_or(Content::Unreadable, Content::Here)
        }
        (_, Some(id)) if !id.is_empty() => Content::Elsewhere(id),
        _ if is_empty => Content::Here(Vec::new()),
        _ => Content::Missing,
    };
    contents.insert(part.section.clone(), content);
    part
}

fn subject(mail: &Payload) -> Option<String> {
    let mut headers = mail.headers.iter();
    let line = headers.find(|h| h.name.eq_ignore_ascii_case("subject"))?;
    let value = line.value.replace(['\r', '\n'], " ");
    let subject = HeaderForm::Text.parse(value.as_bytes());
    let subject = subject.value().as_text()?.trim().to_owned();
    (!subject.is_empty()).then_some(subject)
}

/// Base64 mit `-` und `_`, mit oder ohne Füllzeichen.
fn decode(data: &str) -> Option<Vec<u8>> {
    const ENGINE: GeneralPurpose = GeneralPurpose::new(
        &URL_SAFE,
        GeneralPurposeConfig::new()
            .with_decode_padding_mode(DecodePaddingMode::Indifferent)
            .with_decode_allow_trailing_bits(true),
    );
    ENGINE.decode(data.trim()).ok()
}

pub(super) fn unreadable() -> ProviderError {
    ProviderError::InvalidResponse(texts::provider::unreadable_mail().to_owned())
}

// ---------- Zuletzt geöffnet ----------

/// So lange und so viele Mails bleiben im Speicher.
const FRESH: Duration = Duration::from_secs(60);
const KEPT: usize = 8;

/// Zuletzt geöffnete Mails. Wer nach einer fragt, die gerade unterwegs ist, wartet auf sie.
#[derive(Default)]
pub(super) struct Recent(Mutex<Vec<Entry>>);

struct Entry {
    id: String,
    since: Instant,
    mail: Arc<OnceCell<Arc<Mail>>>,
}

impl Recent {
    async fn get(
        &self,
        id: &str,
        fetch: impl Future<Output = Result<Arc<Mail>, ProviderError>>,
    ) -> Result<Arc<Mail>, ProviderError> {
        let mail = {
            let mut entries = self.0.lock().expect("Sperre nicht vergiftet");
            entries.retain(|entry| entry.since.elapsed() < FRESH);
            match entries.iter().find(|entry| entry.id == id) {
                Some(entry) => entry.mail.clone(),
                None => {
                    if entries.len() == KEPT {
                        entries.remove(0);
                    }
                    let mail = Arc::default();
                    entries.push(Entry {
                        id: id.to_owned(),
                        since: Instant::now(),
                        mail: Arc::clone(&mail),
                    });
                    mail
                }
            }
        };
        mail.get_or_try_init(|| fetch).await.cloned()
    }

    fn forget(&self, id: &str) {
        let mut entries = self.0.lock().expect("Sperre nicht vergiftet");
        entries.retain(|entry| entry.id != id);
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::super::test_server::{file, multipart, part, with_header};
    use super::*;
    use crate::model::{AttachmentKind, BodyType};

    fn mail(payload: Value) -> Mail {
        Mail::new("m-1".into(), serde_json::from_value(payload).unwrap())
    }

    fn text(payload: Value) -> String {
        mail(payload).body_at_hand().unwrap().content
    }

    /// Nummer, Name und Content-ID der Anhänge.
    fn attachments(payload: Value) -> Vec<(String, String, Option<String>)> {
        let mail = mail(payload);
        let layout = mail.root.layout();
        let files = layout.attachments.iter().map(|p| p.attachment());
        files.map(|a| (a.id, a.name, a.content_id)).collect()
    }

    fn found(id: &str, name: &str) -> (String, String, Option<String>) {
        (id.to_owned(), name.to_owned(), None)
    }

    #[test]
    fn text_alone_or_with_html_or_nothing_at_all() {
        let plain = part(
            "",
            "text/plain; charset=UTF-8",
            "Grüße & <Küsse>".as_bytes(),
        );
        let body = mail(plain).body_at_hand().unwrap();
        assert_eq!(body.content_type, BodyType::Text);
        assert_eq!(body.content, "Grüße & <Küsse>");

        let both = multipart(
            "",
            "alternative",
            &[
                part("0", "text/plain", b"Hallo"),
                part("1", "text/html; charset=utf-8", "<p>Grüße</p>".as_bytes()),
            ],
        );
        let body = mail(both).body_at_hand().unwrap();
        assert_eq!(body.content_type, BodyType::Html);
        assert_eq!(body.content, "<p>Grüße</p>");

        for empty in [
            json!({}),
            json!({ "mimeType": "text/plain", "body": { "size": 0 } }),
            json!({ "mimeType": "multipart/mixed", "body": { "size": 0 } }),
        ] {
            assert_eq!(text(empty), "");
        }
    }

    /// Ob Gmail Text umwandelt, sagt Google nicht. Lesbar ist er so oder so.
    #[test]
    fn text_is_readable_whether_gmail_converted_it_or_not() {
        let of = |charset: &str, content: &[u8]| {
            let content_type = format!("text/plain; charset={charset}");
            text(part("", &content_type, content))
        };
        for charset in ["ISO-8859-1", "\"iso-8859-15\"", "koi8-r", "x-unbekannt"] {
            assert_eq!(of(charset, "Grüße".as_bytes()), "Grüße", "{charset}");
        }
        assert_eq!(of("ISO-8859-1", b"Gr\xfc\xdfe"), "Grüße");
        assert_eq!(of("koi8-r", b"\xf0\xf2\xe9"), "ПРИ");
        assert_eq!(of("ISO-2022-JP", b"\x1b$BF|K\\\x1b(B"), "日本");
        assert_eq!(of("ISO-2022-JP", "日本".as_bytes()), "日本");
        assert_eq!(of("utf-16le", b"H\0i\0"), "Hi");
        // Wie `quoted-printable` und Base64 aussieht, ist längst Text.
        let encoded = |encoding, content| {
            let part = part("", "text/plain; charset=utf-8", content);
            text(with_header(part, "Content-Transfer-Encoding", encoding))
        };
        assert_eq!(encoded("quoted-printable", b"1=3D1"), "1=3D1");
        assert_eq!(encoded("base64", b"SGFsbG8="), "SGFsbG8=");
    }

    #[test]
    fn pictures_invitations_and_signatures_find_their_place() {
        let html = part("0.0.1.0", "text/html", b"<img src=cid:logo@x>");
        let logo = file("0.0.1.1", "image/png; name=logo.png", b"PNG");
        let logo = with_header(logo, "Content-ID", "<logo@x>");
        let nested = |others: &[Value]| {
            let related = multipart("0.0.1", "related", &[html.clone(), logo.clone()]);
            let mut versions = vec![part("0.0.0", "text/plain", b"Hallo"), related];
            versions.extend_from_slice(others);
            multipart("0.0", "alternative", &versions)
        };
        let signature = file("1", "application/pkcs7-signature; name=smime.p7s", b"SIG");
        let signed = multipart("0", "mixed", &[nested(&[])]);
        let signed = multipart("", "signed", &[signed, signature]);
        assert_eq!(text(signed.clone()), "<img src=cid:logo@x>");
        assert!(!mail(signed.clone()).has_attachments());
        let picture = ("0.0.1.1".into(), "logo.png".into(), Some("logo@x".into()));
        assert_eq!(
            attachments(signed),
            [picture.clone(), found("1", "smime.p7s")]
        );

        let invitation = part("0.0.2", "text/calendar; method=REQUEST", b"BEGIN:VCALENDAR");
        let invited = multipart("", "mixed", &[nested(&[invitation])]);
        assert!(mail(invited.clone()).has_attachments());
        assert_eq!(
            attachments(invited),
            [picture, found("0.0.2", "Einladung.ics")]
        );
    }

    #[test]
    fn attachments_keep_their_names() {
        let named = |id: &str, disposition: &str| {
            let file = file(id, "application/pdf", b"%PDF");
            with_header(file, "Content-Disposition", disposition)
        };
        // Ohne brauchbare Kopfzeile gilt, was Gmail nennt.
        let mut bare = file("3", "application/pdf", b"%PDF");
        bare["filename"] = json!("Übersicht.pdf");
        let payload = multipart(
            "",
            "mixed",
            &[
                named("0", "attachment; filename*=UTF-8''%C3%9Cbersicht.pdf"),
                named(
                    "1",
                    "attachment; filename=\"=?utf-8?q?=C3=9Cbersicht?=.pdf\"",
                ),
                named("2", "attachment; filename=\"Übersicht.pdf\""),
                bare,
                file("4", "application/pdf", b"%PDF"),
            ],
        );
        let mut expected: Vec<_> = ["0", "1", "2", "3"]
            .map(|id| found(id, "Übersicht.pdf"))
            .into();
        expected.push(found("4", "Anhang"));
        assert_eq!(attachments(payload), expected);

        let only = named("", "attachment; filename=Plan.pdf");
        assert_eq!(attachments(only.clone()), [found("", "Plan.pdf")]);
        assert!(mail(only.clone()).has_attachments());
        assert_eq!(text(only), "");
    }

    #[test]
    fn an_attached_mail_keeps_its_text_to_itself() {
        let inner = with_header(
            part("1.0", "text/plain", b"Innen"),
            "Subject",
            "=?utf-8?q?Gr=C3=BC=C3=9Fe?=",
        );
        let mut attached = file("1", "message/rfc822", b"Subject: x\r\n\r\nInnen");
        attached["filename"] = json!("noname.eml");
        let with = |attached: &Value| {
            let own = part("0", "text/plain", b"Au\xc3\x9fen");
            multipart("", "mixed", &[own, attached.clone()])
        };
        assert_eq!(attachments(with(&attached)), [found("1", "noname.eml")]);
        attached["parts"] = json!([inner]);
        assert_eq!(attachments(with(&attached)), [found("1", "Grüße")]);
        assert_eq!(text(with(&attached)), "Außen");
        let mail = mail(with(&attached));
        assert_eq!(
            mail.root.layout().attachments[0].attachment().kind,
            AttachmentKind::Item
        );
    }

    #[test]
    fn broken_content_is_not_an_empty_text() {
        let broken = json!({ "mimeType": "text/plain", "body": { "size": 3, "data": "!!!" } });
        assert_eq!(mail(broken).body_at_hand(), None);
        let nowhere = json!({ "mimeType": "text/plain", "body": { "size": 3 } });
        assert_eq!(mail(nowhere).body_at_hand(), None);
    }

    #[test]
    fn numbers_of_parts_count_from_one_elsewhere() {
        assert_eq!(section("").as_deref(), Some("1"));
        assert_eq!(section("0.1.2").as_deref(), Some("1.2.3"));
        assert_eq!(section("x"), None);
    }
}
