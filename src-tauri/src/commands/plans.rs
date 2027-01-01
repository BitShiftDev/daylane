//! Mails einplanen: Eine Mail aus dem Posteingang bekommt einen Platz im Tag.
//! Die Uhrzeit liegt nur lokal in der verschlüsselten Datenbank; beim Anbieter
//! wird die Mail gekennzeichnet, außer in geteilten Postfächern.

use serde::Serialize;
use tauri::{AppHandle, State};

use super::{AppState, CommandError, CommandResult, ErrorKind};
use crate::accounts::AccountState;
use crate::auth;
use crate::background::pending::spawn_pending_changes;
use crate::civil::parse_utc;
use crate::db;
use crate::sync::mail_plan;
use crate::texts;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MailPlan {
    message_id: String,
    folder_id: String,
    conversation_id: Option<String>,
    subject: Option<String>,
    from_name: Option<String>,
    from_address: Option<String>,
    /// UTC, `YYYY-MM-DDTHH:MM:SSZ`.
    start: String,
}

/// Eingeplante Mails im Posteingang, früheste zuerst, auch von vergangenen Tagen.
#[tauri::command]
pub async fn mail_plans(
    state: State<'_, AppState>,
    account_id: String,
) -> CommandResult<Vec<MailPlan>> {
    let account = state.account(&account_id)?;
    Ok(db::mail_plans(&state.db, account.id())
        .await?
        .into_iter()
        .map(|p| MailPlan {
            message_id: p.message_id,
            folder_id: p.folder_id,
            conversation_id: p.conversation_id,
            subject: p.subject,
            from_name: p.from_name,
            from_address: p.from_address,
            start: p.start_at,
        })
        .collect())
}

/// Legt eine Mail auf den Zeitpunkt `start` oder verlegt sie dorthin.
#[tauri::command]
pub async fn plan_mail(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
    message_id: String,
    start: String,
) -> CommandResult<()> {
    let account = state.account(&account_id)?;
    if account.plan_mail(&message_id, &start).await? {
        spawn_pending_changes(app, account);
    }
    Ok(())
}

/// Nimmt einer Mail ihren Platz; sie steht dann wieder unter „Angekommen“.
#[tauri::command]
pub async fn unplan_mail(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
    message_id: String,
) -> CommandResult<()> {
    let account = state.account(&account_id)?;
    if account.unplan_mail(&message_id).await? {
        spawn_pending_changes(app, account);
    }
    Ok(())
}

impl AccountState {
    pub(super) async fn plan_mail(&self, id: &str, start: &str) -> CommandResult<bool> {
        self.require(|c| c.changes_mail)?;
        if parse_utc(start).is_none() {
            return Err(CommandError::new(
                ErrorKind::Invalid,
                texts::mail::plan_time_invalid(),
            ));
        }
        let (is_own, op_id) = (self.mailbox.is_none(), auth::pkce::random_token());
        Ok(mail_plan::plan(&self.db, self.id(), id, start, is_own, &op_id).await?)
    }

    pub(super) async fn unplan_mail(&self, id: &str) -> CommandResult<bool> {
        self.require(|c| c.changes_mail)?;
        let op_id = auth::pkce::random_token();
        Ok(mail_plan::unplan(&self.db, self.id(), id, &op_id).await?)
    }
}
