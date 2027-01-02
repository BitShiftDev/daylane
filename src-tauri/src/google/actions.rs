//! Eigene Änderungen an Mails: gelesen, markiert und der Platz.
//!
//! Gmail verschiebt nichts, es gibt einer Mail Labels und nimmt ihr welche. Jede Änderung nennt
//! dabei ihr Ziel vollständig, unabhängig davon, was die Mail vorher trug. Deshalb darf man sie
//! nach einer verlorenen Antwort wiederholen, und von mehreren derselben Art gilt die letzte. Nur
//! das Archivieren einer Regel nimmt bloß `INBOX` weg, damit eine Mail im Papierkorb oder Spam
//! bleibt, wenn jemand sie inzwischen dorthin gelegt hat (`LabelOp::only_from_inbox`).
//!
//! Fehlt ein eigenes Label inzwischen, lehnt Gmail die ganze Änderung ab. Dann gilt, was von ihr
//! übrig bleibt.
//!
//! Wohin eine Mail damit kommt, folgt erst aus allen ihren Labels ([`Place::of_mail`]): Eine an
//! sich selbst liegt archiviert in „Gesendet“.

use std::collections::BTreeSet;

use serde::Serialize;

use super::comparison::current_labels;
use super::http::cost;
use super::places::{Place, relabeled};
use super::{GoogleClient, places, stored};
use crate::db;
use crate::model::{LabelOp, MailOp, Message, MessageFlags};
use crate::provider::ProviderError;

/// So viele Labels nimmt Gmail je Anfrage und Richtung an.
const MAX_LABELS: usize = 100;

/// Labels, die eine Mail danach trägt und die sie danach nicht trägt.
#[derive(Debug, Default, PartialEq, Eq, Serialize)]
struct LabelChange<'a> {
    #[serde(rename = "addLabelIds", skip_serializing_if = "Vec::is_empty")]
    add: Vec<&'a str>,
    #[serde(rename = "removeLabelIds", skip_serializing_if = "Vec::is_empty")]
    remove: Vec<&'a str>,
}

impl<'a> LabelChange<'a> {
    fn set(&mut self, label: &'a str, has: bool) {
        if has {
            self.add.push(label);
        } else {
            self.remove.push(label);
        }
    }

    fn of_flags(flags: &MessageFlags) -> Self {
        let mut change = Self::default();
        if let Some(is_read) = flags.is_read {
            change.set(places::UNREAD, !is_read);
        }
        if let Some(flagged) = flags.flagged {
            change.set(places::STARRED, flagged);
        }
        change
    }

    /// Legt eine Mail an einen Platz. `SENT` und `DRAFT` lassen sich nicht vergeben: Nach
    /// „Gesendet“ kommt nur zurück, was das Label schon trägt, unter die Entwürfe nichts.
    fn to_place(place: Place) -> Option<Self> {
        if place == Place::Drafts {
            return None;
        }
        let mut change = Self::default();
        for movable in [Place::Inbox, Place::Spam, Place::Trash] {
            change.set(movable.id(), movable == place);
        }
        Some(change)
    }

    fn of_labels(op: &'a LabelOp) -> Option<Self> {
        let mut change = match &op.destination_id {
            Some(id) => Self::to_place(Place::of_folder(id)?)?,
            None => Self::default(),
        };
        if op.only_from_inbox {
            change.remove.retain(|label| *label == Place::Inbox.id());
        }
        change.add.extend(op.add.iter().map(String::as_str));
        change.remove.extend(op.remove.iter().map(String::as_str));
        Some(change)
    }

    /// Dieselbe Änderung in Teilen, die Gmail annimmt; meistens ist es einer.
    fn parts(&self) -> Vec<Self> {
        let part = |labels: &[&'a str], n| {
            let part = labels.chunks(MAX_LABELS).nth(n);
            part.unwrap_or_default().to_vec()
        };
        let count = self.add.len().max(self.remove.len()).div_ceil(MAX_LABELS);
        let parts = (0..count).map(|n| Self {
            add: part(&self.add, n),
            remove: part(&self.remove, n),
        });
        parts.collect()
    }

    /// `None`, wenn es die Änderung bei Gmail nicht gibt.
    fn of(op: &'a MailOp) -> Option<Self> {
        match op {
            MailOp::SetRead { is_read } => Some(Self::of_flags(&MessageFlags {
                is_read: Some(*is_read),
                ..MessageFlags::default()
            })),
            MailOp::SetFlag { flagged } => Some(Self::of_flags(&MessageFlags {
                flagged: Some(*flagged),
                ..MessageFlags::default()
            })),
            MailOp::Move { destination_id } => Self::to_place(Place::of_folder(destination_id)?),
            MailOp::Label(op) => Self::of_labels(op),
            MailOp::Categorize { .. } | MailOp::Delete => None,
        }
    }

    fn apply_to(&self, labels: &mut BTreeSet<String>) {
        labels.extend(self.add.iter().map(|label| (*label).to_owned()));
        labels.retain(|label| !self.remove.contains(&label.as_str()));
    }
}

/// Die Labels einer Mail, sobald die Änderungen `ops` gelten, in dieser Reihenfolge. An
/// Entwürfen lässt Gmail keine zu.
pub(crate) fn with_changes<'a>(
    labels: &BTreeSet<String>,
    ops: impl IntoIterator<Item = &'a MailOp>,
) -> BTreeSet<String> {
    let mut labels = labels.clone();
    if !labels.contains(Place::Drafts.id()) {
        for change in ops.into_iter().filter_map(LabelChange::of) {
            change.apply_to(&mut labels);
        }
    }
    labels
}

/// Setzt „gelesen“ und die Markierung; `None`, wenn es die Mail nicht mehr gibt.
pub(super) async fn update(
    client: &GoogleClient,
    message_id: &str,
    flags: &MessageFlags,
) -> Result<Option<Message>, ProviderError> {
    if flags.categories.is_some() {
        return Err(ProviderError::Unsupported);
    }
    modify(client, message_id, &LabelChange::of_flags(flags)).await
}

/// Legt eine Mail an den Platz `destination_id`; `None`, wenn es sie nicht mehr gibt.
pub(super) async fn move_to(
    client: &GoogleClient,
    message_id: &str,
    destination_id: &str,
) -> Result<Option<Message>, ProviderError> {
    let change = Place::of_folder(destination_id).and_then(LabelChange::to_place);
    modify(
        client,
        message_id,
        &change.ok_or(ProviderError::Unsupported)?,
    )
    .await
}

/// Gibt und nimmt einer Mail eigene Labels; `None`, wenn es sie nicht mehr gibt. Was Gmail an
/// Labels nicht mehr kennt, vergisst auch Daylane.
pub(super) async fn label(
    client: &GoogleClient,
    message_id: &str,
    op: &LabelOp,
) -> Result<Option<Message>, ProviderError> {
    let mut op = op.clone();
    loop {
        let change = LabelChange::of_labels(&op).ok_or(ProviderError::Unsupported)?;
        let mut answer = None;
        let mut refusal = None;
        for part in change.parts() {
            match send(client, message_id, &part).await {
                Ok(message) => answer = Some(message),
                Err(e @ (ProviderError::Rejected(_) | ProviderError::NotFound(_))) => {
                    refusal = Some(e);
                    break;
                }
                Err(e) => return Err(e),
            }
        }
        let Some(refusal) = refusal else {
            return match answer {
                Some(message) => Ok(Some(message)),
                // Von der Änderung blieb nichts übrig.
                None => current(client, message_id).await,
            };
        };
        // Fehlt die Mail oder ein Label? Das sagt die Antwort nicht verlässlich.
        if current(client, message_id).await?.is_none() {
            return Ok(None);
        }
        let known = places::current_list(client).await?;
        let mut gone: BTreeSet<String> = op.add.iter().chain(&op.remove).cloned().collect();
        gone.retain(|id| known.iter().all(|label| label.id != *id));
        if gone.is_empty() {
            return Err(refusal);
        }
        db::forget_gmail_labels(&client.db, &client.account_id, &gone)
            .await
            .map_err(stored)?;
        op = op.without(&gone);
    }
}

/// Die Mail, wie sie jetzt bei Gmail steht: nur ID, Labels und was daraus folgt.
pub(super) async fn current(
    client: &GoogleClient,
    message_id: &str,
) -> Result<Option<Message>, ProviderError> {
    match current_labels(client, message_id).await {
        Ok(labels) => Ok(Some(relabeled(message_id.to_owned(), labels))),
        Err(ProviderError::NotFound(_)) => Ok(None),
        Err(e) => Err(e),
    }
}

async fn modify(
    client: &GoogleClient,
    message_id: &str,
    change: &LabelChange<'_>,
) -> Result<Option<Message>, ProviderError> {
    match send(client, message_id, change).await {
        Ok(message) => Ok(Some(message)),
        Err(ProviderError::NotFound(_)) => Ok(None),
        Err(e) => Err(e),
    }
}

/// Schickt eine Änderung und liefert die Mail, wie sie danach bei Gmail steht.
async fn send(
    client: &GoogleClient,
    message_id: &str,
    change: &LabelChange<'_>,
) -> Result<Message, ProviderError> {
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Answer {
        label_ids: Option<BTreeSet<String>>,
    }
    let path = ["messages", message_id, "modify"];
    let labels = match client.post::<Answer>(cost::MODIFY, &path, change).await {
        Ok(Answer {
            label_ids: Some(labels),
        }) => labels,
        // Angenommen ist die Änderung. Ohne Labels in der Antwort ist offen, ob die Mail keine
        // mehr trägt oder Gmail sie nur nicht nennt.
        Ok(Answer { label_ids: None }) | Err(ProviderError::InvalidResponse(_)) => {
            current_labels(client, message_id).await?
        }
        Err(e) => return Err(e),
    };
    Ok(relabeled(message_id.to_owned(), labels))
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn to(folder_id: &str) -> MailOp {
        MailOp::Move {
            destination_id: folder_id.into(),
        }
    }

    fn request(op: &MailOp) -> Value {
        serde_json::to_value(LabelChange::of(op).unwrap()).unwrap()
    }

    fn after(labels: &[&str], ops: &[MailOp]) -> String {
        let labels = labels.iter().map(|l| (*l).to_owned()).collect();
        let after = with_changes(&labels, ops);
        after.into_iter().collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn archiving_from_the_inbox_gives_way_to_trash_and_spam() {
        let archive = |only_from_inbox| {
            MailOp::Label(LabelOp {
                add: vec!["Label_1".to_owned()],
                destination_id: Some("#archive".to_owned()),
                only_from_inbox,
                ..LabelOp::default()
            })
        };
        assert_eq!(
            request(&archive(true)),
            json!({ "addLabelIds": ["Label_1"], "removeLabelIds": ["INBOX"] })
        );
        for elsewhere in ["TRASH", "SPAM"] {
            let kept = after(&[elsewhere], &[archive(true)]);
            assert_eq!(kept, format!("Label_1 {elsewhere}"));
            assert_eq!(after(&[elsewhere], &[archive(false)]), "Label_1");
        }
        // Holte eine eigene Änderung sie erst aus dem Papierkorb, bleibt es dabei.
        let MailOp::Label(rule) = archive(true) else {
            unreachable!()
        };
        let back = LabelOp {
            destination_id: Some("INBOX".to_owned()),
            ..LabelOp::default()
        };
        let both = MailOp::Label(back.followed_by(rule.clone()));
        assert_eq!(after(&["TRASH"], &[both]), "Label_1");
        let twice = MailOp::Label(rule.clone().followed_by(rule));
        assert_eq!(after(&["TRASH"], &[twice]), "Label_1 TRASH");
    }

    #[test]
    fn gmail_gets_at_most_a_hundred_labels_at_once() {
        let op = LabelOp {
            add: vec!["Label_neu".to_owned()],
            remove: (0..100).map(|n| format!("Label_{n}")).collect(),
            destination_id: Some("#archive".to_owned()),
            only_from_inbox: false,
        };
        let change = LabelChange::of_labels(&op).unwrap();
        let parts = change.parts();
        let sizes = parts.iter().map(|p| (p.add.len(), p.remove.len()));
        assert_eq!(sizes.collect::<Vec<_>>(), [(1, 100), (0, 3)]);
        let removed = parts.iter().flat_map(|p| p.remove.iter().copied());
        assert_eq!(removed.collect::<Vec<_>>(), change.remove);
        let nothing = LabelOp::default();
        assert!(LabelChange::of_labels(&nothing).unwrap().parts().is_empty());
    }

    #[test]
    fn every_action_names_the_labels_it_gives_and_takes() {
        for (op, expected) in [
            (
                MailOp::SetRead { is_read: false },
                json!({ "addLabelIds": ["UNREAD"] }),
            ),
            (
                MailOp::SetRead { is_read: true },
                json!({ "removeLabelIds": ["UNREAD"] }),
            ),
            (
                MailOp::SetFlag { flagged: true },
                json!({ "addLabelIds": ["STARRED"] }),
            ),
            (
                MailOp::SetFlag { flagged: false },
                json!({ "removeLabelIds": ["STARRED"] }),
            ),
            (
                to("INBOX"),
                json!({ "addLabelIds": ["INBOX"], "removeLabelIds": ["SPAM", "TRASH"] }),
            ),
            (
                to("#archive"),
                json!({ "removeLabelIds": ["INBOX", "SPAM", "TRASH"] }),
            ),
            (
                to("TRASH"),
                json!({ "addLabelIds": ["TRASH"], "removeLabelIds": ["INBOX", "SPAM"] }),
            ),
            (
                to("SPAM"),
                json!({ "addLabelIds": ["SPAM"], "removeLabelIds": ["INBOX", "TRASH"] }),
            ),
            (
                to("SENT"),
                json!({ "removeLabelIds": ["INBOX", "SPAM", "TRASH"] }),
            ),
        ] {
            assert_eq!(request(&op), expected, "{op:?}");
        }
        for op in [to("DRAFT"), to("Label_1"), MailOp::Delete] {
            assert_eq!(LabelChange::of(&op), None, "{op:?}");
        }
    }

    #[test]
    fn the_last_change_of_a_kind_counts_and_others_stay() {
        let own = ["INBOX", "SENT", "Label_1", "UNREAD"];
        let read = MailOp::SetRead { is_read: true };
        assert_eq!(after(&own, &[to("#archive")]), "Label_1 SENT UNREAD");
        assert_eq!(after(&own, &[to("TRASH"), read]), "Label_1 SENT TRASH");
        assert_eq!(
            after(&own, &[to("TRASH"), to("SPAM"), to("INBOX")]),
            "INBOX Label_1 SENT UNREAD"
        );
        assert_eq!(after(&["DRAFT"], &[to("TRASH")]), "DRAFT");
    }
}
