//! Was eine Antwort oder Weiterleitung aus ihrer Bezugsmail übernimmt: Zitat samt Bildern,
//! Verweise und beim Weiterleiten die Anhänge.

use jiff::Timestamp;
use jiff::tz::TimeZone;

use super::is_plain_id;
use crate::db;
use crate::inline::{embedded_image_type, referenced_ids};
use crate::mail_header as header;
use crate::mail_structure::Part;
use crate::model::{
    Answers, AttachedFile, AttachmentKind, BodyType, ComposeKind, Message, MessageBody, Recipient,
    RemoteAttachment,
};
use crate::provider::{DeliveryError, OutgoingMail, ProviderError};
use crate::sync::outbox::{after_body_tag, as_html, escape_html, insert_above_quote};
use crate::texts;

/// Ein Postfach, aus dem Bezugsmails kommen.
pub(crate) trait Sources: Sync {
    /// Die Mail `id`; `None`, wenn es sie dort nicht mehr gibt. Für eine Weiterleitung wird
    /// jeder Anhang gebraucht, für eine Antwort nur, was das Zitat zeigt.
    fn source(
        &self,
        id: &str,
        is_forward: bool,
    ) -> impl Future<Output = Result<Option<impl SourceMail>, ProviderError>> + Send;
}

/// Eine Bezugsmail. Kann der Anbieter Teile einzeln liefern, holt er nur, wonach gefragt wird.
pub(crate) trait SourceMail: Send {
    /// Eigene Message-ID und die Verweise der Mail, siehe [`header::conversation`].
    fn conversation(
        &mut self,
    ) -> impl Future<Output = Result<(Option<String>, Vec<String>), ProviderError>> + Send;

    fn body(&mut self) -> impl Future<Output = Result<MessageBody, ProviderError>> + Send;

    fn attachments(&self) -> Vec<RemoteAttachment>;

    /// Inhalt eines Anhangs; `None`, wenn die Mail ihn nicht hat.
    fn attachment(
        &mut self,
        id: &str,
    ) -> impl Future<Output = Result<Option<Vec<u8>>, ProviderError>> + Send;
}

/// Eine Mail, die schon ganz da ist.
pub(crate) struct WholeMail {
    content: Vec<u8>,
    root: Part,
}

impl WholeMail {
    /// `None`, wenn `content` gar keine Mail ist.
    pub fn read(content: Vec<u8>) -> Option<Self> {
        let root = Part::of_mail(&content)?;
        Some(Self { content, root })
    }

    /// Nur wer den Schlüssel hat, kann sie lesen (OpenPGP oder S/MIME).
    pub fn is_encrypted(&self) -> bool {
        self.root.is_encrypted()
    }

    pub fn content(&self) -> &[u8] {
        &self.content
    }
}

impl SourceMail for WholeMail {
    async fn conversation(&mut self) -> Result<(Option<String>, Vec<String>), ProviderError> {
        Ok(header::conversation(&self.content))
    }

    async fn body(&mut self) -> Result<MessageBody, ProviderError> {
        Ok(self.root.layout().body(|part| part.cut(&self.content)))
    }

    fn attachments(&self) -> Vec<RemoteAttachment> {
        let layout = self.root.layout();
        layout.attachments.iter().map(|p| p.attachment()).collect()
    }

    async fn attachment(&mut self, id: &str) -> Result<Option<Vec<u8>>, ProviderError> {
        let part = self.root.find(id);
        Ok(part.map(|part| part.decode(part.cut(&self.content)).into_owned()))
    }
}

/// Was eine eigene Mail aus ihrer Bezugsmail übernimmt. Leer bei einer neuen Mail.
#[derive(Debug, Default)]
pub(super) struct Source {
    /// Ohne spitze Klammern.
    pub message_id: Option<String>,
    /// Worauf sich die Bezugsmail selbst bezieht, die älteste zuerst.
    pub references: Vec<String>,
    pub quoted_html: Option<String>,
    /// Bilder im Zitat und weitergeleitete Anhänge.
    pub files: Vec<AttachedFile>,
}

impl Source {
    /// Für einen übernommenen Entwurf, der sein Zitat schon im Text hat.
    pub fn of(answers: &Answers) -> Self {
        Self {
            message_id: answers.in_reply_to.clone(),
            references: answers.references.clone(),
            ..Self::default()
        }
    }
}

/// Holt alles vom Anbieter, was nicht schon lokal liegt. Das Zitat entsteht nur einmal und
/// bleibt danach am Eintrag der Outbox.
pub(super) async fn load(
    sources: &impl Sources,
    mail: &OutgoingMail<'_>,
) -> Result<Source, DeliveryError> {
    let OutgoingMail {
        db,
        account_id,
        entry,
    } = *mail;
    let is_forward = entry.kind == ComposeKind::Forward;
    let Some(id) = entry.source_message_id.as_deref() else {
        let reason = texts::provider::reply_without_source();
        return Err(ProviderError::Rejected(reason.to_owned()).into());
    };
    let local = db::get_message(db, account_id, id).await?;

    let mut found = sources.source(id, is_forward).await?;
    if found.is_none() && is_forward {
        // Ohne sie fehlten die Anhänge, und niemand merkte es.
        return Err(gone().into());
    }

    let mut source = Source::default();
    if let Some(found) = &mut found {
        (source.message_id, source.references) = found.conversation().await?;
    }
    if source.message_id.is_none() {
        let id = local
            .as_ref()
            .and_then(|m| m.internet_message_id.as_deref());
        source.message_id = id.map(|id| id.trim_matches(['<', '>']).to_owned());
    }

    let quoted = match &entry.quoted_html {
        Some(quoted) => quoted.clone(),
        None => {
            let body = match (db::message_body(db, account_id, id).await?, &mut found) {
                (Some(body), _) => body,
                (None, Some(found)) => found.body().await?,
                (None, None) => return Err(gone().into()),
            };
            let quoted = quote(&local.ok_or_else(gone)?, &body, &TimeZone::system());
            db::set_outbox_quoted(db, account_id, &entry.id, &quoted).await?;
            quoted
        }
    };

    if let Some(found) = &mut found {
        source.files = match files(found, &quoted, is_forward).await {
            // Seit eben gibt es sie nicht mehr. Für eine Antwort ist das wie vorhin schon.
            Err(ProviderError::NotFound(_)) if !is_forward => Vec::new(),
            result => result?,
        };
    }
    source.quoted_html = Some(quoted);
    Ok(source)
}

/// Die Bilder, die `html` zeigt, und auf Wunsch auch alle übrigen Anhänge der Mail.
pub(super) async fn files(
    mail: &mut impl SourceMail,
    html: &str,
    with_others: bool,
) -> Result<Vec<AttachedFile>, ProviderError> {
    let shown = referenced_ids(&MessageBody {
        content_type: BodyType::Html,
        content: html.to_owned(),
    });
    let mut files = Vec::new();
    for attachment in mail.attachments() {
        let image_type = embedded_image_type(&attachment, &shown);
        let content_id = attachment.content_id.filter(|id| is_plain_id(id));
        let (media_type, content_id) = match (image_type, content_id) {
            (Some(image_type), Some(id)) => (Some(image_type.to_owned()), Some(id)),
            _ if with_others => (attachment.content_type, None),
            _ => continue,
        };
        let content = mail.attachment(&attachment.id).await?;
        let mut name = attachment.name;
        if attachment.kind == AttachmentKind::Item && !name.ends_with(".eml") {
            name.push_str(".eml");
        }
        files.push(AttachedFile {
            name,
            media_type: media_type.unwrap_or_default(),
            content_id,
            content: content.ok_or_else(gone)?,
        });
    }
    Ok(files)
}

fn gone() -> ProviderError {
    ProviderError::NotFound(texts::mail::gone().to_owned())
}

/// Die Bezugsmail als Seite, mit Trennlinie und Angaben zu ihr darüber, wie es Outlook macht.
fn quote(source: &Message, body: &MessageBody, zone: &TimeZone) -> String {
    let people = |list: Option<&Vec<Recipient>>| {
        let list = list.into_iter().flatten();
        list.map(person).collect::<Vec<_>>().join("; ")
    };
    let sent_at = source.sent_at.as_ref().or(source.received_at.as_ref());
    let sent_at = sent_at.and_then(|at| at.parse::<Timestamp>().ok());
    let values = [
        source.from.as_ref().map(person).unwrap_or_default(),
        sent_at
            .map(|at| texts::mail::quoted_time(at.to_zoned_datetime(zone.clone()).datetime()))
            .unwrap_or_default(),
        people(source.to_recipients.as_ref()),
        people(source.cc_recipients.as_ref()),
        source.subject.clone().unwrap_or_default(),
    ];
    let lines: Vec<String> = texts::mail::quote_labels()
        .iter()
        .zip(&values)
        .filter(|(_, value)| !value.trim().is_empty())
        .map(|(label, value)| format!("<b>{label}:</b> {}", escape_html(value)))
        .collect();
    let head = format!("<hr><p>{}</p>", lines.join("<br>"));

    let html = without_charset(&as_html(body));
    let page = match after_body_tag(&html) {
        Some(_) => html,
        None => format!("<html><body>{html}</body></html>"),
    };
    insert_above_quote(&head, &page)
}

fn person(person: &Recipient) -> String {
    match (person.name.as_deref(), person.address.as_deref()) {
        (Some(name), Some(address)) if name != address => format!("{name} <{address}>"),
        (name, address) => address.or(name).unwrap_or_default().to_owned(),
    }
}

/// Die eigene Mail ist immer UTF-8; nennt die zitierte Seite in `<meta>` etwas anderes,
/// zeigten manche Programme falsche Umlaute.
pub(super) fn without_charset(html: &str) -> String {
    let lower = html.to_ascii_lowercase();
    let mut kept = String::with_capacity(html.len());
    let mut from = 0;
    for (start, _) in lower.match_indices("<meta") {
        let Some(len) = lower[start..].find('>') else {
            break;
        };
        let end = start + len + 1;
        if start >= from && lower[start..end].contains("charset") {
            kept.push_str(&html[from..start]);
            from = end;
        }
    }
    kept.push_str(&html[from..]);
    kept
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::tests_support::in_english_of;

    fn source() -> Message {
        let person = |name: &str, address: &str| Recipient {
            name: Some(name.into()),
            address: Some(address.into()),
        };
        Message {
            subject: Some("Plan <neu>".into()),
            from: Some(person("Bernd", "bernd@example.org")),
            to_recipients: Some(vec![
                person("Anna", "anna@example.org"),
                person("cara@example.org", "cara@example.org"),
            ]),
            cc_recipients: Some(Vec::new()),
            sent_at: Some("2026-12-25T09:05:00Z".into()),
            ..Message::default()
        }
    }

    fn body(content_type: BodyType, content: &str) -> MessageBody {
        MessageBody {
            content_type,
            content: content.into(),
        }
    }

    fn berlin() -> TimeZone {
        TimeZone::fixed(jiff::tz::offset(1))
    }

    #[test]
    fn the_quote_says_whose_mail_it_is() {
        let text = body(BodyType::Text, "1 < 2");
        assert_eq!(
            quote(&source(), &text, &berlin()),
            "<html><body><div><hr><p><b>Von:</b> Bernd &lt;bernd@example.org&gt;<br>\
             <b>Gesendet:</b> Freitag, 25. Dezember 2026 10:05<br>\
             <b>An:</b> Anna &lt;anna@example.org&gt;; cara@example.org<br>\
             <b>Betreff:</b> Plan &lt;neu&gt;</p></div>\
             <pre style=\"white-space: pre-wrap\">1 &lt; 2</pre></body></html>"
        );
        let _english = in_english_of("US");
        let english = quote(&source(), &text, &berlin());
        assert!(
            english.contains("<b>Sent:</b> Friday, December 25, 2026 10:05 AM<br><b>To:</b>"),
            "{english}"
        );
    }

    #[test]
    fn a_page_keeps_its_style_but_not_its_charset() {
        let page = "<HTML><head><META http-equiv=\"Content-Type\" content=\"text/html; \
                    charset=iso-8859-1\"><meta name=x><style>p{}</style></head>\
                    <BODY class=a><p>Hallo</p></BODY></HTML>";
        let quoted = quote(&source(), &body(BodyType::Html, page), &berlin());
        assert!(
            quoted.starts_with(
                "<HTML><head><meta name=x><style>p{}</style></head><BODY class=a><div><hr>"
            ),
            "{quoted}"
        );
        assert!(quoted.ends_with("</div><p>Hallo</p></BODY></HTML>"));
        assert_eq!(without_charset("<meta charset=x"), "<meta charset=x");
    }
}
