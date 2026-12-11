//! Anbieterunabhängiges Datenmodell, das Provider liefern und die Datenbank speichert.
//!
//! Inhaltsfelder sind `Option`, weil Delta-Antworten bei Änderungen nur einen Teil
//! der Felder enthalten dürfen. `None` heißt „nicht geliefert“, nicht „leer“.

use serde::{Deserialize, Serialize};

/// Angemeldetes Konto beim Anbieter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    /// Unveränderliche Benutzer-ID beim Anbieter.
    pub id: String,
    pub email: String,
    pub display_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recipient {
    pub name: Option<String>,
    pub address: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MailFolder {
    pub id: String,
    pub parent_id: Option<String>,
    pub display_name: Option<String>,
    pub is_hidden: Option<bool>,
    pub child_count: Option<i64>,
    pub total_count: Option<i64>,
    pub unread_count: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Message {
    pub id: String,
    /// Ordner, in dem die Mail laut dem abgleichenden Bestand liegt.
    pub folder_id: String,
    pub conversation_id: Option<String>,
    pub internet_message_id: Option<String>,
    pub subject: Option<String>,
    pub body_preview: Option<String>,
    pub from: Option<Recipient>,
    pub to_recipients: Option<Vec<Recipient>>,
    pub cc_recipients: Option<Vec<Recipient>>,
    pub received_at: Option<String>,
    pub sent_at: Option<String>,
    pub is_read: Option<bool>,
    pub is_draft: Option<bool>,
    pub has_attachments: Option<bool>,
    pub importance: Option<String>,
    pub flag_status: Option<String>,
    pub categories: Option<Vec<String>>,
}

/// Format eines Mailtexts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum BodyType {
    Html,
    Text,
}

impl BodyType {
    pub fn as_str(self) -> &'static str {
        match self {
            BodyType::Html => "html",
            BodyType::Text => "text",
        }
    }

    /// Liest `html` oder `text` ohne Rücksicht auf Groß- und Kleinschreibung.
    pub fn parse(value: &str) -> Option<Self> {
        if value.eq_ignore_ascii_case("html") {
            Some(BodyType::Html)
        } else if value.eq_ignore_ascii_case("text") {
            Some(BodyType::Text)
        } else {
            None
        }
    }
}

/// Text einer Mail, unverändert vom Anbieter. HTML ist nicht bereinigt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageBody {
    pub content_type: BodyType,
    pub content: String,
}

/// Eine Änderung aus einer Delta-Antwort.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change<T> {
    Upsert(T),
    Removed { id: String },
}

/// Wie es nach einer Seite weitergeht.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Next {
    /// Weitere Seiten dieses Laufs; der Cursor wird unverändert zurückgegeben.
    More(String),
    /// Lauf vollständig; der Cursor startet den nächsten Lauf.
    Done(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page<T> {
    pub changes: Vec<Change<T>>,
    pub next: Next,
}

/// Art einer ausgehenden Mail. Antworten und Weiterleitungen beziehen sich auf
/// eine vorhandene Mail; der Anbieter setzt dann Betreff, Zitat und Verweise
/// (`In-Reply-To`) und übernimmt bei Weiterleitungen die Anhänge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ComposeKind {
    New,
    Reply,
    ReplyAll,
    Forward,
}

impl ComposeKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ComposeKind::New => "new",
            ComposeKind::Reply => "reply",
            ComposeKind::ReplyAll => "replyAll",
            ComposeKind::Forward => "forward",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "new" => Some(ComposeKind::New),
            "reply" => Some(ComposeKind::Reply),
            "replyAll" => Some(ComposeKind::ReplyAll),
            "forward" => Some(ComposeKind::Forward),
            _ => None,
        }
    }
}

/// Inhalt einer ausgehenden Mail, wie ihn der Entwurf beim Anbieter bekommt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftContent {
    pub subject: String,
    pub to: Vec<Recipient>,
    pub cc: Vec<Recipient>,
    pub bcc: Vec<Recipient>,
    /// Vollständiger HTML-Text, bei Antworten samt Zitat.
    pub body_html: String,
}

/// Ein Entwurf beim Anbieter, gefunden über die Markierung der Outbox.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteDraft {
    pub id: String,
    /// `false`, wenn die Mail schon verschickt ist (Kopie in den Gesendeten).
    pub is_draft: bool,
}

/// Art eines Anhangs beim Anbieter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AttachmentKind {
    /// Eine Datei.
    File,
    /// Eine angehängte Mail oder ein Termin; wird als `.eml` gespeichert.
    Item,
    /// Ein Link auf eine Datei in der Cloud; nicht herunterladbar.
    Reference,
}

/// Ein Anhang einer Mail beim Anbieter, ohne Inhalt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteAttachment {
    pub id: String,
    pub name: String,
    pub content_type: Option<String>,
    /// Größe laut Anbieter in Bytes; bei Dateien etwas größer als der Inhalt.
    pub size: i64,
    /// Eingebettet in den Text, etwa ein Bild in der Signatur.
    pub is_inline: bool,
    pub kind: AttachmentKind,
}

/// Fortschritt eines Uploads in Teilen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UploadProgress {
    /// Der Anbieter erwartet den nächsten Teil ab diesem Byte.
    More { next_offset: u64 },
    /// Vollständig; die ID des Anhangs, falls der Anbieter sie nennt.
    Done { attachment_id: Option<String> },
}

/// Inhalt eines Entwurfs beim Anbieter, etwa eines in Outlook angefangenen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteDraftContent {
    pub subject: Option<String>,
    pub to: Vec<Recipient>,
    pub cc: Vec<Recipient>,
    pub bcc: Vec<Recipient>,
    pub body: MessageBody,
    pub is_draft: bool,
}
