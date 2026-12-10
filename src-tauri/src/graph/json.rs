//! Umwandlung von Graph-JSON in das Datenmodell.
//!
//! Format einer Delta-Seite:
//! `{"value": [...], "@odata.nextLink": "..."}` oder `{"value": [...], "@odata.deltaLink": "..."}`.
//! Entfernte Einträge tragen nur `id` und `@removed`.

use serde::Deserialize;
use serde::de::DeserializeOwned;

use super::ProviderError;
use crate::model::{BodyType, Change, MailFolder, Message, MessageBody, Next, Page, Recipient};

#[derive(Deserialize)]
struct RawPage {
    value: Vec<serde_json::Value>,
    #[serde(rename = "@odata.nextLink")]
    next_link: Option<String>,
    #[serde(rename = "@odata.deltaLink")]
    delta_link: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GraphMailFolder {
    id: String,
    parent_folder_id: Option<String>,
    display_name: Option<String>,
    is_hidden: Option<bool>,
    child_folder_count: Option<i64>,
    total_item_count: Option<i64>,
    unread_item_count: Option<i64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GraphMessage {
    id: String,
    conversation_id: Option<String>,
    internet_message_id: Option<String>,
    subject: Option<String>,
    body_preview: Option<String>,
    from: Option<GraphRecipient>,
    to_recipients: Option<Vec<GraphRecipient>>,
    cc_recipients: Option<Vec<GraphRecipient>>,
    received_date_time: Option<String>,
    sent_date_time: Option<String>,
    is_read: Option<bool>,
    is_draft: Option<bool>,
    has_attachments: Option<bool>,
    importance: Option<String>,
    flag: Option<GraphFlag>,
    categories: Option<Vec<String>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GraphRecipient {
    email_address: GraphEmailAddress,
}

#[derive(Deserialize)]
struct GraphEmailAddress {
    name: Option<String>,
    address: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GraphFlag {
    flag_status: Option<String>,
}

#[derive(Deserialize)]
struct GraphBodyEnvelope {
    body: GraphBody,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GraphBody {
    content_type: String,
    #[serde(default)]
    content: String,
}

#[derive(Deserialize)]
struct ErrorBody {
    error: ErrorDetail,
}

#[derive(Deserialize)]
struct ErrorDetail {
    #[serde(default)]
    code: String,
    #[serde(default)]
    message: String,
}

impl From<GraphRecipient> for Recipient {
    fn from(r: GraphRecipient) -> Self {
        Recipient {
            name: r.email_address.name,
            address: r.email_address.address,
        }
    }
}

fn recipients(list: Option<Vec<GraphRecipient>>) -> Option<Vec<Recipient>> {
    list.map(|l| l.into_iter().map(Recipient::from).collect())
}

pub fn parse_mail_folders_page(body: &str) -> Result<Page<MailFolder>, ProviderError> {
    parse_page(body, |f: GraphMailFolder| MailFolder {
        id: f.id,
        parent_id: f.parent_folder_id,
        display_name: f.display_name,
        is_hidden: f.is_hidden,
        child_count: f.child_folder_count,
        total_count: f.total_item_count,
        unread_count: f.unread_item_count,
    })
}

/// `folder_id` ist der Ordner, dessen Delta abgefragt wurde. Er gilt statt
/// `parentFolderId`, weil eine Seite nur Mails dieses Ordners beschreibt.
pub fn parse_messages_page(body: &str, folder_id: &str) -> Result<Page<Message>, ProviderError> {
    parse_page(body, |m: GraphMessage| Message {
        id: m.id,
        folder_id: folder_id.to_owned(),
        conversation_id: m.conversation_id,
        internet_message_id: m.internet_message_id,
        subject: m.subject,
        body_preview: m.body_preview,
        from: m.from.map(Recipient::from),
        to_recipients: recipients(m.to_recipients),
        cc_recipients: recipients(m.cc_recipients),
        received_at: m.received_date_time,
        sent_at: m.sent_date_time,
        is_read: m.is_read,
        is_draft: m.is_draft,
        has_attachments: m.has_attachments,
        importance: m.importance,
        flag_status: m.flag.and_then(|f| f.flag_status),
        categories: m.categories,
    })
}

/// Liest den Text aus `{"body": {"contentType": "html", "content": "…"}}`.
pub fn parse_message_body(body: &str) -> Result<MessageBody, ProviderError> {
    let envelope: GraphBodyEnvelope = serde_json::from_str(body).map_err(invalid)?;
    let content_type = BodyType::parse(&envelope.body.content_type).ok_or_else(|| {
        ProviderError::InvalidResponse(format!(
            "Unbekanntes Textformat: {}",
            envelope.body.content_type
        ))
    })?;
    Ok(MessageBody {
        content_type,
        content: envelope.body.content,
    })
}

/// Liest `error.code` und `error.message` aus einer Fehlerantwort; leer, wenn nicht lesbar.
pub fn parse_error_body(body: &str) -> (String, String) {
    serde_json::from_str::<ErrorBody>(body)
        .map(|b| (b.error.code, b.error.message))
        .unwrap_or_default()
}

fn parse_page<G: DeserializeOwned, T>(
    body: &str,
    convert: impl Fn(G) -> T,
) -> Result<Page<T>, ProviderError> {
    let raw: RawPage = serde_json::from_str(body).map_err(invalid)?;

    let changes = raw
        .value
        .into_iter()
        .map(|item| {
            if item.get("@removed").is_some() {
                let id = item
                    .get("id")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| ProviderError::InvalidResponse("@removed ohne id".into()))?;
                Ok(Change::Removed { id: id.to_owned() })
            } else {
                serde_json::from_value::<G>(item)
                    .map(|g| Change::Upsert(convert(g)))
                    .map_err(invalid)
            }
        })
        .collect::<Result<Vec<_>, _>>()?;

    let next = match (raw.next_link, raw.delta_link) {
        (Some(next), _) => Next::More(next),
        (None, Some(delta)) => Next::Done(delta),
        (None, None) => {
            return Err(ProviderError::InvalidResponse(
                "Seite ohne @odata.nextLink und @odata.deltaLink".into(),
            ));
        }
    };

    Ok(Page { changes, next })
}

fn invalid(e: serde_json::Error) -> ProviderError {
    ProviderError::InvalidResponse(e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const INBOX_PAGE_1: &str = include_str!("../../fixtures/graph/inbox_initial_1.json");
    const INBOX_DELTA: &str = include_str!("../../fixtures/graph/inbox_delta_1.json");

    #[test]
    fn parses_full_message() {
        let page = parse_messages_page(INBOX_PAGE_1, "inbox").unwrap();
        assert!(matches!(page.next, Next::More(_)));
        let Change::Upsert(first) = &page.changes[0] else {
            panic!("erwartet Upsert")
        };
        assert_eq!(first.folder_id, "inbox");
        assert_eq!(first.subject.as_deref(), Some("Abstimmung Projektplan Q1"));
        assert_eq!(
            first.from.as_ref().and_then(|f| f.address.as_deref()),
            Some("anna.berger@example.org")
        );
        assert_eq!(first.to_recipients.as_ref().map(Vec::len), Some(1));
        assert_eq!(first.flag_status.as_deref(), Some("notFlagged"));
        assert_eq!(first.is_read, Some(false));
    }

    #[test]
    fn parses_partial_update_and_removal() {
        let page = parse_messages_page(INBOX_DELTA, "inbox").unwrap();
        assert!(matches!(page.next, Next::Done(_)));
        let Change::Upsert(update) = &page.changes[0] else {
            panic!("erwartet Upsert")
        };
        assert_eq!(update.is_read, Some(true));
        assert_eq!(update.subject, None, "nicht geliefertes Feld bleibt None");
        assert!(
            page.changes
                .iter()
                .any(|c| matches!(c, Change::Removed { id } if id == "msg-2"))
        );
    }

    #[test]
    fn parses_html_and_text_bodies() {
        let html =
            parse_message_body(include_str!("../../fixtures/graph/body_msg1_html.json")).unwrap();
        assert_eq!(html.content_type, BodyType::Html);
        assert!(html.content.contains("Projektplan"));
        let text =
            parse_message_body(include_str!("../../fixtures/graph/body_msg3_text.json")).unwrap();
        assert_eq!(text.content_type, BodyType::Text);
        assert!(text.content.starts_with("Hallo Alex,"));
    }

    #[test]
    fn unknown_body_type_is_invalid() {
        let err = parse_message_body(r#"{"body":{"contentType":"rtf","content":""}}"#).unwrap_err();
        assert!(matches!(err, ProviderError::InvalidResponse(_)));
    }

    #[test]
    fn page_without_links_is_invalid() {
        let err = parse_mail_folders_page(r#"{"value": []}"#).unwrap_err();
        assert!(matches!(err, ProviderError::InvalidResponse(_)));
    }
}
