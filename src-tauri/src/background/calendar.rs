//! Abgleich der Kalender eines Kontos.

use std::collections::BTreeSet;
use std::time::Duration;

use serde::Serialize;
use tauri::AppHandle;

use super::emit_for;
use crate::accounts::AccountState;
use crate::civil::now_seconds;
use crate::db;
use crate::error::{CommandResult, ErrorKind};
use crate::provider::{Provider, ProviderError};
use crate::sync::{self, SyncError};

/// Weitere Kalender (ohne Delta) und die Kalenderliste werden im Hintergrund
/// höchstens so oft abgefragt; der Standardkalender bei jedem Abruf.
pub const OTHER_CALENDARS_INTERVAL: Duration = Duration::from_secs(15 * 60);

/// Ereignis nach jedem Kalenderabgleich im Hintergrund, mit `CalendarSyncSummary`.
pub const CALENDAR_SYNCED_EVENT: &str = "calendar-synced";
/// Ereignis nach einem fehlgeschlagenen Kalenderabgleich im Hintergrund, mit `CommandError`.
pub const CALENDAR_SYNC_FAILED_EVENT: &str = "calendar-sync-failed";
/// Ereignis, wenn sich eigene Änderungen an Terminen verändert haben
/// (angenommen, verschoben, abgelehnt).
pub const CALENDAR_CHANGES_EVENT: &str = "calendar-changes";

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarSyncSummary {
    pub(crate) calendars_changed: usize,
    pub(crate) events_changed: usize,
}

impl AccountState {
    /// Gleicht den Standardkalender ab; mit `everything` oder wenn es fällig
    /// ist auch die Kalenderliste und die weiteren Kalender, außerdem immer
    /// die Kalender in `also` (etwa nach eigenen Änderungen).
    pub(crate) async fn sync_calendar_now(
        &self,
        everything: bool,
        also: &BTreeSet<String>,
    ) -> CommandResult<CalendarSyncSummary> {
        self.sign_out_signal
            .run(self.sync_calendar_locked(everything, also))
            .await
    }

    async fn sync_calendar_locked(
        &self,
        everything: bool,
        also: &BTreeSet<String>,
    ) -> CommandResult<CalendarSyncSummary> {
        let _sync = self.calendar_lock.lock().await;
        if self.has_local_calendar() {
            return self.refresh().await;
        }
        let account_id = self.id();
        let client = self.client()?;
        let provider = client.calendar().ok_or(ProviderError::Unsupported)?;

        let due = everything || self.other_calendars_interval.is_due();
        let mut calendars = db::list_calendars(&self.db, account_id).await?;
        let mut calendars_changed = 0;
        if due || calendars.is_empty() {
            let report = sync::sync_calendar_list(&self.db, provider, account_id).await?;
            calendars_changed = report.upserted + report.removed;
            calendars = db::list_calendars(&self.db, account_id).await?;
        }

        let window = sync::window_around(now_seconds());
        let mut events_changed = 0;
        for calendar in calendars
            .iter()
            .filter(|c| c.is_default || due || also.contains(&c.id))
        {
            match sync::sync_events(&self.db, provider, account_id, calendar, &window).await {
                Ok(report) => events_changed += report.upserted + report.removed,
                // Ein freigegebener Kalender, auf den der Zugriff fehlt, soll
                // die übrigen nicht aufhalten.
                Err(SyncError::Provider(
                    ProviderError::Forbidden(_) | ProviderError::NotFound(_),
                )) if !calendar.is_default => {}
                Err(e) => return Err(e.into()),
            }
        }
        if due {
            self.other_calendars_interval.done();
        }
        Ok(CalendarSyncSummary {
            calendars_changed,
            events_changed,
        })
    }
}

/// Meldet das Ergebnis eines Kalenderabgleichs der Oberfläche.
pub(crate) fn emit_sync(
    app: &AppHandle,
    account: &AccountState,
    result: CommandResult<CalendarSyncSummary>,
) {
    match result {
        Ok(summary) => emit_for(app, account, CALENDAR_SYNCED_EVENT, summary),
        Err(e) if e.kind == ErrorKind::SignedOut => {}
        Err(e) => emit_for(app, account, CALENDAR_SYNC_FAILED_EVENT, e),
    }
}
