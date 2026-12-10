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
