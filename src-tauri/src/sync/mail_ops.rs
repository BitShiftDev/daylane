//! Mail-Aktionen über die allgemeine Outbox (`pending_op`): Gelesen und
//! Ungelesen, Kennzeichnen, Kategorien, Labels, Verschieben, Archivieren und Löschen.
//!
//! - Jede Aktion wirkt sofort lokal (samt den Zählern der Ordner) und wartet
//!   je Mail als eigene Änderung, bis der Anbieter sie angenommen hat.
//! - Eine noch nicht gesendete Änderung derselben Art an derselben Mail wird
//!   ersetzt statt ergänzt: Wer zweimal umschaltet, löst einen Aufruf aus,
//!   wer zweimal verschiebt, nur den zum letzten Ziel.
//! - Kategorien ersetzt der Anbieter immer als ganze Liste. Deshalb merkt sich
//!   die Änderung nur, was dazukommt und wegfällt, und wendet es beim Senden
//!   auf seinen aktuellen Stand an; jede steht für sich.
//! - Auch bei eigenen Labels (nur Gmail) zählt nur, was dazukommt und wegfällt. Je Mail wartet
//!   davon eine Änderung; mit einem Ziel verschiebt sie die Mail zugleich.
//! - Löschen verschiebt nach „Gelöschte Elemente“; nur dort wird endgültig
//!   gelöscht.
//! - Eine eingeplante Mail verliert beim Wegräumen ihren Platz (`mail_plan`).
//! - Bei Gmail folgt der Platz einer Mail aus ihren Labels. Eine Änderung nennt dort nur, wohin
//!   sie will; wo die Mail dann liegt, sagt `db::relabeling`. Endgültig gelöscht werden dort nur
//!   Entwürfe, denn Labels nehmen sie nicht an, auch nicht das des Papierkorbs; sonst bleiben sie,
//!   wie sie sind.
//! - Danach gilt die Mail, wie der Anbieter sie zurückgibt. Bekommt sie beim
//!   Verschieben eine neue ID (Graph ohne unveränderliche IDs), gelten
//!   spätere Änderungen der neuen ID. Gibt es sie nicht mehr, verschwindet
//!   sie auch lokal.
//! - Verwerfen holt die Mail beim Anbieter neu, damit lokal wieder sein Stand
//!   gilt; ohne Verbindung bleibt die Änderung stehen.

use std::collections::HashSet;

use super::pending::Step;
use super::{SyncError, mail_plan, with_retry};
use crate::db::{self, Db, MissingMail, NewPendingOp, PendingOp};
use crate::google::Place;
use crate::model::{
    LabelOp, MailAction, MailOp, Message, MessageFlags, PendingChange, change_categories,
};
use crate::provider::{MailProvider, ProviderError};
use crate::texts;

const INBOX: &str = "inbox";
const ARCHIVE: &str = "archive";
const DELETED_ITEMS: &str = "deleteditems";

/// So viele Labels lassen sich auf einmal geben, und so viele nehmen.
const MAX_LABELS: usize = 100;

#[derive(Debug, thiserror::Error)]
pub enum ActionError {
    /// Die Aktion passt nicht, etwa Archivieren ohne Archivordner.
    #[error("{0}")]
    Invalid(String),
    #[error(transparent)]
    Db(#[from] sqlx::Error),
}

/// Die Liste, aus der eine Aktion kommt: ein Ordner oder, mit `label_id`, die Ansicht eines
/// Labels (nur Gmail). Dort ist `folder_id` der Ordner der genannten Mail.
#[derive(Debug, Clone, Copy)]
pub struct Listed<'a> {
    pub folder_id: &'a str,
    pub label_id: Option<&'a str>,
}

impl<'a> From<&'a str> for Listed<'a> {
    fn from(folder_id: &'a str) -> Self {
        Self {
            folder_id,
            label_id: None,
        }
    }
}

/// Die Mails einer [`Listed`], soweit sie nicht schon ihr Ordner nennt.
enum Members<'a> {
    InFolder(&'a str),
    WithLabel(HashSet<String>),
}

impl<'a> Members<'a> {
    async fn of(db: &Db, account_id: &str, list: Listed<'a>) -> sqlx::Result<Self> {
        Ok(match list.label_id {
            None => Self::InFolder(list.folder_id),
            Some(label) => Self::WithLabel(db::labeled_ids(db, account_id, label).await?),
        })
    }

    fn contains(&self, message: &Message) -> bool {
        match self {
            Self::InFolder(id) => message.folder_id == *id,
            Self::WithLabel(ids) => ids.contains(&message.id),
        }
    }
}

/// Die Mails, die eine Aktion betrifft. Mit `whole_conversations` steht
/// jede ID für ihre Konversation, wie man sie in `list` sieht:
///
/// - Gelesen und Kennzeichnung entfernen gelten für alle ihre Mails,
/// - Ungelesen und Kennzeichnen nur für die genannte (neueste) Mail,
/// - Verschieben, Archivieren und Löschen für ihre Mails in diesem Ordner;
///   eigene Antworten in „Gesendete Elemente“ bleiben, wo sie sind. In der Ansicht eines Labels
///   gelten sie allen, die es tragen, auch den eigenen Antworten, aber keinem Entwurf. Zum
///   Archivieren gehören auch eingeplante Mails, die schon dort liegen: Ihre Einplanung ist damit erledigt.
/// - Ein Entwurf bei Gmail verschwindet beim Löschen endgültig, also nur, wenn er selbst genannt ist.
/// - Labels gelten für alle ihre Mails; ihren Platz wechseln dabei nur die, die auch das
///   Verschieben träfe ([`queue_labels`]).
pub async fn affected_messages(
    db: &Db,
    account_id: &str,
    list: impl Into<Listed<'_>>,
    message_ids: &[String],
    whole_conversations: bool,
    action: &MailAction,
) -> sqlx::Result<Vec<Message>> {
    let list = list.into();
    let removes = matches!(
        action,
        MailAction::Archive | MailAction::Delete | MailAction::Move { .. }
    );
    let members = Members::of(db, account_id, list).await?;
    let spares_drafts = *action == MailAction::Delete
        && db::is_gmail(&mut *db.acquire().await?, account_id).await?;
    let archived = if whole_conversations && *action == MailAction::Archive {
        db::archived_plans(db, account_id).await?
    } else {
        HashSet::new()
    };
    let mut seen = HashSet::new();
    let mut found = Vec::new();
    for id in message_ids {
        let expand =
            whole_conversations && !matches!(action, MailAction::MarkUnread | MailAction::Flag);
        let messages = if expand {
            db::conversation_messages_with_copies(db, account_id, list.folder_id, id).await?
        } else {
            db::get_message(db, account_id, id)
                .await?
                .into_iter()
                .collect()
        };
        for message in messages {
            let spared = spares_drafts && is_gmail_draft(&message);
            let listed = message.id == *id
                || (members.contains(&message) && !spared)
                || archived.contains(&message.id);
            if (!removes || listed) && seen.insert(message.id.clone()) {
                found.push(message);
            }
        }
    }
    Ok(found)
}

/// Wendet eine Aktion auf die Mails lokal an und reiht je Mail eine
/// Änderung ein. `next_id` liefert die IDs der Änderungen. Gibt die Zahl
/// der Mails zurück, an denen sich etwas ändert, das zum Anbieter muss.
pub async fn queue_action(
    db: &Db,
    account_id: &str,
    messages: &[Message],
    action: &MailAction,
    mut next_id: impl FnMut() -> String,
) -> Result<usize, ActionError> {
    let role =
        |name: &'static str| async move { db::well_known_folder(db, account_id, name).await };
    let destination = match action {
        MailAction::Archive => Some(
            role(ARCHIVE)
                .await?
                .ok_or_else(|| ActionError::Invalid(texts::mail::no_archive().into()))?,
        ),
        MailAction::Delete => Some(role(DELETED_ITEMS).await?.ok_or_else(|| {
            ActionError::Invalid(texts::folders::trash_missing(
                texts::folders::deleted_items(),
            ))
        })?),
        MailAction::Move { folder_id }
        | MailAction::Label {
            folder_id: Some(folder_id),
            ..
        } => {
            if !db::folder_exists(db, account_id, folder_id).await? {
                return Err(ActionError::Invalid(texts::mail::no_target().into()));
            }
            Some(folder_id.clone())
        }
        _ => None,
    };
    let inbox = role(INBOX).await?;

    let mut tx = db::begin_write(db).await?;
    let is_gmail = db::is_gmail(&mut tx, account_id).await?;
    if let MailAction::Label { add, remove, .. } = action {
        require_own_labels(&mut tx, account_id, add, remove).await?;
    }
    if is_gmail
        && let MailAction::Move { folder_id }
        | MailAction::Label {
            folder_id: Some(folder_id),
            ..
        } = action
    {
        require_possible_place(&mut tx, account_id, messages, folder_id).await?;
    }
    let mut changed = 0;
    for message in messages {
        let op = match action {
            MailAction::MarkRead => MailOp::SetRead { is_read: true },
            MailAction::MarkUnread => MailOp::SetRead { is_read: false },
            MailAction::Flag => MailOp::SetFlag { flagged: true },
            MailAction::Unflag => MailOp::SetFlag { flagged: false },
            // Nur in „Gelöschte Elemente“ wird endgültig gelöscht.
            MailAction::Delete
                if !is_gmail && destination.as_deref() == Some(message.folder_id.as_str()) =>
            {
                MailOp::Delete
            }
            MailAction::Delete if is_gmail && is_gmail_draft(message) => MailOp::Delete,
            MailAction::Archive | MailAction::Delete | MailAction::Move { .. } => MailOp::Move {
                destination_id: destination.clone().unwrap_or_default(),
            },
            MailAction::Label { add, remove, .. } => MailOp::Label(LabelOp {
                add: add.clone(),
                remove: remove.clone(),
                destination_id: destination.clone(),
                only_from_inbox: false,
            }),
        };
        // Nur im Posteingang behält eine Mail ihren Platz im Tag. Liegt sie schon am Ziel, hat
        // sie jemand anderswo weggeräumt; fertig ist man mit ihr trotzdem.
        let stays = destination.is_none()
            || (destination == inbox && Some(&message.folder_id) == inbox.as_ref());
        let unplanned =
            !stays && mail_plan::clear(&mut tx, account_id, message, &mut next_id).await?;
        let queued = queue_one(&mut tx, account_id, &next_id(), message, op).await?;
        changed += usize::from(unplanned || queued);
    }
    tx.commit().await?;
    Ok(changed)
}

/// Ob die Mail eines Gmail-Kontos dort ein Entwurf ist.
pub fn is_gmail_draft(message: &Message) -> bool {
    Place::of_folder(&message.folder_id) == Some(Place::Drafts)
}

/// Gibt und nimmt Labels wie [`queue_action`]. Mit einem Ziel ziehen davon nur die Mails um, die
/// auf `list` stehen oder in `ids` genannt sind; die übrigen der Konversation bekommen nur das
/// Label.
pub async fn queue_labels(
    db: &Db,
    account_id: &str,
    list: Listed<'_>,
    ids: &[String],
    messages: &[Message],
    action: &MailAction,
    mut next_id: impl FnMut() -> String,
) -> Result<usize, ActionError> {
    let members = Members::of(db, account_id, list).await?;
    let (moving, staying): (Vec<_>, Vec<_>) = messages
        .iter()
        .cloned()
        .partition(|m| members.contains(m) || ids.contains(&m.id));
    let mut only_labels = action.clone();
    if let MailAction::Label { folder_id, .. } = &mut only_labels {
        *folder_id = None;
    }
    let moved = queue_action(db, account_id, &moving, action, &mut next_id).await?;
    let stayed = queue_action(db, account_id, &staying, &only_labels, next_id).await?;
    Ok(moved + stayed)
}

/// Vergeben lassen sich nur eigene Labels, die es gibt; die von Gmail stehen für Platz und
/// Zustand einer Mail und haben eigene Aktionen.
async fn require_own_labels(
    conn: &mut sqlx::SqliteConnection,
    account_id: &str,
    add: &[String],
    remove: &[String],
) -> Result<(), ActionError> {
    if add.len() > MAX_LABELS || remove.len() > MAX_LABELS {
        return Err(ActionError::Invalid(texts::mail::too_many_labels(
            MAX_LABELS,
        )));
    }
    if add.iter().any(|id| remove.contains(id)) {
        return Err(ActionError::Invalid(
            texts::mail::label_given_and_taken().into(),
        ));
    }
    for id in add.iter().chain(remove) {
        if !db::own_label_exists(&mut *conn, account_id, id).await? {
            return Err(ActionError::Invalid(texts::folders::label_gone().into()));
        }
    }
    Ok(())
}

/// „Gesendet“ und „Entwürfe“ sind bei Gmail Labels, die niemand vergeben kann. Nach „Gesendet“
/// kommt deshalb nur zurück, was von dort stammt.
async fn require_possible_place(
    conn: &mut sqlx::SqliteConnection,
    account_id: &str,
    messages: &[Message],
    folder_id: &str,
) -> Result<(), ActionError> {
    let refused = || ActionError::Invalid(texts::mail::place_not_given().into());
    match Place::of_folder(folder_id) {
        Some(Place::Sent) => {
            for message in messages {
                if !db::has_label(conn, account_id, &message.id, folder_id).await? {
                    return Err(refused());
                }
            }
            Ok(())
        }
        Some(Place::Drafts) => Err(refused()),
        _ => Ok(()),
    }
}

/// Wendet `op` lokal an und reiht sie ein; `false`, wenn sich nichts ändert.
pub(super) async fn queue_one(
    conn: &mut sqlx::SqliteConnection,
    account_id: &str,
    op_id: &str,
    message: &Message,
    mut op: MailOp,
) -> sqlx::Result<bool> {
    let is_gmail = db::is_gmail(conn, account_id).await?;
    match &op {
        _ if is_gmail && op != MailOp::Delete => {
            let Some(change) = db::relabeling(conn, account_id, &message.id, &op).await? else {
                return Ok(false);
            };
            db::show_relabeling(conn, account_id, &message.id, &change).await?;
            op =
                db::supersede_unstarted(conn, account_id, &message.id, change.narrowed(op)).await?;
        }
        // Labels gibt es nur bei Gmail.
        MailOp::Label(_) => return Ok(false),
        MailOp::SetRead { is_read } => {
            if message.is_read.unwrap_or(true) == *is_read {
                return Ok(false);
            }
            db::set_message_read(conn, account_id, message, *is_read).await?;
        }
        MailOp::SetFlag { flagged } => {
            if (message.flag_status.as_deref() == Some("flagged")) == *flagged {
                return Ok(false);
            }
            db::set_message_flag(conn, account_id, &message.id, *flagged).await?;
        }
        MailOp::Categorize { add, remove } => {
            let current = message.categories.as_deref().unwrap_or_default();
            let changed = change_categories(current, add, remove);
            if changed == current {
                return Ok(false);
            }
            db::set_message_categories(conn, account_id, &message.id, &changed).await?;
        }
        MailOp::Move { destination_id } => {
            if message.folder_id == *destination_id {
                return Ok(false);
            }
            db::set_message_folder(conn, account_id, message, destination_id).await?;
        }
        // Was noch wartet, erübrigt sich mit dem Löschen.
        MailOp::Delete => db::drop_unstarted_mail_ops(conn, account_id, &message.id).await?,
    }
    let label = message.subject.as_deref().unwrap_or_default();
    if !matches!(op, MailOp::Delete | MailOp::Categorize { .. })
        && db::replace_unstarted_mail_op(conn, account_id, &message.id, &op, label).await?
    {
        return Ok(true);
    }
    db::insert_pending_op(
        conn,
        account_id,
        &NewPendingOp {
            id: op_id,
            target_id: &message.id,
            calendar_id: None,
            label,
            op: &PendingChange::Mail(op.clone()),
        },
    )
    .await?;
    if op == MailOp::Delete {
        // Erst jetzt, sonst vergisst die Datenbank, wo die Mail bei IMAP liegt.
        db::remove_message_locally(conn, account_id, message).await?;
    }
    Ok(true)
}

/// Schickt eine Mail-Aktion an den Anbieter und übernimmt das Ergebnis.
/// Gibt die neue ID zurück, wenn die Mail beim Verschieben eine bekam.
pub(super) async fn apply<P: MailProvider>(
    db: &Db,
    provider: &P,
    account_id: &str,
    op: &PendingOp,
    target: &str,
) -> Result<Option<String>, Step> {
    let _state = provider.lock_mail_state().await;
    // Ab jetzt lässt sich die Änderung nicht mehr ersetzen; eine weitere
    // Aktion an der Mail folgt als eigene Änderung.
    if !op.started {
        db::mark_op_started(db, account_id, &op.id).await?;
    }
    // Seit der Lauf seine Liste gelesen hat, durfte eine weitere Aktion den
    // Inhalt noch ersetzen oder die Änderung (vor endgültigem Löschen) entfernen.
    let Some(PendingOp {
        op: PendingChange::Mail(mail_op),
        ..
    }) = db::get_pending_op(db, account_id, &op.id).await?
    else {
        return Ok(None);
    };
    let result = match &mail_op {
        MailOp::SetRead { is_read } => {
            let flags = MessageFlags {
                is_read: Some(*is_read),
                ..MessageFlags::default()
            };
            provider.update_message(target, &flags).await?
        }
        MailOp::SetFlag { flagged } => {
            let flags = MessageFlags {
                flagged: Some(*flagged),
                ..MessageFlags::default()
            };
            provider.update_message(target, &flags).await?
        }
        MailOp::Categorize { add, remove } => match provider.get_message(target).await? {
            Some(message) => {
                let current = message.categories.as_deref().unwrap_or_default();
                let changed = change_categories(current, add, remove);
                if changed == current {
                    Some(message)
                } else {
                    let flags = MessageFlags {
                        categories: Some(changed),
                        ..MessageFlags::default()
                    };
                    provider.update_message(target, &flags).await?
                }
            }
            None => None,
        },
        MailOp::Move { destination_id } => {
            match provider.move_message(target, destination_id).await? {
                Some(moved) => Some(moved),
                // Fehlt die Mail oder der Zielordner? Nur im ersten Fall ist
                // die Änderung erledigt.
                None if provider.get_message(target).await?.is_some() => {
                    return Err(Step::Provider(ProviderError::NotFound(
                        texts::mail::target_gone().into(),
                    )));
                }
                None => None,
            }
        }
        MailOp::Label(change) => provider.label_message(target, change).await?,
        MailOp::Delete => {
            provider.delete_message(target).await?;
            let mut tx = db::begin_write(db).await?;
            db::delete_op(&mut tx, account_id, &op.id).await?;
            tx.commit().await?;
            return Ok(None);
        }
    };

    let mut tx = db::begin_write(db).await?;
    db::delete_op(&mut tx, account_id, &op.id).await?;
    let new_id = match result {
        Some(message) => {
            let new_id = (message.id != target).then(|| message.id.clone());
            if new_id.is_some() {
                db::retarget_ops(&mut tx, account_id, target, &message.id).await?;
            }
            db::store_changed_message(&mut tx, account_id, &message).await?;
            if new_id.is_some() {
                // Erst jetzt gibt es beide; das Protokoll der Regeln geht sonst mit der alten.
                db::retarget_rule_log(&mut tx, account_id, target, &message.id).await?;
                db::delete_message_anywhere(&mut tx, account_id, target).await?;
            }
            new_id
        }
        // Beim Anbieter gibt es die Mail nicht mehr.
        None => {
            db::delete_message_anywhere(&mut tx, account_id, target).await?;
            None
        }
    };
    tx.commit().await?;
    Ok(new_id)
}

/// Verwirft eine wartende oder abgelehnte Mail-Aktion und holt die Mail beim
/// Anbieter neu, damit lokal wieder sein Stand gilt (außer bei Feldern, an
/// denen weitere Änderungen warten). Ist der Anbieter nicht erreichbar, bleibt
/// die Änderung stehen: Ohne seinen Stand ließe sie sich lokal nicht
/// zurücknehmen. `false`, wenn es die Änderung nicht (mehr) gibt.
pub async fn discard<P: MailProvider>(
    db: &Db,
    provider: &P,
    account_id: &str,
    op_id: &str,
) -> Result<bool, SyncError> {
    let Some(op) = db::get_pending_op(db, account_id, op_id).await? else {
        return Ok(false);
    };
    if !matches!(op.op, PendingChange::Mail(_)) {
        return Ok(false);
    }
    let _state = provider.lock_mail_state().await;
    let current = with_retry(|| provider.get_message(&op.target_id)).await?;
    let mut tx = db::begin_write(db).await?;
    db::delete_op(&mut tx, account_id, &op.id).await?;
    match current {
        // Mehr als ihre Labels nennt Gmail nicht; der nächste Abgleich holt sie.
        Some(message)
            if message.labels.is_some()
                && !db::message_exists(&mut tx, account_id, &message.id).await? =>
        {
            let missing = MissingMail {
                id: message.id,
                has_attachments: None,
                is_new: false,
            };
            db::note_changed_mail(&mut tx, account_id, &missing).await?;
        }
        Some(message) => db::store_changed_message(&mut tx, account_id, &message).await?,
        None => db::delete_message_anywhere(&mut tx, account_id, &op.target_id).await?,
    }
    tx.commit().await?;
    Ok(true)
}
