//! Eigene Änderungen an Mails, Terminen und Kontakten in der allgemeinen
//! Outbox (`pending_op`): der Oberfläche zeigen, was noch
//! wartet oder abgelehnt wurde, mit „Erneut versuchen“ und „Verwerfen“.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};

use super::{AppState, CommandError, CommandResult, ErrorKind};
use crate::accounts::AccountState;
use crate::background::calendar::emit_sync;
use crate::background::pending::spawn_pending_changes;
use crate::db::{self, FolderEntry, OwnLabel, PendingOp};
use crate::model::{MailOp, PendingChange};
use crate::provider::{Provider, ProviderError};
use crate::sync::{SyncError, contact_ops, mail_ops, pending};
use crate::texts;

/// Bereich der Oberfläche, zu dem eine Änderung gehört.
#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ChangeArea {
    Mail,
    Calendar,
    Contacts,
}

impl ChangeArea {
    fn of(change: &PendingChange) -> Self {
        match change {
            PendingChange::Mail(_) => Self::Mail,
            PendingChange::Event(_) => Self::Calendar,
            PendingChange::Contact(_) => Self::Contacts,
        }
    }
}

#[derive(Debug, Serialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ChangeStatus {
    /// Wartet auf den nächsten Versuch.
    Queued,
    /// Vom Anbieter abgelehnt; wartet auf „Erneut versuchen“ oder „Verwerfen“.
    Failed,
}

/// Eine eigene Änderung, die noch nicht beim Anbieter ist.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WaitingChange {
    id: String,
    area: ChangeArea,
    /// `create`, `update`, `delete` oder `respond`, bei Mails `markRead`,
    /// `markUnread`, `flag`, `unflag`, `categorize`, `move` oder `delete`
    /// (endgültig) und `label`.
    action: &'static str,
    /// Betreff, Titel oder Name.
    subject: String,
    /// Zielordner beim Verschieben einer Mail.
    folder_name: Option<String>,
    /// Rolle des Zielordners, etwa `deleteditems` oder `archive`.
    folder_role: Option<String>,
    /// Eigene Labels, die eine Mail bekommt, und solche, die sie verliert; sonst leer.
    added_labels: Vec<String>,
    removed_labels: Vec<String>,
    status: ChangeStatus,
    attempts: i64,
    last_error: Option<String>,
    created_at: String,
    next_attempt_at: String,
}

impl WaitingChange {
    /// `folders` sind die Mailordner des Kontos, `labels` seine eigenen Labels.
    fn new(op: PendingOp, folders: &[FolderEntry], labels: &[OwnLabel]) -> Self {
        let names = |ids: &[String]| {
            let named = |id: &String| labels.iter().find(|own| own.label.id == *id);
            let found = ids.iter().filter_map(named);
            found.map(|own| own.label.name.clone()).collect()
        };
        let (added_labels, removed_labels) = match &op.op {
            PendingChange::Mail(MailOp::Label(op)) => (names(&op.add), names(&op.remove)),
            _ => Default::default(),
        };
        let (action, destination) = match &op.op {
            PendingChange::Mail(mail_op) => mail_action(mail_op),
            other => (other.kind(), None),
        };
        let folder = destination.and_then(|id| folders.iter().find(|f| f.folder.id == id));
        Self {
            area: ChangeArea::of(&op.op),
            action,
            folder_name: folder.and_then(|f| f.shown_name()).map(str::to_owned),
            folder_role: folder.and_then(|f| f.well_known_name.clone()),
            added_labels,
            removed_labels,
            id: op.id,
            subject: op.label,
            status: match op.status {
                db::PendingStatus::Queued => ChangeStatus::Queued,
                db::PendingStatus::Failed => ChangeStatus::Failed,
            },
            attempts: op.attempts,
            last_error: op.last_error,
            created_at: op.created_at,
            next_attempt_at: op.next_attempt_at,
        }
    }
}

/// Name der Aktion in der Oberfläche und der Zielordner beim Verschieben.
fn mail_action(op: &MailOp) -> (&'static str, Option<&str>) {
    match op {
        MailOp::SetRead { is_read: true } => ("markRead", None),
        MailOp::SetRead { is_read: false } => ("markUnread", None),
        MailOp::SetFlag { flagged: true } => ("flag", None),
        MailOp::SetFlag { flagged: false } => ("unflag", None),
        MailOp::Categorize { .. } => ("categorize", None),
        MailOp::Move { destination_id } => ("move", Some(destination_id)),
        MailOp::Label(op) if op.add.is_empty() && op.remove.is_empty() => {
            ("move", op.destination_id.as_deref())
        }
        MailOp::Label(op) => ("label", op.destination_id.as_deref()),
        MailOp::Delete => ("delete", None),
    }
}

/// Eigene Änderungen eines Bereichs, die noch nicht beim Anbieter angekommen
/// sind, älteste zuerst.
#[tauri::command]
pub async fn pending_changes(
    state: State<'_, AppState>,
    account_id: String,
    area: ChangeArea,
) -> CommandResult<Vec<WaitingChange>> {
    let account = match area {
        ChangeArea::Mail => state.account(&account_id)?,
        ChangeArea::Calendar => state.capable(&account_id, |c| c.calendar)?,
        ChangeArea::Contacts => state.capable(&account_id, |c| c.contacts)?,
    };
    account.waiting_changes(area).await
}

/// Versucht eine wartende oder abgelehnte Änderung sofort erneut.
#[tauri::command]
pub async fn retry_pending_change(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
    id: String,
) -> CommandResult<()> {
    let account = state.account(&account_id)?;
    if !db::requeue_op(&state.db, account.id(), &id).await? {
        return Err(CommandError::new(
            ErrorKind::NotFound,
            texts::mail::change_gone(),
        ));
    }
    spawn_pending_changes(app, account);
    Ok(())
}

/// Verwirft eine Änderung; lokal gilt danach wieder der Stand des Anbieters.
/// Mails und Kontakte werden dafür einzeln neu geholt: Offline schlägt das mit
/// `network` fehl, und die Änderung bleibt stehen. Ein Kalender wird danach im
/// Hintergrund vollständig neu abgeglichen.
#[tauri::command]
pub async fn discard_pending_change(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
    id: String,
) -> CommandResult<()> {
    let account = state.account(&account_id)?;
    if let Some(calendar) = account.discard_change(&id).await? {
        tauri::async_runtime::spawn(async move {
            let also = BTreeSet::from([calendar]);
            let synced = account.sync_calendar_now(false, &also).await;
            emit_sync(&app, &account, synced);
        });
    }
    Ok(())
}

impl AccountState {
    pub(super) async fn waiting_changes(
        &self,
        area: ChangeArea,
    ) -> CommandResult<Vec<WaitingChange>> {
        // Nur Mails nennen einen Ordner oder Labels.
        let (folders, labels) = match area {
            ChangeArea::Mail => (
                db::list_folder_entries(&self.db, self.id()).await?,
                db::own_labels(&self.db, self.id()).await?,
            ),
            ChangeArea::Calendar | ChangeArea::Contacts => Default::default(),
        };
        let ops = db::list_pending_ops(&self.db, self.id()).await?;
        Ok(ops
            .into_iter()
            .filter(|op| ChangeArea::of(&op.op) == area)
            .map(|op| WaitingChange::new(op, &folders, &labels))
            .collect())
    }

    /// Verwirft eine Änderung nach den Regeln ihres Bereichs. Gibt den Kalender
    /// zurück, der danach neu abgeglichen werden muss.
    pub(super) async fn discard_change(&self, id: &str) -> CommandResult<Option<String>> {
        let Some(op) = db::get_pending_op(&self.db, self.id(), id).await? else {
            return Ok(None);
        };
        let area = ChangeArea::of(&op.op);
        if area == ChangeArea::Calendar {
            let _pending = self.pending_lock.lock().await;
            let calendar = pending::discard_op(&self.db, self.id(), id).await?;
            if let Some(calendar) = &calendar {
                db::clear_event_sync_states_except(&self.db, self.id(), calendar, "").await?;
            }
            return Ok(calendar);
        }
        let discard = async {
            let _pending = self.pending_lock.lock().await;
            let client = self.client()?;
            let discarded = if area == ChangeArea::Mail {
                mail_ops::discard(&self.db, &client, self.id(), id).await
            } else {
                let contacts = client.contacts().ok_or(ProviderError::Unsupported)?;
                contact_ops::discard(&self.db, contacts, self.id(), id).await
            };
            discarded.map_err(not_discarded)
        };
        self.sign_out_signal.run(discard).await?;
        Ok(None)
    }
}

/// Ohne Verbindung lässt sich eine Änderung nicht verwerfen; sagt, dass sie noch wartet.
fn not_discarded(e: SyncError) -> CommandError {
    let mut error = CommandError::from(e);
    if error.kind == ErrorKind::Network {
        error.message = texts::mail::not_discarded().into();
    }
    error
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use wiremock::{Request, ResponseTemplate};

    use super::super::accounts_tests::Pair;
    use super::*;
    use crate::model::{EditScope, MailAction};

    /// Je eine Änderung an Mail, Termin und Kontakt.
    async fn queue_one_of_each(db: &db::Db, account_id: &str) {
        let mail = db::get_message(db, account_id, "m-1").await.unwrap();
        let archive = MailAction::Archive;
        mail_ops::queue_action(db, account_id, &[mail.unwrap()], &archive, || {
            "op-mail".into()
        })
        .await
        .unwrap();
        let event = db::get_event(db, account_id, "e-1").await.unwrap();
        let event = event.unwrap();
        pending::queue_delete(db, account_id, "op-termin", &event, EditScope::Occurrence)
            .await
            .unwrap();
        let contact = db::get_contact(db, account_id, "k-1").await.unwrap();
        contact_ops::queue_delete(db, account_id, "op-kontakt", &contact.unwrap(), "Jana")
            .await
            .unwrap();
    }

    async fn ids(account: &AccountState, area: ChangeArea) -> Vec<String> {
        let changes = account.waiting_changes(area).await.unwrap();
        changes.into_iter().map(|c| c.id).collect()
    }

    #[tokio::test]
    async fn every_area_lists_only_its_own_changes_in_one_shape() {
        let pair = Pair::new("bereiche", |_, _| ResponseTemplate::new(404)).await;
        queue_one_of_each(&pair.state.db, &pair.a).await;
        let a = pair.account(&pair.a);

        assert_eq!(ids(&a, ChangeArea::Calendar).await, ["op-termin"]);
        assert_eq!(ids(&a, ChangeArea::Contacts).await, ["op-kontakt"]);
        let mails = a.waiting_changes(ChangeArea::Mail).await.unwrap();
        let mut mails = serde_json::to_value(mails).unwrap();
        for time in ["createdAt", "nextAttemptAt"] {
            assert!(mails[0][time].take().is_string());
        }
        assert_eq!(
            mails,
            json!([{
                "id": "op-mail",
                "area": "mail",
                "action": "move",
                "subject": format!("Mail von {}", pair.a),
                "folderName": "Archiv",
                "folderRole": "archive",
                "addedLabels": [],
                "removedLabels": [],
                "status": "queued",
                "attempts": 0,
                "lastError": null,
                "createdAt": null,
                "nextAttemptAt": null,
            }])
        );
        pair.close().await;
    }

    #[tokio::test]
    async fn discarding_follows_the_rules_of_the_area() {
        let graph = |_: &str, request: &Request| match request.url.path() {
            "/v1.0/me/contacts/k-1" => ResponseTemplate::new(200)
                .set_body_json(json!({ "id": "k-1", "parentFolderId": "kontakte" })),
            "/v1.0/me/messages/m-1" => ResponseTemplate::new(200)
                .set_body_json(json!({ "id": "m-1", "parentFolderId": "inbox" })),
            _ => ResponseTemplate::new(404),
        };
        let pair = Pair::new("verwerfen", graph).await;
        let db = &pair.state.db;
        queue_one_of_each(db, &pair.a).await;
        let a = pair.account(&pair.a);

        // Nur ein Termin verlangt danach einen Abgleich seines Kalenders.
        let calendar = a.discard_change("op-termin").await.unwrap();
        assert_eq!(calendar.as_deref(), Some("cal"));
        assert_eq!(a.discard_change("op-mail").await.unwrap(), None);
        assert_eq!(a.discard_change("op-kontakt").await.unwrap(), None);
        assert_eq!(a.discard_change("gibt-es-nicht").await.unwrap(), None);

        assert!(db::list_pending_ops(db, &pair.a).await.unwrap().is_empty());
        let mail = db::get_message(db, &pair.a, "m-1").await.unwrap();
        assert_eq!(mail.unwrap().folder_id, "inbox");
        assert!(db::get_contact(db, &pair.a, "k-1").await.unwrap().is_some());
        pair.close().await;
    }
}
