//! Kontakte: Abgleich im Hintergrund. Liste, Suche und Details für die
//! Oberfläche folgen mit Phase 4, Schritt 3.

use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use super::{AppState, CommandResult, ErrorKind};
use crate::db;
use crate::graph::ProviderError;
use crate::sync::{self, SyncError};

/// Kontakte ändern sich selten; sie werden im Hintergrund höchstens so oft
/// abgeglichen.
pub const CONTACTS_INTERVAL: Duration = Duration::from_secs(15 * 60);

/// Ereignis nach jedem Kontaktabgleich im Hintergrund, mit `ContactsSyncSummary`.
pub const CONTACTS_SYNCED_EVENT: &str = "contacts-synced";
/// Ereignis nach einem fehlgeschlagenen Kontaktabgleich im Hintergrund, mit `CommandError`.
pub const CONTACTS_SYNC_FAILED_EVENT: &str = "contacts-sync-failed";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContactsSyncSummary {
    folders_changed: usize,
    contacts_changed: usize,
}

impl AppState {
    /// Gleicht Kontaktordner und Kontakte ab, wenn `force` gesetzt oder es
    /// fällig ist. `None`, wenn nichts zu tun war.
    pub(super) async fn sync_contacts_now(
        &self,
        force: bool,
    ) -> CommandResult<Option<ContactsSyncSummary>> {
        let _sync = self.contacts_lock.lock().await;
        let due = force
            || self
                .contacts_synced
                .lock()
                .expect("Sperre nicht vergiftet")
                .is_none_or(|at| at.elapsed() >= CONTACTS_INTERVAL);
        if !due {
            return Ok(None);
        }
        let session = self.session().await?;
        let account_id = session.account_id().to_owned();
        let graph = self.graph(&session);

        let folders_report = sync::sync_contact_folders(&self.db, &graph, &account_id).await?;
        let mut contacts_changed = 0;
        for folder in db::list_contact_folders(&self.db, &account_id).await? {
            match sync::sync_contacts(&self.db, &graph, &account_id, &folder).await {
                Ok(report) => contacts_changed += report.upserted + report.removed,
                // Ein Ordner, der gerade verschwunden ist, soll die übrigen
                // nicht aufhalten; der nächste Ordnerabgleich räumt ihn weg.
                Err(SyncError::Provider(ProviderError::Http {
                    status: 403 | 404, ..
                })) if !folder.is_default => {}
                Err(e) => return Err(e.into()),
            }
        }
        *self.contacts_synced.lock().expect("Sperre nicht vergiftet") = Some(Instant::now());
        Ok(Some(ContactsSyncSummary {
            folders_changed: folders_report.upserted + folders_report.removed,
            contacts_changed,
        }))
    }
}

/// Gleicht die Kontakte ab, wenn es fällig ist, und meldet das Ergebnis der
/// Oberfläche.
pub(super) async fn sync_contacts_if_due(app: &AppHandle) {
    let state = app.state::<AppState>();
    let _ = match state.sync_contacts_now(false).await {
        Ok(Some(summary)) => app.emit(CONTACTS_SYNCED_EVENT, summary),
        Ok(None) => Ok(()),
        Err(e) if e.kind == ErrorKind::SignedOut => Ok(()),
        Err(e) => app.emit(CONTACTS_SYNC_FAILED_EVENT, e),
    };
}
