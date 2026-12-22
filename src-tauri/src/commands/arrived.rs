//! „Angekommen“ in der neuen Oberfläche: Beginn, Ordner für Erledigtes und
//! von Hand sortierte Absender. Alles liegt nur lokal in der verschlüsselten
//! Datenbank und verschwindet beim Abmelden.

use serde::Serialize;
use tauri::State;

use super::{AppState, CommandError, CommandResult, ErrorKind};
use crate::db;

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
pub async fn arrived_state(state: State<'_, AppState>) -> CommandResult<ArrivedState> {
    let session = state.session().await?;
    let account_id = session.account_id();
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
    address: String,
    is_person: bool,
) -> CommandResult<()> {
    if address.trim().is_empty() {
        return Err(CommandError::new(
            ErrorKind::Invalid,
            "Der Absender hat keine Adresse.",
        ));
    }
    let session = state.session().await?;
    db::set_sender_group(&state.db, session.account_id(), &address, is_person).await?;
    Ok(())
}

/// Merkt sich, wohin Erledigtes geht, wenn es keinen Archivordner gibt.
#[tauri::command]
pub async fn set_done_folder(state: State<'_, AppState>, folder_id: String) -> CommandResult<()> {
    let session = state.session().await?;
    let account_id = session.account_id();
    if !db::folder_exists(&state.db, account_id, &folder_id).await? {
        return Err(CommandError::new(
            ErrorKind::Invalid,
            "Den Ordner gibt es nicht.",
        ));
    }
    db::set_done_folder(&state.db, account_id, &folder_id).await?;
    Ok(())
}
