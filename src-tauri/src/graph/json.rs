//! Umwandlung von Graph-JSON in das Datenmodell.
//!
//! Format einer Delta-Seite:
//! `{"value": [...], "@odata.nextLink": "..."}` oder `{"value": [...], "@odata.deltaLink": "..."}`.
//! Entfernte Einträge tragen nur `id` und `@removed`.

use serde::Deserialize;
use serde::de::DeserializeOwned;

use super::ProviderError;
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;

use crate::model::{
    AttachmentKind, BodyType, Change, DraftContent, FileInfo, MailFolder, Message, MessageBody,
    MessageFlags, Next, Page, Recipient, RemoteAttachment, RemoteDraft, RemoteDraftContent,
    UploadProgress,
};
use crate::texts;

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
    parent_folder_id: Option<String>,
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
    parse_page(body, |f: GraphMailFolder| Ok(mail_folder(f)))
}

/// Ein einzelner Ordner, etwa nach dem Anlegen oder Umbenennen.
pub fn parse_mail_folder(body: &str) -> Result<MailFolder, ProviderError> {
    serde_json::from_str(body).map(mail_folder).map_err(invalid)
}

fn mail_folder(f: GraphMailFolder) -> MailFolder {
    MailFolder {
        id: f.id,
        parent_id: f.parent_folder_id,
        display_name: f.display_name,
        is_hidden: f.is_hidden,
        child_count: f.child_folder_count,
        total_count: f.total_item_count,
        unread_count: f.unread_item_count,
    }
}

/// `folder_id` ist der Ordner, dessen Delta abgefragt wurde. Er gilt statt
/// `parentFolderId`, weil eine Seite nur Mails dieses Ordners beschreibt.
pub fn parse_messages_page(body: &str, folder_id: &str) -> Result<Page<Message>, ProviderError> {
    parse_page(body, |m: GraphMessage| Ok(message(m, folder_id.to_owned())))
}

/// Treffer einer Suche im ganzen Postfach; jede Mail trägt ihren Ordner.
/// Treffer ohne Ordner werden übergangen.
pub fn parse_search_results(body: &str) -> Result<Vec<Message>, ProviderError> {
    #[derive(Deserialize)]
    struct List {
        value: Vec<GraphMessage>,
    }
    let list: List = serde_json::from_str(body).map_err(invalid)?;
    Ok(list
        .value
        .into_iter()
        .filter_map(|m| {
            let folder_id = m.parent_folder_id.clone()?;
            Some(message(m, folder_id))
        })
        .collect())
}

/// Eine einzelne Mail samt Ordner, etwa nach einer Änderung oder dem
/// Verschieben. Ohne `parentFolderId` ist die Antwort unbrauchbar.
pub fn parse_message(body: &str) -> Result<Message, ProviderError> {
    let m: GraphMessage = serde_json::from_str(body).map_err(invalid)?;
    let folder_id = m.parent_folder_id.clone().ok_or_else(|| {
        ProviderError::InvalidResponse(texts::provider::message_without_folder().into())
    })?;
    Ok(message(m, folder_id))
}

/// Inhalt für `PATCH /me/messages/{id}`: nur die gesetzten Felder.
pub fn message_flags_payload(flags: &MessageFlags) -> serde_json::Value {
    let mut payload = serde_json::Map::new();
    if let Some(is_read) = flags.is_read {
        payload.insert("isRead".into(), is_read.into());
    }
    if let Some(flagged) = flags.flagged {
        let status = if flagged { "flagged" } else { "notFlagged" };
        payload.insert("flag".into(), serde_json::json!({ "flagStatus": status }));
    }
    if let Some(categories) = &flags.categories {
        payload.insert("categories".into(), serde_json::json!(categories));
    }
    payload.into()
}

fn message(m: GraphMessage, folder_id: String) -> Message {
    Message {
        id: m.id,
        folder_id,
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
        labels: None,
    }
}

/// Liest den Text aus `{"body": {"contentType": "html", "content": "…"}}`.
pub fn parse_message_body(body: &str) -> Result<MessageBody, ProviderError> {
    let envelope: GraphBodyEnvelope = serde_json::from_str(body).map_err(invalid)?;
    message_body(envelope.body)
}

fn message_body(body: GraphBody) -> Result<MessageBody, ProviderError> {
    let content_type = BodyType::parse(&body.content_type).ok_or_else(|| {
        ProviderError::InvalidResponse(texts::provider::unknown_text_format(&body.content_type))
    })?;
    Ok(MessageBody {
        content_type,
        content: body.content,
    })
}

/// Betreff, Empfänger und Text eines Entwurfs.
pub fn parse_draft_content(body: &str) -> Result<RemoteDraftContent, ProviderError> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Draft {
        subject: Option<String>,
        #[serde(default)]
        to_recipients: Vec<GraphRecipient>,
        #[serde(default)]
        cc_recipients: Vec<GraphRecipient>,
        #[serde(default)]
        bcc_recipients: Vec<GraphRecipient>,
        body: GraphBody,
        #[serde(default)]
        is_draft: bool,
    }
    let draft: Draft = serde_json::from_str(body).map_err(invalid)?;
    let list = |l: Vec<GraphRecipient>| l.into_iter().map(Recipient::from).collect();
    Ok(RemoteDraftContent {
        subject: draft.subject,
        to: list(draft.to_recipients),
        cc: list(draft.cc_recipients),
        bcc: list(draft.bcc_recipients),
        body: message_body(draft.body)?,
        is_draft: draft.is_draft,
        rest: None,
    })
}

/// Anhänge aus `{"value": [{"@odata.type": "#microsoft.graph.fileAttachment", …}]}`
/// und der Link zur nächsten Seite, falls es eine gibt.
pub fn parse_attachments(
    body: &str,
) -> Result<(Vec<RemoteAttachment>, Option<String>), ProviderError> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Raw {
        #[serde(rename = "@odata.type", default)]
        odata_type: String,
        id: String,
        name: Option<String>,
        content_type: Option<String>,
        #[serde(default)]
        size: i64,
        #[serde(default)]
        is_inline: bool,
        content_id: Option<String>,
    }
    #[derive(Deserialize)]
    struct List {
        value: Vec<Raw>,
        #[serde(rename = "@odata.nextLink")]
        next_link: Option<String>,
    }
    let list: List = serde_json::from_str(body).map_err(invalid)?;
    let attachments = list
        .value
        .into_iter()
        .map(|a| RemoteAttachment {
            kind: match a.odata_type.as_str() {
                "#microsoft.graph.itemAttachment" => AttachmentKind::Item,
                "#microsoft.graph.referenceAttachment" => AttachmentKind::Reference,
                _ => AttachmentKind::File,
            },
            id: a.id,
            name: a
                .name
                .filter(|n| !n.trim().is_empty())
                .unwrap_or_else(|| texts::attachments::unnamed().into()),
            content_type: a.content_type.filter(|t| !t.is_empty()),
            size: a.size,
            is_inline: a.is_inline,
            // Je nach Absender mit oder ohne spitze Klammern; im Text stehen keine.
            content_id: a
                .content_id
                .map(|id| id.trim_matches(['<', '>', ' ']).to_owned())
                .filter(|id| !id.is_empty()),
        })
        .collect();
    Ok((attachments, list.next_link))
}

/// Inhalt für eine kleine Datei als Anhang, Base64-kodiert.
pub fn small_attachment_payload(file: FileInfo<'_>, content: &[u8]) -> serde_json::Value {
    let mut payload = serde_json::json!({
        "@odata.type": "#microsoft.graph.fileAttachment",
        "name": file.name,
        "contentType": file.content_type,
        "contentBytes": BASE64.encode(content),
    });
    mark_inline(&mut payload, file);
    payload
}

/// Kennzeichnet ein Bild, auf das der Mailtext mit `cid:` verweist.
fn mark_inline(payload: &mut serde_json::Value, file: FileInfo<'_>) {
    if let Some(content_id) = file.content_id {
        payload["isInline"] = true.into();
        payload["contentId"] = content_id.into();
    }
}

/// Inhalt für den Beginn eines Uploads in Teilen.
pub fn upload_session_payload(file: FileInfo<'_>, size: u64) -> serde_json::Value {
    let mut item = serde_json::json!({
        "attachmentType": "file",
        "name": file.name,
        "size": size,
    });
    mark_inline(&mut item, file);
    serde_json::json!({ "AttachmentItem": item })
}

/// Adresse für die Teile aus der Antwort auf `createUploadSession`.
pub fn parse_upload_url(body: &str) -> Result<String, ProviderError> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Session {
        upload_url: String,
    }
    serde_json::from_str::<Session>(body)
        .map(|s| s.upload_url)
        .map_err(invalid)
}

/// Nächster erwarteter Teil aus `{"nextExpectedRanges": ["327680-"]}`.
pub fn parse_next_offset(body: &str) -> Result<u64, ProviderError> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Progress {
        #[serde(default)]
        next_expected_ranges: Vec<String>,
    }
    let progress: Progress = serde_json::from_str(body).map_err(invalid)?;
    progress
        .next_expected_ranges
        .first()
        .and_then(|range| range.split('-').next())
        .and_then(|start| start.trim().parse().ok())
        .ok_or_else(|| {
            ProviderError::InvalidResponse(texts::provider::upload_without_range().into())
        })
}

/// ID des Anhangs aus dem `Location`-Header am Ende eines Uploads,
/// etwa `…/Messages('m')/Attachments('AAMk=')`.
pub fn attachment_id_from_location(location: &str) -> Option<String> {
    let start = location.rfind("Attachments('")? + "Attachments('".len();
    let end = location[start..].find("')")? + start;
    let id = &location[start..end];
    (!id.is_empty()).then(|| id.replace("''", "'"))
}

/// Fortschritt eines Uploads: 200/202 mit nächstem Bereich, 201 am Ende.
pub fn upload_progress(
    status: u16,
    location: Option<&str>,
    body: &str,
) -> Result<UploadProgress, ProviderError> {
    if status == 201 {
        return Ok(UploadProgress::Done {
            attachment_id: location.and_then(attachment_id_from_location),
        });
    }
    // Manche Server melden das Ende mit 200 und ohne nächsten Bereich.
    match parse_next_offset(body) {
        Ok(next_offset) => Ok(UploadProgress::More { next_offset }),
        Err(_) if status == 200 => Ok(UploadProgress::Done {
            attachment_id: None,
        }),
        Err(e) => Err(e),
    }
}

/// Liest die Treffer einer Suche nach markierten Entwürfen.
pub fn parse_remote_drafts(body: &str) -> Result<Vec<RemoteDraft>, ProviderError> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Found {
        id: String,
        #[serde(default)]
        is_draft: bool,
    }
    #[derive(Deserialize)]
    struct List {
        value: Vec<Found>,
    }
    let list: List = serde_json::from_str(body).map_err(invalid)?;
    Ok(list
        .value
        .into_iter()
        .map(|f| RemoteDraft {
            id: f.id,
            is_draft: f.is_draft,
        })
        .collect())
}

/// Inhalt für das Aktualisieren eines Entwurfs. Alle Felder werden gesetzt,
/// damit eine Wiederholung denselben Stand ergibt.
pub fn draft_payload(content: &DraftContent, marker: &serde_json::Value) -> serde_json::Value {
    fn list(recipients: &[Recipient]) -> serde_json::Value {
        recipients
            .iter()
            .map(|r| {
                let mut address = serde_json::json!({ "address": r.address });
                if let Some(name) = r.name.as_deref().filter(|n| !n.is_empty()) {
                    address["name"] = name.into();
                }
                serde_json::json!({ "emailAddress": address })
            })
            .collect()
    }
    serde_json::json!({
        "subject": content.subject,
        "body": { "contentType": "html", "content": content.body_html },
        "toRecipients": list(&content.to),
        "ccRecipients": list(&content.cc),
        "bccRecipients": list(&content.bcc),
        "singleValueExtendedProperties": [marker],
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
    convert: impl Fn(G) -> Result<T, ProviderError>,
) -> Result<Page<T>, ProviderError> {
    parse_any_page(body, convert, false)
}

/// Seite einer gewöhnlichen Liste ohne Delta: Die letzte Seite hat keinen
/// Link und endet mit `Next::Done("")`.
fn parse_list_page<G: DeserializeOwned, T>(
    body: &str,
    convert: impl Fn(G) -> Result<T, ProviderError>,
) -> Result<Page<T>, ProviderError> {
    parse_any_page(body, convert, true)
}

fn parse_any_page<G: DeserializeOwned, T>(
    body: &str,
    convert: impl Fn(G) -> Result<T, ProviderError>,
    list: bool,
) -> Result<Page<T>, ProviderError> {
    let raw: RawPage = serde_json::from_str(body).map_err(invalid)?;

    let changes = raw
        .value
        .into_iter()
        .map(|item| {
            if item.get("@removed").is_some() {
                let id = item.get("id").and_then(|v| v.as_str()).ok_or_else(|| {
                    ProviderError::InvalidResponse(texts::provider::removed_without_id().into())
                })?;
                Ok(Change::Removed { id: id.to_owned() })
            } else {
                let item = serde_json::from_value::<G>(item).map_err(invalid)?;
                convert(item).map(Change::Upsert)
            }
        })
        .collect::<Result<Vec<_>, _>>()?;

    let next = match (raw.next_link, raw.delta_link) {
        (Some(next), _) => Next::More(next),
        (None, Some(delta)) => Next::Done(delta),
        (None, None) if list => Next::Done(String::new()),
        (None, None) => {
            return Err(ProviderError::InvalidResponse(
                texts::provider::page_without_link().into(),
            ));
        }
    };

    Ok(Page { changes, next })
}

fn invalid(e: serde_json::Error) -> ProviderError {
    ProviderError::InvalidResponse(e.to_string())
}

#[path = "json_auto_reply.rs"]
mod auto_reply;
pub use auto_reply::*;

#[path = "json_calendar.rs"]
mod calendar;
pub use calendar::*;

#[path = "json_contacts.rs"]
mod contacts;
pub use contacts::*;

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
    fn parses_marked_drafts() {
        let found = parse_remote_drafts(
            r#"{"value":[{"id":"d-1","isDraft":true},{"id":"s-1","isDraft":false}]}"#,
        )
        .unwrap();
        assert_eq!(
            found,
            vec![
                RemoteDraft {
                    id: "d-1".into(),
                    is_draft: true
                },
                RemoteDraft {
                    id: "s-1".into(),
                    is_draft: false
                },
            ]
        );
    }

    #[test]
    fn draft_payload_sets_every_field() {
        let content = DraftContent {
            subject: "Termin".into(),
            to: vec![Recipient {
                name: Some("Anna".into()),
                address: Some("anna@example.org".into()),
            }],
            cc: vec![Recipient {
                name: None,
                address: Some("ben@example.org".into()),
            }],
            bcc: vec![],
            body_html: "<p>Hallo</p>".into(),
        };
        let payload = draft_payload(&content, &serde_json::json!({"id": "x", "value": "m"}));
        assert_eq!(
            payload,
            serde_json::json!({
                "subject": "Termin",
                "body": { "contentType": "html", "content": "<p>Hallo</p>" },
                "toRecipients": [{ "emailAddress": { "address": "anna@example.org", "name": "Anna" } }],
                "ccRecipients": [{ "emailAddress": { "address": "ben@example.org" } }],
                "bccRecipients": [],
                "singleValueExtendedProperties": [{ "id": "x", "value": "m" }],
            })
        );
    }

    #[test]
    fn search_results_carry_their_folder() {
        let found = parse_search_results(
            r#"{"value":[
                {"id":"m-1","parentFolderId":"f-archive","subject":"Plan"},
                {"id":"m-2","subject":"ohne Ordner"}
            ]}"#,
        )
        .unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(
            (found[0].id.as_str(), found[0].folder_id.as_str()),
            ("m-1", "f-archive")
        );
        assert_eq!(found[0].subject.as_deref(), Some("Plan"));
    }

    #[test]
    fn parses_attachment_kinds() {
        let (list, next) = parse_attachments(
            r##"{"value":[
                {"@odata.type":"#microsoft.graph.fileAttachment","id":"a-1","name":"Plan.pdf",
                 "contentType":"application/pdf","size":1200,"isInline":false},
                {"@odata.type":"#microsoft.graph.itemAttachment","id":"a-2","name":"Weitergeleitet",
                 "contentType":null,"size":5000,"isInline":false},
                {"@odata.type":"#microsoft.graph.referenceAttachment","id":"a-3","name":"",
                 "size":0,"isInline":false},
                {"@odata.type":"#microsoft.graph.fileAttachment","id":"a-4","name":"logo.png",
                 "contentType":"image/png","size":300,"isInline":true}
            ]}"##,
        )
        .unwrap();
        assert_eq!(next, None);
        let kinds: Vec<_> = list
            .iter()
            .map(|a| (a.id.as_str(), a.kind, a.is_inline))
            .collect();
        assert_eq!(
            kinds,
            [
                ("a-1", AttachmentKind::File, false),
                ("a-2", AttachmentKind::Item, false),
                ("a-3", AttachmentKind::Reference, false),
                ("a-4", AttachmentKind::File, true),
            ]
        );
        assert_eq!(list[2].name, "Anhang", "leerer Name bekommt einen Ersatz");
        assert_eq!(list[1].content_type, None);
    }

    #[test]
    fn small_attachment_is_base64() {
        let file = FileInfo {
            name: "a.txt",
            content_type: "text/plain",
            content_id: None,
        };
        let payload = small_attachment_payload(file, b"Hallo");
        assert_eq!(payload["contentBytes"], "SGFsbG8=");
        assert_eq!(payload["@odata.type"], "#microsoft.graph.fileAttachment");
        assert!(payload.get("isInline").is_none());
    }

    #[test]
    fn image_in_text_is_marked_inline() {
        let file = FileInfo {
            name: "Bild.png",
            content_type: "image/png",
            content_id: Some("b-1@daylane"),
        };
        let small = small_attachment_payload(file, b"PNG");
        let large = &upload_session_payload(file, 5_000_000)["AttachmentItem"];
        for payload in [&small, large] {
            assert_eq!(payload["isInline"], true);
            assert_eq!(payload["contentId"], "b-1@daylane");
        }
    }

    #[test]
    fn upload_progress_reads_next_range_and_end() {
        assert_eq!(
            upload_progress(200, None, r#"{"nextExpectedRanges":["3932160-"]}"#).unwrap(),
            UploadProgress::More {
                next_offset: 3_932_160
            }
        );
        assert_eq!(
            upload_progress(
                201,
                Some("https://outlook.office.com/api/v2.0/Users('u')/Messages('m')/Attachments('AAMk=')"),
                ""
            )
            .unwrap(),
            UploadProgress::Done {
                attachment_id: Some("AAMk=".into())
            }
        );
        assert_eq!(
            upload_progress(201, None, "").unwrap(),
            UploadProgress::Done {
                attachment_id: None
            }
        );
    }

    #[test]
    fn parses_foreign_draft() {
        let draft = parse_draft_content(
            r#"{"subject":"Angebot","isDraft":true,
                "toRecipients":[{"emailAddress":{"name":"Anna","address":"anna@example.org"}}],
                "bccRecipients":[{"emailAddress":{"address":"ben@example.org"}}],
                "body":{"contentType":"html","content":"<p>Hallo</p>"}}"#,
        )
        .unwrap();
        assert_eq!(draft.subject.as_deref(), Some("Angebot"));
        assert_eq!(draft.to.len(), 1);
        assert!(draft.cc.is_empty());
        assert_eq!(draft.bcc[0].address.as_deref(), Some("ben@example.org"));
        assert_eq!(draft.body.content, "<p>Hallo</p>");
        assert!(draft.is_draft);
    }

    #[test]
    fn page_without_links_is_invalid() {
        let err = parse_mail_folders_page(r#"{"value": []}"#).unwrap_err();
        assert!(matches!(err, ProviderError::InvalidResponse(_)));
    }
}
