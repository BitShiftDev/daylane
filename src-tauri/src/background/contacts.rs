//! Abgleich der Kontakte eines Kontos.

use std::time::Duration;

use serde::Serialize;
use tauri::AppHandle;

use super::emit_for;
use crate::accounts::AccountState;
use crate::db;
use crate::error::{CommandResult, ErrorKind};
use crate::provider::{Provider, ProviderError};
use crate::sync::{self, SyncError};

/// Kontakte ändern sich selten; sie werden im Hintergrund höchstens so oft
/// abgeglichen.
pub const CONTACTS_INTERVAL: Duration = Duration::from_secs(15 * 60);

/// Ereignis nach jedem Kontaktabgleich im Hintergrund, mit `ContactsSyncSummary`.
pub const CONTACTS_SYNCED_EVENT: &str = "contacts-synced";
/// Ereignis nach einem fehlgeschlagenen Kontaktabgleich im Hintergrund, mit `CommandError`.
pub const CONTACTS_SYNC_FAILED_EVENT: &str = "contacts-sync-failed";
/// Ereignis, wenn sich eigene Änderungen an Kontakten verändert haben
/// (angenommen, verschoben, abgelehnt), mit `ContactChangesSummary`.
pub const CONTACT_CHANGES_EVENT: &str = "contact-changes";

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContactsSyncSummary {
    folders_changed: usize,
    contacts_changed: usize,
}

impl AccountState {
    /// Gleicht Kontaktordner und Kontakte ab, wenn `force` gesetzt oder es
    /// fällig ist. `None`, wenn nichts zu tun war.
    pub(crate) async fn sync_contacts_now(
        &self,
        force: bool,
    ) -> CommandResult<Option<ContactsSyncSummary>> {
        self.sign_out_signal
            .run(self.sync_contacts_locked(force))
            .await
    }

    async fn sync_contacts_locked(
        &self,
        force: bool,
    ) -> CommandResult<Option<ContactsSyncSummary>> {
        let _sync = self.contacts_lock.lock().await;
        if !force && !self.contacts_interval.is_due() {
            return Ok(None);
        }
        let account_id = self.id();
        let client = self.client()?;
        let provider = client.contacts().ok_or(ProviderError::Unsupported)?;

        let folders_report = sync::sync_contact_folders(&self.db, provider, account_id).await?;
        let mut contacts_changed = 0;
        for folder in db::list_contact_folders(&self.db, account_id).await? {
            match sync::sync_contacts(&self.db, provider, account_id, &folder).await {
                Ok(report) => contacts_changed += report.upserted + report.removed,
                // Ein Ordner, der gerade verschwunden ist, soll die übrigen
                // nicht aufhalten; der nächste Ordnerabgleich räumt ihn weg.
                Err(SyncError::Provider(
                    ProviderError::Forbidden(_) | ProviderError::NotFound(_),
                )) if !folder.is_default => {}
                Err(e) => return Err(e.into()),
            }
        }
        self.contacts_interval.done();
        Ok(Some(ContactsSyncSummary {
            folders_changed: folders_report.upserted + folders_report.removed,
            contacts_changed,
        }))
    }
}

/// Gleicht die Kontakte ab, wenn es fällig ist, und meldet das Ergebnis der
/// Oberfläche.
pub(crate) async fn sync_contacts_if_due(app: &AppHandle, account: &AccountState) {
    match account.sync_contacts_now(false).await {
        Ok(Some(summary)) => emit_for(app, account, CONTACTS_SYNCED_EVENT, summary),
        Ok(None) => {}
        Err(e) if e.kind == ErrorKind::SignedOut => {}
        Err(e) => emit_for(app, account, CONTACTS_SYNC_FAILED_EVENT, e),
    }
}

/// Neuer Kontakt, den der Anbieter angelegt hat: lokale und neue ID.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatedContact {
    local_id: String,
    id: String,
}

/// Inhalt von `CONTACT_CHANGES_EVENT`.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContactChangesSummary {
    pub(crate) created: Vec<CreatedContact>,
}

impl ContactChangesSummary {
    pub(crate) fn new(created: &[(String, String)]) -> Self {
        Self {
            created: created
                .iter()
                .map(|(local_id, id)| CreatedContact {
                    local_id: local_id.clone(),
                    id: id.clone(),
                })
                .collect(),
        }
    }
}
