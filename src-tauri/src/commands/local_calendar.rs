//! Der lokale Kalender eines IMAP-Kontos, siehe `crate::local_calendar`.

use serde::Serialize;
use tauri::State;

use super::{AppState, CommandResult};
use crate::accounts::AccountState;
use crate::db;

/// Der lokale Kalender eines Kontos, das einen haben kann.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalCalendar {
    /// Eingeschaltet; erst dann hat das Konto einen Kalender.
    pub(super) on: bool,
    /// Er enthält Termine, auch wenn er ausgeschaltet ist.
    pub(super) has_events: bool,
}

impl LocalCalendar {
    /// `None`, wenn das Konto keinen lokalen Kalender haben kann.
    pub(super) async fn of(account: &AccountState) -> sqlx::Result<Option<Self>> {
        if account.local_calendar.is_none() {
            return Ok(None);
        }
        Ok(Some(Self {
            on: account.has_local_calendar(),
            has_events: db::has_local_events(&account.db, account.id()).await?,
        }))
    }
}

/// Schaltet den lokalen Kalender eines IMAP-Kontos ein oder aus. Seine Termine
/// bleiben gespeichert, bis jemand das Konto abmeldet.
#[tauri::command]
pub async fn set_local_calendar(
    state: State<'_, AppState>,
    account_id: String,
    on: bool,
) -> CommandResult<()> {
    let account = state.person(&account_id)?;
    account.switch_local_calendar(on).await
}
