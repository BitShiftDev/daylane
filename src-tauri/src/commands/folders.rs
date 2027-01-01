//! Mailordner anlegen, umbenennen, löschen und zurückholen. Die Arbeit macht
//! `sync::folder_ops`, direkt beim Anbieter und deshalb nur mit Verbindung.

use std::future::Future;

use tauri::{AppHandle, State};

use super::{AppState, CommandError, CommandResult, ErrorKind};
use crate::accounts::{AccountClient, AccountState};
use crate::background::emit_for;
use crate::background::mail::{MAIL_SYNCED_EVENT, SyncSummary};
use crate::background::pending::process_pending_changes;
use crate::db;
use crate::sync::folder_ops::{self, FolderError, Trashed};
use crate::texts;

impl From<FolderError> for CommandError {
    fn from(e: FolderError) -> Self {
        match e {
            FolderError::Invalid(message) => Self::new(ErrorKind::Invalid, message),
            FolderError::Missing => Self::new(ErrorKind::NotFound, e.to_string()),
            FolderError::Provider(e) => {
                let mut error = Self::from(e);
                if error.kind == ErrorKind::Network {
                    error.message = texts::folders::only_online().into();
                }
                error
            }
            FolderError::Db(e) => e.into(),
        }
    }
}

impl AccountState {
    /// Führt eine Änderung an Ordnern aus, während kein Abgleich läuft: Der
    /// könnte sonst den Stand davor zurückschreiben.
    pub(super) async fn change_folders<T, F>(
        &self,
        change: impl FnOnce(AccountClient) -> F,
    ) -> CommandResult<T>
    where
        F: Future<Output = Result<T, FolderError>>,
    {
        self.require(|c| c.changes_folders)?;
        self.sign_out_signal
            .run(async {
                let _sync = self.sync_lock.lock().await;
                Ok(change(self.client()?).await?)
            })
            .await
    }

    /// Sorgt vor dem Löschen dafür, dass das Postfach einen Ordner für Gelöschtes
    /// hat. Über IMAP kann er fehlen; dann legt Daylane ihn an, wie andere
    /// Programme auch. Gibt zurück, ob sich die Ordner geändert haben.
    pub(super) async fn ensure_trash(&self) -> CommandResult<bool> {
        let known = db::well_known_folder(&self.db, self.id(), folder_ops::TRASH).await?;
        if known.is_some() || self.mail_server().is_none() {
            return Ok(false);
        }
        self.change_folders(|client| async move {
            folder_ops::create_trash(&self.db, &client, self.id()).await
        })
        .await?;
        Ok(true)
    }
}

/// Wie `ensure_trash`; die Oberfläche erfährt vom neuen Ordner.
pub(super) async fn prepare_trash(app: &AppHandle, account: &AccountState) -> CommandResult<()> {
    if account.ensure_trash().await? {
        let summary = SyncSummary {
            folders_changed: 1,
            messages_changed: 0,
        };
        emit_for(app, account, MAIL_SYNCED_EVENT, summary);
    }
    Ok(())
}

/// Legt einen Ordner an und gibt seine ID zurück.
#[tauri::command]
pub async fn create_mail_folder(
    state: State<'_, AppState>,
    account_id: String,
    parent_id: Option<String>,
    name: String,
) -> CommandResult<String> {
    let account = state.account(&account_id)?;
    let (db, account_id) = (&state.db, account.id());
    account
        .change_folders(|client| async move {
            folder_ops::create(db, &client, account_id, parent_id.as_deref(), &name)
                .await
                .map(|folder| folder.id)
        })
        .await
}

#[tauri::command]
pub async fn rename_mail_folder(
    state: State<'_, AppState>,
    account_id: String,
    folder_id: String,
    name: String,
) -> CommandResult<()> {
    let account = state.account(&account_id)?;
    let (db, account_id) = (&state.db, account.id());
    account
        .change_folders(|client| async move {
            folder_ops::rename(db, &client, account_id, &folder_id, &name).await
        })
        .await
}

/// Verschiebt einen Ordner nach „Gelöschte Elemente“ und gibt zurück, woher
/// er kam, damit `restore_mail_folder` ihn wieder dorthin bringt.
#[tauri::command]
pub async fn trash_mail_folder(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
    folder_id: String,
) -> CommandResult<Trashed> {
    let account = state.mailbox_able(&account_id, |c| c.changes_folders)?;
    prepare_trash(&app, &account).await?;
    let (db, account_id) = (&state.db, account.id());
    account
        .change_folders(|client| async move {
            folder_ops::trash(db, &client, account_id, &folder_id).await
        })
        .await
}

#[tauri::command]
pub async fn restore_mail_folder(
    state: State<'_, AppState>,
    account_id: String,
    folder_id: String,
    parent_id: Option<String>,
    name: String,
) -> CommandResult<()> {
    let account = state.account(&account_id)?;
    let (db, account_id) = (&state.db, account.id());
    account
        .change_folders(|client| async move {
            let parent_id = parent_id.as_deref();
            folder_ops::restore(db, &client, account_id, &folder_id, parent_id, &name).await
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
    account_id: String,
    folder_id: String,
) -> CommandResult<()> {
    let account = state.mailbox_able(&account_id, |c| c.changes_folders)?;
    process_pending_changes(&app, &account).await;
    let (db, account_id) = (&state.db, account.id());
    account
        .change_folders(|client| async move {
            folder_ops::delete_forever(db, &client, account_id, &folder_id).await
        })
        .await
}
