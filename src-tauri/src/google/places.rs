//! Labels und Plätze. Gmail kennt keine Ordner, eine Mail trägt beliebig viele Labels.
//! Daylane gibt jeder Mail einen Platz unter sechs Ordnern und merkt sich ihre Labels
//! daneben. Eigene Labels sind keine Ordner.

use std::collections::BTreeSet;

use serde::Deserialize;

use super::http::cost;
use super::{GoogleClient, stored};
use crate::db::{self, GmailLabel};
use crate::model::{Change, MailFolder, Message, Next, Page};
use crate::provider::ProviderError;
use crate::texts;

/// Trägt jede ungelesene Mail.
pub(crate) const UNREAD: &str = "UNREAD";
/// Trägt jede markierte Mail.
pub(super) const STARRED: &str = "STARRED";

/// Der Platz einer Mail; seine ID ist die des Labels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Place {
    Trash,
    Spam,
    Drafts,
    Inbox,
    Sent,
    /// Was in keinem der anderen liegt. Das ist bei Gmail kein Label.
    Archive,
}

impl Place {
    /// In dieser Reihenfolge gilt das erste Label, das eine Mail trägt.
    pub const ALL: [Self; 6] = [
        Self::Trash,
        Self::Spam,
        Self::Drafts,
        Self::Inbox,
        Self::Sent,
        Self::Archive,
    ];

    /// ID des Ordners. Die des Archivs kann kein Label haben: Die von Gmail bestehen aus
    /// Buchstaben, Ziffern und `_`.
    pub fn id(self) -> &'static str {
        match self {
            Self::Trash => "TRASH",
            Self::Spam => "SPAM",
            Self::Drafts => "DRAFT",
            Self::Inbox => "INBOX",
            Self::Sent => "SENT",
            Self::Archive => "#archive",
        }
    }

    pub fn of_folder(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|place| place.id() == id)
    }

    fn role(self) -> &'static str {
        match self {
            Self::Trash => "deleteditems",
            Self::Spam => "junkemail",
            Self::Drafts => "drafts",
            Self::Inbox => "inbox",
            Self::Sent => "sentitems",
            Self::Archive => "archive",
        }
    }

    pub fn with_role(role: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|place| place.role() == role)
    }

    /// Der Platz einer Mail mit diesen Labels.
    pub fn of_mail(labels: &BTreeSet<String>) -> Self {
        let has = |place: &Self| labels.contains(place.id());
        Self::ALL.into_iter().find(has).unwrap_or(Self::Archive)
    }

    /// Womit `messages.list` die Mails an diesem Platz findet.
    fn list_query(self) -> Vec<(&'static str, &'static str)> {
        match self {
            // Spam und Papierkorb lässt Gmail hier von selbst weg.
            Self::Archive => vec![("q", "-in:inbox -in:sent -in:drafts")],
            Self::Trash | Self::Spam => {
                vec![("labelIds", self.id()), ("includeSpamTrash", "true")]
            }
            Self::Drafts | Self::Inbox | Self::Sent => vec![("labelIds", self.id())],
        }
    }
}

/// Womit `messages.list` die Mails an einem Platz oder mit einem Label findet. Spam und
/// Papierkorb lässt Gmail auch bei einem Label weg.
pub(super) fn list_query(id: &str) -> Vec<(&'static str, &str)> {
    match Place::of_folder(id) {
        Some(place) => place.list_query(),
        None => vec![("labelIds", id)],
    }
}

/// Überträgt auf eine Mail, was Labels über sie sagen: Platz, gelesen, markiert, Entwurf.
pub(crate) fn show_labels(message: &mut Message, labels: &BTreeSet<String>) {
    let flag = if labels.contains(STARRED) {
        "flagged"
    } else {
        "notFlagged"
    };
    message.folder_id = Place::of_mail(labels).id().to_owned();
    message.is_read = Some(!labels.contains(UNREAD));
    message.is_draft = Some(labels.contains(Place::Drafts.id()));
    message.flag_status = Some(flag.to_owned());
}

/// Gibt einer Mail genau diese Labels, samt dem, was daraus folgt.
pub(super) fn set_labels(message: &mut Message, labels: BTreeSet<String>) {
    show_labels(message, &labels);
    message.labels = Some(labels.into_iter().collect());
}

/// Eine bekannte Mail mit neuen Labels und dem, was daraus folgt. Alles andere bleibt offen.
pub(super) fn relabeled(id: String, labels: BTreeSet<String>) -> Message {
    let mut message = Message {
        id,
        ..Message::default()
    };
    set_labels(&mut message, labels);
    message
}

/// Ein Label in der Antwort von Gmail; die Zahlen fehlen in der Liste.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Label {
    id: String,
    #[serde(default)]
    name: String,
    #[serde(rename = "type")]
    kind: Option<String>,
    label_list_visibility: Option<String>,
    message_list_visibility: Option<String>,
    color: Option<Color>,
    messages_total: Option<i64>,
    messages_unread: Option<i64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Color {
    text_color: Option<String>,
    background_color: Option<String>,
}

#[derive(Deserialize)]
struct LabelList {
    #[serde(default)]
    labels: Vec<Label>,
}

impl From<Label> for GmailLabel {
    fn from(label: Label) -> Self {
        let (text_color, background_color) = match label.color {
            Some(color) => (color.text_color, color.background_color),
            None => (None, None),
        };
        Self {
            id: label.id,
            name: label.name,
            kind: label.kind,
            list_visibility: label.label_list_visibility,
            message_visibility: label.message_list_visibility,
            text_color,
            background_color,
        }
    }
}

/// Stand nach jedem Abgleich der Ordner. Er sagt nur, dass es einen gab: Was sich seither
/// geändert hat, kann man Gmail bei Labels nicht fragen.
const SYNCED: &str = "gmail";

/// Die Labels, wie sie jetzt bei Gmail stehen.
pub(super) async fn current_list(client: &GoogleClient) -> Result<Vec<GmailLabel>, ProviderError> {
    let list: LabelList = client.get(cost::LABELS, &["labels"], &[]).await?;
    if list.labels.is_empty() {
        // Die von Gmail selbst gibt es immer. Ohne sie gälten sonst alle als gelöscht.
        let reason = texts::provider::no_labels();
        return Err(ProviderError::InvalidResponse(reason.to_owned()));
    }
    Ok(list.labels.into_iter().map(GmailLabel::from).collect())
}

/// Holt und speichert die Labels.
pub(super) async fn fetch_labels(client: &GoogleClient) -> Result<Vec<GmailLabel>, ProviderError> {
    let labels = current_list(client).await?;
    store_labels(client, &labels).await?;
    Ok(labels)
}

/// Speichert, welche Labels es bei Gmail gibt, und vergisst alle anderen.
pub(super) async fn store_labels(
    client: &GoogleClient,
    labels: &[GmailLabel],
) -> Result<(), ProviderError> {
    db::set_gmail_labels(&client.db, &client.account_id, labels)
        .await
        .map_err(stored)?;
    client.progress().lists.retain(|id, _| {
        Place::of_folder(id).is_some() || labels.iter().any(|label| label.id == *id)
    });
    Ok(())
}

/// Gleicht die Labels ab und liefert die Ordner, an denen sich etwas geändert hat, beim ersten
/// Mal alle.
pub(super) async fn delta(
    client: &GoogleClient,
    cursor: Option<&str>,
) -> Result<Page<MailFolder>, ProviderError> {
    fetch_labels(client).await?;
    let (trash, spam, drafts, inbox, sent) = tokio::try_join!(
        counted(client, Place::Trash),
        counted(client, Place::Spam),
        counted(client, Place::Drafts),
        counted(client, Place::Inbox),
        counted(client, Place::Sent),
    )?;
    let archive = folder(Place::Archive, None, None);
    let known = match cursor {
        Some(_) => db::list_folders(&client.db, &client.account_id)
            .await
            .map_err(stored)?,
        None => Vec::new(),
    };
    let changed = [inbox, drafts, sent, archive, spam, trash]
        .into_iter()
        .filter(|folder| !known.contains(folder));
    Ok(Page {
        changes: changed.map(Change::Upsert).collect(),
        next: Next::Done(SYNCED.to_owned()),
    })
}

async fn label(client: &GoogleClient, id: &str) -> Result<Label, ProviderError> {
    client.get(cost::LABELS, &["labels", id], &[]).await
}

/// Wie viele Mails das Label tragen, wenn Gmail es sagt.
pub(super) async fn count(client: &GoogleClient, id: &str) -> Result<Option<usize>, ProviderError> {
    let total = label(client, id).await?.messages_total;
    Ok(total.and_then(|total| usize::try_from(total).ok()))
}

/// Ein Ordner samt der Zahl seiner Mails.
async fn counted(client: &GoogleClient, place: Place) -> Result<MailFolder, ProviderError> {
    let label = label(client, place.id()).await?;
    // Fehlt eine Zahl, bliebe sonst die vorige stehen.
    let count = |n: Option<i64>| Some(n.unwrap_or(0));
    Ok(folder(
        place,
        count(label.messages_total),
        count(label.messages_unread),
    ))
}

fn folder(place: Place, total: Option<i64>, unread: Option<i64>) -> MailFolder {
    MailFolder {
        id: place.id().to_owned(),
        // Die Oberfläche nennt Standardordner nach ihrer Rolle.
        display_name: Some(place.id().to_owned()),
        total_count: total,
        unread_count: unread,
        ..MailFolder::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_label_decides_where_a_mail_lies() {
        for (labels, role) in [
            (&["TRASH"][..], "deleteditems"),
            (&["SPAM"], "junkemail"),
            (&["DRAFT"], "drafts"),
            (&["INBOX"], "inbox"),
            (&["SENT"], "sentitems"),
            (&[], "archive"),
            (&["UNREAD", "SENT", "INBOX"], "inbox"),
            (&["INBOX", "TRASH"], "deleteditems"),
            (&["Label_7", "STARRED", "CATEGORY_UPDATES"], "archive"),
        ] {
            let labels = labels.iter().map(|l| (*l).to_owned()).collect();
            let place = Place::of_mail(&labels);
            assert_eq!(place.role(), role, "{labels:?}");
            assert_eq!(Place::with_role(role), Some(place));
            assert_eq!(Place::of_folder(place.id()), Some(place));
        }
        assert_eq!(Place::with_role("outbox"), None);
        assert_eq!(Place::of_folder("Label_7"), None);
    }
}
