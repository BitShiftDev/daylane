//! Einen Entwurf aus dem Postfach so lesen, dass er sich fortsetzen lässt.

use super::source::{SourceMail, WholeMail, files, without_charset};
use crate::mail_header::{self as header, Header};
use crate::model::{BodyType, DraftRest, Message, MessageBody, RemoteDraftContent};
use crate::provider::ProviderError;
use crate::sync::outbox::escape_html;
use crate::texts;

/// Der Entwurf aus der ganzen Mail, mit Anhängen und Verweisen: Der nächste Stand ersetzt sie,
/// und was Daylane nicht kennt, ginge verloren. Ob sie noch ein Entwurf ist, weiß der Anbieter.
pub(crate) async fn read(
    mut mail: WholeMail,
    is_draft: bool,
) -> Result<RemoteDraftContent, ProviderError> {
    if mail.is_encrypted() {
        let reason = texts::mail::draft_encrypted();
        return Err(ProviderError::Rejected(reason.to_owned()));
    }
    let mut header = Header::read(mail.content());
    let answers = header::answers(mail.content());
    let html = editable(&mail.body().await?);
    let files = files(&mut mail, &html, true).await?;

    let bcc = std::mem::take(&mut header.bcc);
    let mut message = Message::default();
    header.fill(&mut message);
    Ok(RemoteDraftContent {
        subject: message.subject,
        to: message.to_recipients.unwrap_or_default(),
        cc: message.cc_recipients.unwrap_or_default(),
        bcc,
        body: MessageBody {
            content_type: BodyType::Html,
            content: html,
        },
        is_draft,
        rest: Some(DraftRest {
            files,
            answers,
            gmail: None,
        }),
    })
}

/// Der Text für den Editor. Reiner Text behält seine Zeilen; als `<pre>` wäre er dort Code.
fn editable(body: &MessageBody) -> String {
    match body.content_type {
        BodyType::Html => without_charset(&body.content),
        BodyType::Text => {
            let lines: Vec<String> = body.content.trim_end().lines().map(escape_html).collect();
            match lines.is_empty() {
                true => String::new(),
                false => format!("<p>{}</p>", lines.join("<br>")),
            }
        }
    }
}
