//! „Angekommen“ in der neuen Oberfläche: Beginn, Ordner für Erledigtes und
//! von Hand sortierte Absender. Alles liegt nur lokal in der verschlüsselten
//! Datenbank und verschwindet beim Abmelden.

use serde::Serialize;
use tauri::State;

use super::{AppState, CommandError, CommandResult, ErrorKind};
use crate::db;
use crate::texts;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SenderGroup {
    address: String,
    is_person: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArrivedState {
    /// Ältere Mails erscheinen nur im Posteingang, UTC.
    since: String,
    done_folder_id: Option<String>,
    senders: Vec<SenderGroup>,
}

/// Stand für „Angekommen“; der erste Aufruf legt den Beginn fest.
#[tauri::command]
pub async fn arrived_state(
    state: State<'_, AppState>,
    account_id: String,
) -> CommandResult<ArrivedState> {
    let account = state.account(&account_id)?;
    let account_id = account.id();
    Ok(ArrivedState {
        since: db::arrived_since(&state.db, account_id).await?,
        done_folder_id: db::done_folder(&state.db, account_id).await?,
        senders: db::sender_groups(&state.db, account_id)
            .await?
            .into_iter()
            .map(|s| SenderGroup {
                address: s.address,
                is_person: s.is_person,
            })
            .collect(),
    })
}

/// Sortiert einen Absender zu den Menschen oder den automatischen Mails.
#[tauri::command]
pub async fn set_sender_group(
    state: State<'_, AppState>,
    account_id: String,
    address: String,
    is_person: bool,
) -> CommandResult<()> {
    if address.trim().is_empty() {
        return Err(CommandError::new(
            ErrorKind::Invalid,
            texts::mail::sender_without_address(),
        ));
    }
    let account = state.account(&account_id)?;
    db::set_sender_group(&state.db, account.id(), &address, is_person).await?;
    Ok(())
}

/// Merkt sich, wohin Erledigtes geht, wenn es keinen Archivordner gibt.
#[tauri::command]
pub async fn set_done_folder(
    state: State<'_, AppState>,
    account_id: String,
    folder_id: String,
) -> CommandResult<()> {
    let account = state.account(&account_id)?;
    let account_id = account.id();
    if !db::folder_exists(&state.db, account_id, &folder_id).await? {
        return Err(CommandError::new(
            ErrorKind::Invalid,
            texts::folders::not_there(),
        ));
    }
    db::set_done_folder(&state.db, account_id, &folder_id).await?;
    Ok(())
}
