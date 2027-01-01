//! Eigene Änderungen an Mails: gelesen, markiert und der Platz.
//!
//! Gmail verschiebt nichts, es gibt einer Mail Labels und nimmt ihr welche. Jede Änderung nennt
//! dabei ihr Ziel vollständig, unabhängig davon, was die Mail vorher trug. Deshalb darf man sie
//! nach einer verlorenen Antwort wiederholen, und von mehreren derselben Art gilt die letzte.
//!
//! Wohin eine Mail damit kommt, folgt erst aus allen ihren Labels ([`Place::of_mail`]): Eine an
//! sich selbst liegt archiviert in „Gesendet“.

use std::collections::BTreeSet;

use serde::Serialize;

use super::comparison::current_labels;
use super::http::cost;
use super::places::{Place, relabeled};
use super::{GoogleClient, places};
use crate::model::{MailOp, Message, MessageFlags};
use crate::provider::ProviderError;

/// Labels, die eine Mail danach trägt und die sie danach nicht trägt.
#[derive(Debug, Default, PartialEq, Eq, Serialize)]
struct LabelChange {
    #[serde(rename = "addLabelIds", skip_serializing_if = "Vec::is_empty")]
    add: Vec<&'static str>,
    #[serde(rename = "removeLabelIds", skip_serializing_if = "Vec::is_empty")]
    remove: Vec<&'static str>,
}

impl LabelChange {
    fn set(&mut self, label: &'static str, has: bool) {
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

    /// `None`, wenn es die Änderung bei Gmail nicht gibt.
    fn of(op: &MailOp) -> Option<Self> {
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
    change: &LabelChange,
) -> Result<Option<Message>, ProviderError> {
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Answer {
        label_ids: Option<BTreeSet<String>>,
    }
    let path = ["messages", message_id, "modify"];
    match client.post::<Answer>(cost::MODIFY, &path, change).await {
        Ok(Answer {
            label_ids: Some(labels),
        }) => Ok(Some(relabeled(message_id.to_owned(), labels))),
        // Angenommen ist die Änderung. Ohne Labels in der Antwort ist offen, ob die Mail keine
        // mehr trägt oder Gmail sie nur nicht nennt.
        Ok(Answer { label_ids: None }) | Err(ProviderError::InvalidResponse(_)) => {
            current(client, message_id).await
        }
        Err(ProviderError::NotFound(_)) => Ok(None),
        Err(e) => Err(e),
    }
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
