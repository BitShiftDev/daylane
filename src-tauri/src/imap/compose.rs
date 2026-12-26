//! Eigene Mails erzeugen. Ein Mailserver nimmt nur fertige Mails an: Was bei Microsoft der
//! Anbieter ergänzt (Zitat, Verweise, Anhänge einer Weiterleitung), kommt hier aus
//! [`super::source`].
//!
//! ```text
//! multipart/mixed           nur mit Anhängen
//! ├ multipart/alternative
//! │ ├ text/plain            derselbe Text ohne Gestaltung
//! │ └ multipart/related     nur mit Bildern im Text
//! │   ├ text/html
//! │   └ image/…
//! └ Anhänge
//! ```

use std::collections::HashSet;

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use mail_builder::MessageBuilder;
use mail_builder::headers::Header;
use mail_builder::headers::address::Address;
use mail_builder::headers::content_type::ContentType;
use mail_builder::headers::date::Date;
use mail_builder::headers::message_id::MessageId;
use mail_builder::mime::{BodyPart, MimePart};
use sha2::{Digest, Sha256};

use super::ImapMailbox;
use super::source::{self, Source};
use crate::auth::AuthError;
use crate::db::{self, OutboxEntry};
use crate::model::{Account, AttachedFile, ComposeKind, Recipient};
use crate::provider::{DeliveryError, OutgoingMail, ProviderError};
use crate::sync::outbox::{after_body_tag, insert_above_quote};
use crate::text::html_to_lines;
use crate::texts;

/// Rahmen für eine Mail ohne Zitat.
const EMPTY_PAGE: &str = "<html><body></body></html>";

/// So viele Verweise stehen höchstens in einer Mail: der älteste, denn mit ihm begann die
/// Unterhaltung, und die neuesten.
const MAX_REFERENCES: usize = 50;

/// Eine Zeile darf nach RFC 5322 höchstens so lang sein.
const MAX_LINE: usize = 998;

const ATTACHED_MAIL: &str = "message/rfc822";
const UNKNOWN_TYPE: &str = "application/octet-stream";

/// Eine fertige Mail, wie sie an den Server geht.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadyMail {
    /// Mit spitzen Klammern, wie im Datenmodell. Bei jedem Versuch dieselbe.
    pub message_id: String,
    /// Adresse, von der die Mail kommt.
    pub sender: String,
    /// Adressen aller Empfänger, auch der Blindkopien, jede einmal.
    pub recipients: Vec<String>,
    /// Was hinausgeht. Von Blindkopien steht darin nichts.
    pub content: Vec<u8>,
    /// Kopfzeile mit den Blindkopien; leer, wenn es keine gibt.
    blind_copies: Vec<u8>,
}

impl ReadyMail {
    /// Dieselbe Mail für das eigene Postfach; nur hier stehen die Blindkopien.
    pub fn own_copy(&self) -> Vec<u8> {
        [&self.blind_copies[..], &self.content].concat()
    }
}

/// Wofür eine Mail entsteht.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Form {
    Outgoing,
    /// Ein Stand (`revision`) des Entwurfs. Unfertiges ist erlaubt.
    Draft(i64),
}

impl ImapMailbox {
    /// Erzeugt die Mail aus der Outbox, mit `sent_at` (Sekunden seit 1970) als Datum. Bei
    /// Antworten und Weiterleitungen holt Daylane dafür die Bezugsmail vom Server.
    pub async fn compose(
        &self,
        mail: &OutgoingMail<'_>,
        sent_at: i64,
    ) -> Result<ReadyMail, DeliveryError> {
        self.compose_as(mail, Form::Outgoing, sent_at).await
    }

    /// Wie [`Self::compose`], aber für „Entwürfe“ statt zum Senden.
    pub(super) async fn compose_draft(
        &self,
        mail: &OutgoingMail<'_>,
        written_at: i64,
    ) -> Result<ReadyMail, DeliveryError> {
        let form = Form::Draft(mail.entry.revision);
        self.compose_as(mail, form, written_at).await
    }

    async fn compose_as(
        &self,
        mail: &OutgoingMail<'_>,
        form: Form,
        sent_at: i64,
    ) -> Result<ReadyMail, DeliveryError> {
        let account = db::get_account(mail.db, mail.account_id)
            .await?
            .ok_or(ProviderError::Auth(AuthError::ReauthRequired))?;
        let source = match mail.entry.kind {
            ComposeKind::New => mail
                .entry
                .answers
                .as_ref()
                .map(Source::of)
                .unwrap_or_default(),
            _ => source::load(self, mail).await?,
        };
        let own = own_files(mail).await?;
        Ok(build(&account, mail.entry, form, own, source, sent_at)?)
    }
}

async fn own_files(mail: &OutgoingMail<'_>) -> sqlx::Result<Vec<AttachedFile>> {
    let OutgoingMail {
        db,
        account_id,
        entry,
    } = *mail;
    let goes_along = mail.goes_along();
    let mut files = Vec::new();
    for attachment in db::outbox_attachments(db, account_id, &entry.id).await? {
        if !goes_along(&attachment) {
            continue;
        }
        let size = attachment.size as u64;
        let content =
            db::attachment_chunk(db, account_id, &entry.id, &attachment.id, 0, size).await?;
        files.push(AttachedFile {
            name: attachment.name,
            media_type: attachment.content_type,
            content_id: attachment.content_id,
            content,
        });
    }
    Ok(files)
}

fn build(
    account: &Account,
    entry: &OutboxEntry,
    form: Form,
    own: Vec<AttachedFile>,
    source: Source,
    sent_at: i64,
) -> Result<ReadyMail, ProviderError> {
    let content = &entry.content;
    let from = Person::new(account.display_name.as_deref(), &account.email)?;
    let [to, cc, bcc] = [&content.to, &content.cc, &content.bcc].map(|list| people(list, form));
    let (to, cc, bcc) = (to?, cc?, bcc?);

    let mut seen = HashSet::new();
    let recipients = [&to, &cc, &bcc].into_iter().flatten();
    let recipients = recipients
        .map(|person| person.address.clone())
        .filter(|address| seen.insert(address.to_lowercase()))
        .collect();

    let message_id = message_id(entry, form, &from.address);
    let mut mail = MessageBuilder::new()
        .message_id(message_id.clone())
        .date(Date::new(sent_at))
        .from(from.write())
        .subject(one_line(&content.subject));
    if !to.is_empty() {
        mail = mail.to(list(&to));
    } else if form == Form::Outgoing && cc.is_empty() && !bcc.is_empty() {
        // Ganz ohne Empfänger halten manche Server eine Mail für kaputt oder für Spam.
        let nobody = Address::new_group(Some("undisclosed-recipients"), Vec::new());
        mail = mail.to(nobody);
    }
    if !cc.is_empty() {
        mail = mail.cc(list(&cc));
    }
    let mut blind_copies = Vec::new();
    if !bcc.is_empty() {
        blind_copies.extend_from_slice(b"Bcc: ");
        list(&bcc).write_header(&mut blind_copies, "Bcc: ".len());
    }

    let own_id = source.message_id.filter(|id| is_plain_id(id));
    // Eine Weiterleitung gehört zur Unterhaltung, beantwortet aber niemanden.
    if let Some(id) = &own_id
        && entry.kind != ComposeKind::Forward
    {
        mail = mail.in_reply_to(id.clone());
    }
    let references = references(source.references, own_id);
    if !references.is_empty() {
        mail = mail.references(MessageId::from(references));
    }

    let html = match &source.quoted_html {
        Some(quoted) => insert_above_quote(&content.body_html, quoted),
        // Ein Entwurf aus einem anderen Programm, an dessen Text niemand etwas geändert hat.
        None if after_body_tag(&content.body_html).is_some() => content.body_html.clone(),
        None => insert_above_quote(&content.body_html, EMPTY_PAGE),
    };
    let files = own.into_iter().chain(source.files);
    let mut output = Vec::new();
    mail.body(body(&html, files)).serialize(&mut output);
    Ok(ReadyMail {
        message_id: format!("<{message_id}>"),
        sender: from.address,
        recipients,
        content: output,
        blind_copies,
    })
}

// ---------- Kopf ----------

/// Die Message-ID, unter der die Mail hinausgeht oder schon hinausging, mit spitzen Klammern.
pub(super) fn outgoing_id(account: &Account, entry: &OutboxEntry) -> Result<String, ProviderError> {
    any_id(account, entry, Form::Outgoing)
}

/// Die Message-ID, unter der der Stand `revision` in „Entwürfe“ liegt. Jeder hat eine eigene,
/// und die Mail, die hinausgeht, noch eine andere: Manche Server, etwa Gmail, halten zwei Mails
/// mit derselben für eine und behielten den alten Stand.
pub(super) fn draft_id(
    account: &Account,
    entry: &OutboxEntry,
    revision: i64,
) -> Result<String, ProviderError> {
    any_id(account, entry, Form::Draft(revision))
}

fn any_id(account: &Account, entry: &OutboxEntry, form: Form) -> Result<String, ProviderError> {
    let sender = ascii_address(account.email.trim())?;
    Ok(format!("<{}>", message_id(entry, form, &sender)))
}

/// Bleibt für einen Eintrag der Outbox gleich, ohne ihn zu verraten. `created_at` gehört
/// dazu, falls unter derselben ID später noch einmal eine Mail entsteht: Zwei Mails mit
/// derselben Message-ID gelten vielen Servern als eine.
fn message_id(entry: &OutboxEntry, form: Form, sender: &str) -> String {
    let mut about = format!("{}\n{}", entry.id, entry.created_at);
    if let Form::Draft(revision) = form {
        about.push_str(&format!("\n{revision}"));
    }
    let digest = Sha256::digest(about);
    let domain = sender.rsplit('@').next().unwrap_or_default();
    format!("{}@{domain}", URL_SAFE_NO_PAD.encode(&digest[..18]))
}

struct Person {
    name: Option<String>,
    address: String,
}

impl Person {
    fn new(name: Option<&str>, address: &str) -> Result<Self, ProviderError> {
        let name = name.map(one_line);
        Ok(Self {
            name: name.filter(|name| !name.is_empty() && name != address),
            address: ascii_address(address.trim())?,
        })
    }

    fn write(&self) -> Address<'static> {
        Address::new_address(self.name.clone(), self.address.clone())
    }
}

fn people(recipients: &[Recipient], form: Form) -> Result<Vec<Person>, ProviderError> {
    let people = recipients
        .iter()
        .map(|r| Person::new(r.name.as_deref(), r.address.as_deref().unwrap_or_default()));
    match form {
        Form::Outgoing => people.collect(),
        // Eine Adresse, die sich nicht schreiben lässt, steht vorerst nur im lokalen Entwurf.
        // Beim Senden erfährt der Nutzer davon.
        Form::Draft(_) => Ok(people.filter_map(Result::ok).collect()),
    }
}

fn list(people: &[Person]) -> Address<'static> {
    Address::new_list(people.iter().map(Person::write).collect())
}

/// Umlaute in der Domain haben eine Schreibweise, die jeder Server versteht; vor dem `@`
/// gibt es keine.
fn ascii_address(address: &str) -> Result<String, ProviderError> {
    let written = address.rsplit_once('@').and_then(|(name, domain)| {
        let domain = match domain.is_ascii() {
            true => domain.to_owned(),
            false => url::Host::parse(domain).ok()?.to_string(),
        };
        // Ein Umbruch oder eine Klammer finge im Kopf etwas Neues an.
        let fits = |part: &str| {
            let fits = |c: char| c.is_ascii_graphic() && !matches!(c, '<' | '>' | ',' | ';');
            !part.is_empty() && part.chars().all(fits)
        };
        (fits(name) && fits(&domain)).then(|| format!("{name}@{domain}"))
    });
    written.ok_or_else(|| ProviderError::Rejected(texts::common::invalid_address(address)))
}

/// Eine Kopfzeile hat keine Umbrüche. Im Betreff einer Bezugsmail können sie vorkommen.
fn one_line(text: &str) -> String {
    text.replace(char::is_control, " ").trim().to_owned()
}

/// Ob sich eine Message-ID oder Content-ID unverändert schreiben lässt. Was in fremden
/// Mails steht, hält sich nicht immer an die Regeln.
pub(super) fn is_plain_id(id: &str) -> bool {
    let fits = |c: char| c.is_ascii_graphic() && !matches!(c, '<' | '>');
    !id.is_empty() && id.len() <= 900 && id.chars().all(fits)
}

/// Verweise auf die Unterhaltung, der auf die Bezugsmail zuletzt.
fn references(earlier: Vec<String>, own_id: Option<String>) -> Vec<String> {
    let mut references = earlier;
    references.retain(|id| is_plain_id(id) && Some(id) != own_id.as_ref());
    references.extend(own_id);
    if references.len() > MAX_REFERENCES {
        references.drain(1..=references.len() - MAX_REFERENCES);
    }
    references
}

// ---------- Text und Dateien ----------

fn body(html: &str, files: impl Iterator<Item = AttachedFile>) -> MimePart<'static> {
    // Nullzeichen und einzelne Wagenrückläufe darf ein Text nicht enthalten.
    let html = html
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\0', "");
    let (images, attachments): (Vec<AttachedFile>, Vec<AttachedFile>) =
        files.partition(|file| file.content_id.is_some());

    let text = MimePart::new("text/plain", html_to_lines(&html));
    let mut shown = MimePart::new("text/html", html);
    if !images.is_empty() {
        let related = ContentType::new("multipart/related").attribute("type", "text/html");
        shown = with_files(related, shown, images);
    }
    let body = MimePart::new("multipart/alternative", vec![text, shown]);
    if attachments.is_empty() {
        body
    } else {
        with_files(ContentType::new("multipart/mixed"), body, attachments)
    }
}

fn with_files(
    content_type: ContentType<'static>,
    first: MimePart<'static>,
    files: Vec<AttachedFile>,
) -> MimePart<'static> {
    let parts: Vec<_> = [first]
        .into_iter()
        .chain(files.into_iter().map(AttachedFile::write))
        .collect();
    MimePart::new(content_type, parts)
}

impl AttachedFile {
    fn write(self) -> MimePart<'static> {
        let mut media_type = media_type(&self.media_type);
        // Eine angehängte Mail muss unverändert in der Mail stehen (RFC 2046). Lässt sie
        // sich so nicht verschicken, geht sie als Datei mit.
        if media_type == ATTACHED_MAIL && !is_seven_bit(&self.content) {
            media_type = UNKNOWN_TYPE.to_owned();
        }
        let is_mail = media_type == ATTACHED_MAIL;
        let is_utf8_text = media_type.starts_with("text/")
            && !self.content.is_ascii()
            && std::str::from_utf8(&self.content).is_ok();
        let mut content_type = ContentType::new(media_type);
        if is_utf8_text {
            content_type = content_type.attribute("charset", "utf-8");
        }
        let disposition = match self.content_id {
            Some(_) => "inline",
            None => "attachment",
        };
        // Die Kodierung steht hier fest: `mail-builder` wählte für Textdateien selbst eine
        // und veränderte dabei einzelne Zeichen.
        let (encoding, content) = match is_mail {
            true => ("7bit", self.content),
            false => ("base64", base64_lines(&self.content)),
        };
        let part = MimePart::new(content_type, BodyPart::Binary(content.into()))
            .header(
                "Content-Disposition",
                ContentType::new(disposition).attribute("filename", self.name),
            )
            .transfer_encoding(encoding);
        match self.content_id {
            Some(id) => part.cid(id),
            None => part,
        }
    }
}

fn base64_lines(content: &[u8]) -> Vec<u8> {
    // 57 Bytes ergeben eine Zeile mit 76 Zeichen.
    let mut lines = String::with_capacity(content.len() / 57 * 78 + 80);
    for line in content.chunks(57) {
        STANDARD.encode_string(line, &mut lines);
        lines.push_str("\r\n");
    }
    lines.into_bytes()
}

/// Nur die Art ohne weitere Angaben, etwa `text/plain`. Sie kommt vom Browser oder aus
/// einer fremden Mail; ist sie nicht zu gebrauchen, ist die Datei eben irgendeine.
fn media_type(declared: &str) -> String {
    let declared = declared.split(';').next().unwrap_or_default().trim();
    let is_token = |part: &str| {
        let fits = |c: char| c.is_ascii_alphanumeric() || "!#$&-^_.+".contains(c);
        !part.is_empty() && part.chars().all(fits)
    };
    let media_type = declared.to_ascii_lowercase();
    match media_type.split_once('/') {
        Some((kind, name)) if is_token(kind) && is_token(name) && kind != "multipart" => media_type,
        _ => UNKNOWN_TYPE.to_owned(),
    }
}

/// Ob `content` ohne Kodierung durch jeden Mailserver kommt.
fn is_seven_bit(content: &[u8]) -> bool {
    content.split_inclusive(|byte| *byte == b'\n').all(|line| {
        let text = line.strip_suffix(b"\r\n").unwrap_or(line);
        let fits = |byte: &u8| byte.is_ascii() && !matches!(byte, 0 | b'\r' | b'\n');
        text.len() <= MAX_LINE && text.iter().all(fits)
    })
}

#[cfg(test)]
mod tests {
    use super::super::header::Header as Read;
    use super::super::structure::Part;
    use super::*;
    use crate::db::OutboxStatus;
    use crate::model::{BodyType, DraftContent, Message, RemoteAttachment};

    const SENT_AT: i64 = 1_798_189_200; // 2026-12-25T09:00:00Z

    fn person(name: &str, address: &str) -> Recipient {
        Recipient {
            name: (!name.is_empty()).then(|| name.to_owned()),
            address: Some(address.to_owned()),
        }
    }

    fn entry(kind: ComposeKind, body: &str) -> OutboxEntry {
        OutboxEntry {
            id: "o-1".into(),
            kind,
            source_message_id: None,
            content: DraftContent {
                subject: "Grüße aus Köln".into(),
                to: vec![person("Müller, Bernd", "bernd@example.org")],
                cc: Vec::new(),
                bcc: Vec::new(),
                body_html: body.into(),
            },
            quoted_html: None,
            remote_draft_id: None,
            send_attempted: false,
            accepted: false,
            status: OutboxStatus::Queued,
            attempts: 0,
            last_error: None,
            created_at: "2026-12-25T08:59:00.000Z".into(),
            next_attempt_at: String::new(),
            revision: 0,
            uploaded_revision: 0,
            draft_attempt: None,
            answers: None,
            updated_at: String::new(),
        }
    }

    fn account() -> Account {
        Account {
            id: "acc-1".into(),
            email: "anna@example.org".into(),
            display_name: Some("Anna Ångström".into()),
        }
    }

    fn file(name: &str, media_type: &str, content: &[u8]) -> AttachedFile {
        AttachedFile {
            name: name.into(),
            media_type: media_type.into(),
            content_id: None,
            content: content.into(),
        }
    }

    fn image(id: &str) -> AttachedFile {
        AttachedFile {
            content_id: Some(id.into()),
            ..file("bild.png", "image/png", b"\x89PNG\0\r\n")
        }
    }

    fn built(entry: &OutboxEntry, own: Vec<AttachedFile>, source: Source) -> ReadyMail {
        build(&account(), entry, Form::Outgoing, own, source, SENT_AT).unwrap()
    }

    /// Die Mail, wie Daylane sie beim Empfänger läse: Kopf, Text und Anhänge mit Inhalt.
    fn read(mail: &[u8]) -> (Message, String, Vec<(RemoteAttachment, Vec<u8>)>) {
        for line in mail.split(|b| *b == b'\n') {
            assert!(line.len() <= MAX_LINE + 1 && line.is_ascii());
        }
        let mut message = Message::default();
        Read::read(mail).fill(&mut message);
        let root = Part::of_mail(mail).unwrap();
        let layout = root.layout();
        let body = layout.body(|part| part.cut(mail));
        assert_eq!(body.content_type, BodyType::Html);
        let files = layout.attachments.iter();
        let files = files
            .map(|part| {
                let content = part.decode(part.cut(mail)).into_owned();
                (part.attachment(), content)
            })
            .collect();
        (message, body.content, files)
    }

    fn text(mail: &ReadyMail) -> String {
        String::from_utf8(mail.content.clone()).unwrap()
    }

    #[test]
    fn a_new_mail_says_who_wrote_what_to_whom() {
        let mail = built(
            &entry(ComposeKind::New, "<p>Schöne Grüße</p>"),
            vec![],
            Source::default(),
        );
        let (message, html, files) = read(&mail.content);
        assert_eq!(message.subject.as_deref(), Some("Grüße aus Köln"));
        assert_eq!(
            message.from,
            Some(person("Anna Ångström", "anna@example.org"))
        );
        assert_eq!(
            message.to_recipients,
            Some(vec![person("Müller, Bernd", "bernd@example.org")])
        );
        assert_eq!(message.sent_at.as_deref(), Some("2026-12-25T09:00:00Z"));
        assert_eq!(message.internet_message_id, Some(mail.message_id.clone()));
        assert_eq!(
            html,
            "<html><body><div><p>Schöne Grüße</p></div></body></html>"
        );
        assert!(files.is_empty());

        let source = text(&mail);
        assert!(source.contains("text/plain") && source.contains("multipart/alternative"));
        for absent in [
            "In-Reply-To",
            "References",
            "Bcc",
            "\nCc",
            "multipart/mixed",
        ] {
            assert!(!source.contains(absent), "{absent}");
        }
    }

    #[test]
    fn the_message_id_stays_and_gives_nothing_away() {
        let first = entry(ComposeKind::New, "eins");
        let id = |entry: &OutboxEntry| built(entry, vec![], Source::default()).message_id;
        let later = OutboxEntry {
            attempts: 3,
            ..entry(ComposeKind::New, "zwei")
        };
        assert_eq!(id(&first), id(&later));
        assert!(id(&first).ends_with("@example.org>") && !id(&first).contains("o-1"));
        let other = OutboxEntry {
            id: "o-2".into(),
            ..first.clone()
        };
        let again = OutboxEntry {
            created_at: "2026-12-26T08:59:00.000Z".into(),
            ..first.clone()
        };
        assert_ne!(id(&first), id(&other));
        assert_ne!(id(&first), id(&again));
    }

    #[test]
    fn a_draft_may_be_unfinished_and_every_version_has_its_own_id() {
        let mut entry = entry(ComposeKind::New, "Hallo");
        entry.content.to = vec![
            person("Jörg", "jörg@example.org"),
            person("", "bernd@example.org"),
        ];
        entry.content.bcc = vec![person("", "doris@example.org")];
        let draft = |entry: &OutboxEntry, revision| {
            let form = Form::Draft(revision);
            build(&account(), entry, form, vec![], Source::default(), SENT_AT).unwrap()
        };
        let first = draft(&entry, 1);
        assert_eq!(first.recipients, ["bernd@example.org", "doris@example.org"]);
        assert_eq!(first.message_id, draft(&entry, 1).message_id);
        assert_eq!(first.message_id, draft_id(&account(), &entry, 1).unwrap());

        entry.content.to.clear();
        let second = draft(&entry, 2);
        assert!(!text(&second).contains("undisclosed"));
        let outgoing = outgoing_id(&account(), &entry).unwrap();
        let ids = HashSet::from([first.message_id, second.message_id, outgoing]);
        assert_eq!(ids.len(), 3);
    }

    #[test]
    fn only_the_own_copy_names_blind_copies() {
        let mut entry = entry(ComposeKind::New, "Hallo");
        entry.content.cc = vec![
            person("", "Bernd@example.org"),
            person("", "cara@example.org"),
        ];
        entry.content.bcc = vec![person("Doris Dünn", "doris@example.org")];
        let mail = built(&entry, vec![], Source::default());
        assert_eq!(
            mail.recipients,
            ["bernd@example.org", "cara@example.org", "doris@example.org"]
        );
        assert!(!text(&mail).to_lowercase().contains("doris"));
        assert!(!text(&mail).contains("Bcc"));

        let copy = String::from_utf8(mail.own_copy()).unwrap();
        assert!(copy.starts_with("Bcc: ") && copy.contains("<doris@example.org>\r\n"));
        assert!(copy.ends_with(&text(&mail)));
        assert_eq!(read(copy.as_bytes()), read(&mail.content));

        // Nur Blindkopien.
        entry.content.to.clear();
        entry.content.cc.clear();
        let mail = built(&entry, vec![], Source::default());
        assert!(text(&mail).contains("undisclosed-recipients\":;\r\n"));
        assert_eq!(mail.recipients, ["doris@example.org"]);
    }

    #[test]
    fn pictures_and_files_arrive_as_they_are() {
        let long_name = format!("Übersicht {}.txt", "sehr lang ".repeat(12));
        let latin1 = b"Gr\xfc\xdfe\n\0\rEnde";
        let own = vec![
            file(
                &long_name,
                "text/plain;charset=x",
                "Zeile\nnächste\r\n".as_bytes(),
            ),
            image("own@daylane"),
            file("alt.txt", "text/plain", latin1),
            file("leer.bin", "kein typ", b""),
        ];
        let source = Source {
            files: vec![image("logo@quote")],
            ..Source::default()
        };
        let entry = entry(ComposeKind::New, "<img src=\"cid:own@daylane\">");
        let mail = built(&entry, own, source);
        let (_, html, files) = read(&mail.content);
        assert!(html.contains("cid:own@daylane"));
        let found: Vec<_> = files
            .iter()
            .map(|(a, content)| {
                let id = a.content_id.as_deref();
                (
                    &a.name[..],
                    a.content_type.as_deref().unwrap(),
                    id,
                    &content[..],
                )
            })
            .collect();
        let png = &b"\x89PNG\0\r\n"[..];
        assert_eq!(
            found,
            [
                ("bild.png", "image/png", Some("own@daylane"), png),
                ("bild.png", "image/png", Some("logo@quote"), png),
                (
                    long_name.as_str(),
                    "text/plain",
                    None,
                    "Zeile\nnächste\r\n".as_bytes()
                ),
                ("alt.txt", "text/plain", None, latin1),
                ("leer.bin", UNKNOWN_TYPE, None, b""),
            ]
        );
        assert_eq!(text(&mail).matches("charset=\"utf-8\"").count(), 3);
    }

    #[test]
    fn an_attached_mail_stays_one_if_every_server_takes_it() {
        let plain = b"Subject: Innen\r\n\r\nHallo\r\n";
        let umlaut = "Subject: Innen\r\n\r\nGrüße\r\n".as_bytes();
        let own = vec![
            file("a.eml", ATTACHED_MAIL, plain),
            file("b.eml", ATTACHED_MAIL, umlaut),
            file("c.eml", ATTACHED_MAIL, b"Subject: Innen\n\nnur LF"),
        ];
        let mail = built(&entry(ComposeKind::New, "x"), own, Source::default());
        let (_, _, files) = read(&mail.content);
        let types: Vec<_> = files
            .iter()
            .map(|(a, _)| a.content_type.as_deref())
            .collect();
        assert_eq!(
            types,
            [Some(ATTACHED_MAIL), Some(UNKNOWN_TYPE), Some(UNKNOWN_TYPE)]
        );
        assert_eq!(files[0].1, plain);
        assert_eq!(files[1].1, umlaut);
    }

    #[test]
    fn a_reply_names_the_conversation_and_a_forward_answers_nobody() {
        let source = || Source {
            message_id: Some("3@example.org".into()),
            references: [
                "1@example.org",
                "3@example.org",
                "kaputte id",
                "2@example.org",
            ]
            .map(str::to_owned)
            .into(),
            ..Source::default()
        };
        let reply = text(&built(&entry(ComposeKind::Reply, "Ja"), vec![], source()));
        assert!(reply.contains("In-Reply-To: <3@example.org>\r\n"));
        let references = "References: <1@example.org> <2@example.org> <3@example.org>\r\n";
        assert!(reply.contains(references), "{reply}");
        let forward = text(&built(&entry(ComposeKind::Forward, "Da"), vec![], source()));
        assert!(forward.contains(references) && !forward.contains("In-Reply-To"));

        let many = (0..200).map(|n| format!("{n}@example.org")).collect();
        let kept = references_of(many, "neu@example.org");
        assert_eq!(kept.len(), MAX_REFERENCES);
        assert_eq!(kept[..2], ["0@example.org", "152@example.org"]);
        assert_eq!(kept.last().unwrap(), "neu@example.org");
    }

    fn references_of(earlier: Vec<String>, own_id: &str) -> Vec<String> {
        references(earlier, Some(own_id.to_owned()))
    }

    #[test]
    fn nothing_from_outside_adds_a_header() {
        let evil = "x\r\nBcc: boese@example.org\r\n\r\nText";
        let mut entry = entry(ComposeKind::Reply, evil);
        entry.content.subject = evil.into();
        entry.content.to[0].name = Some(evil.into());
        let own = vec![AttachedFile {
            content_id: Some("a@b".into()),
            ..file(evil, evil, b"")
        }];
        let source = Source {
            message_id: Some(evil.into()),
            references: vec![evil.into()],
            ..Source::default()
        };
        let mail = text(&built(&entry, own, source));
        let (head, _) = mail.split_once("\r\n\r\n").unwrap();
        for line in mail.lines().take_while(|line| !line.starts_with("--")) {
            assert!(!line.starts_with("Bcc"), "{mail}");
        }
        assert!(head.contains("MIME-Version") && !head.contains("References"));
        assert!(!mail.contains("filename=\"x\r\n"));
    }

    #[test]
    fn addresses_with_umlauts_only_work_in_the_domain() {
        assert_eq!(
            ascii_address("info@müller.example").unwrap(),
            "info@xn--mller-kva.example"
        );
        for bad in [
            "jörg@example.org",
            "@example.org",
            "anna",
            "",
            "anna@example.org\r\nBcc: bernd@example.org",
            "anna\n@example.org",
            "anna@example.org>",
        ] {
            assert!(
                matches!(ascii_address(bad), Err(ProviderError::Rejected(_))),
                "{bad}"
            );
        }
    }
}
