//! Schickt eigene Änderungen an Mails, Terminen und Kontakten aus der
//! allgemeinen Outbox (`pending_op`) an den Anbieter.

use std::collections::BTreeSet;
use std::sync::Arc;

use tauri::AppHandle;

use super::calendar::{CALENDAR_CHANGES_EVENT, emit_sync};
use super::contacts::{CONTACT_CHANGES_EVENT, ContactChangesSummary};
use super::emit_for;
use crate::accounts::AccountState;
use crate::error::CommandResult;
use crate::sync::{self, PendingReport};

/// Ereignis, wenn sich eigene Änderungen an Mails verändert haben
/// (angenommen, verschoben, abgelehnt).
pub const MAIL_CHANGES_EVENT: &str = "mail-changes";

impl AccountState {
    /// Schickt die fälligen eigenen Änderungen an Terminen, Mails und Kontakten an den Anbieter.
    pub(crate) async fn process_pending_now(&self) -> CommandResult<PendingReport> {
        self.sign_out_signal
            .run(async {
                let _pending = self.pending_lock.lock().await;
                Ok(sync::process_pending_ops(&self.db, &self.client()?, self.id()).await?)
            })
            .await
    }
}

/// Schickt eigene Änderungen an Terminen, Mails und Kontakten an den Anbieter und
/// meldet der Oberfläche, wo sich etwas getan hat. Gibt die Kalender zurück,
/// die danach abgeglichen werden sollten, damit Serien und Antworten vom
/// Anbieter kommen.
pub(crate) async fn process_pending_changes(
    app: &AppHandle,
    account: &AccountState,
) -> BTreeSet<String> {
    process_and_report(app, account)
        .await
        .map(|report| report.calendars)
        .unwrap_or_default()
}

/// Wie `spawn_pending_changes`, wartet aber und gibt den Bericht zurück;
/// `None`, wenn sich gerade nichts abarbeiten lässt, etwa abgemeldet.
pub(crate) async fn send_pending_changes(
    app: &AppHandle,
    account: &AccountState,
) -> Option<PendingReport> {
    let report = process_and_report(app, account).await?;
    if !report.calendars.is_empty() {
        let synced = account.sync_calendar_now(false, &report.calendars).await;
        emit_sync(app, account, synced);
    }
    Some(report)
}

async fn process_and_report(app: &AppHandle, account: &AccountState) -> Option<PendingReport> {
    let report = account.process_pending_now().await.ok()?;
    if report.events_changed {
        emit_for(app, account, CALENDAR_CHANGES_EVENT, ());
    }
    if report.mail_changed {
        emit_for(app, account, MAIL_CHANGES_EVENT, ());
    }
    if report.contacts_changed {
        let summary = ContactChangesSummary::new(&report.created_contacts);
        emit_for(app, account, CONTACT_CHANGES_EVENT, summary);
    }
    Some(report)
}

/// Arbeitet die allgemeine Outbox sofort ab, etwa nach einer neuen Änderung.
pub(crate) fn spawn_pending_changes(app: AppHandle, account: Arc<AccountState>) {
    tauri::async_runtime::spawn(async move {
        send_pending_changes(&app, &account).await;
    });
}
