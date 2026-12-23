//! Mailordner anlegen, umbenennen, löschen und zurückholen. Die Arbeit macht
//! `sync::folder_ops`, direkt beim Anbieter und deshalb nur mit Verbindung.

use std::future::Future;
use std::sync::Arc;

use tauri::{AppHandle, State};

use super::calendar::process_pending_changes;
use super::{AppState, CommandError, CommandResult, ErrorKind, KeyringSession};
use crate::graph::http::GraphClient;
use crate::sync::folder_ops::{self, FolderError, Trashed};

impl From<FolderError> for CommandError {
    fn from(e: FolderError) -> Self {
        match e {
            FolderError::Invalid(message) => Self::new(ErrorKind::Invalid, message),
            FolderError::Missing => Self::new(ErrorKind::NotFound, e.to_string()),
            FolderError::Provider(e) => {
                let mut error = Self::from(e);
                if error.kind == ErrorKind::Network {
                    error.message = "Ordner lassen sich nur mit Verbindung ändern.".into();
                }
                error
            }
            FolderError::Db(e) => e.into(),
        }
    }
}

impl AppState {
    /// Führt eine Änderung an Ordnern aus, während kein Abgleich läuft: Der
    /// könnte sonst den Stand davor zurückschreiben.
    async fn change_folders<T, F>(
        &self,
        change: impl FnOnce(GraphClient<Arc<KeyringSession>>, String) -> F,
    ) -> CommandResult<T>
    where
        F: Future<Output = Result<T, FolderError>>,
    {
        self.sign_out_signal
            .run(async {
                let _sync = self.sync_lock.lock().await;
                let session = self.session().await?;
                let account_id = session.account_id().to_owned();
                Ok(change(self.graph(&session), account_id).await?)
            })
            .await
    }
}

/// Legt einen Ordner an und gibt seine ID zurück.
#[tauri::command]
pub async fn create_mail_folder(
    state: State<'_, AppState>,
    parent_id: Option<String>,
    name: String,
) -> CommandResult<String> {
    let db = &state.db;
    state
        .change_folders(|graph, account_id| async move {
            folder_ops::create(db, &graph, &account_id, parent_id.as_deref(), &name)
                .await
                .map(|folder| folder.id)
        })
        .await
}

#[tauri::command]
pub async fn rename_mail_folder(
    state: State<'_, AppState>,
    folder_id: String,
    name: String,
) -> CommandResult<()> {
    let db = &state.db;
    state
        .change_folders(|graph, account_id| async move {
            folder_ops::rename(db, &graph, &account_id, &folder_id, &name).await
        })
        .await
}

/// Verschiebt einen Ordner nach „Gelöschte Elemente“ und gibt zurück, woher
/// er kam, damit `restore_mail_folder` ihn wieder dorthin bringt.
#[tauri::command]
pub async fn trash_mail_folder(
    state: State<'_, AppState>,
    folder_id: String,
) -> CommandResult<Trashed> {
    let db = &state.db;
    state
        .change_folders(|graph, account_id| async move {
            folder_ops::trash(db, &graph, &account_id, &folder_id).await
        })
        .await
}

#[tauri::command]
pub async fn restore_mail_folder(
    state: State<'_, AppState>,
    folder_id: String,
    parent_id: Option<String>,
    name: String,
) -> CommandResult<()> {
    let db = &state.db;
    state
        .change_folders(|graph, account_id| async move {
            let parent_id = parent_id.as_deref();
            folder_ops::restore(db, &graph, &account_id, &folder_id, parent_id, &name).await
        })
        .await
}

/// Löscht einen Ordner aus „Gelöschte Elemente“ endgültig. Vorher gehen
/// wartende Änderungen an den Anbieter, damit dort keine Mail mehr in dem
/// Ordner liegt, die hier schon woanders ist.
#[tauri::command]
pub async fn delete_mail_folder(
    app: AppHandle,
    state: State<'_, AppState>,
    folder_id: String,
) -> CommandResult<()> {
    process_pending_changes(&app).await;
    let db = &state.db;
    state
        .change_folders(|graph, account_id| async move {
            folder_ops::delete_forever(db, &graph, &account_id, &folder_id).await
        })
        .await
}
