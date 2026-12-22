//! Mails einplanen: Eine Mail aus dem Posteingang bekommt einen Platz im Tag.
//! Die Uhrzeit liegt nur lokal in der verschlüsselten Datenbank; beim Anbieter
//! wird die Mail gekennzeichnet.

use serde::Serialize;
use tauri::{AppHandle, State};

use super::calendar::spawn_pending_changes;
use super::{AppState, CommandError, CommandResult, ErrorKind};
use crate::auth;
use crate::civil::parse_utc;
use crate::db;
use crate::sync::mail_plan;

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
pub async fn mail_plans(state: State<'_, AppState>) -> CommandResult<Vec<MailPlan>> {
    let session = state.session().await?;
    Ok(db::mail_plans(&state.db, session.account_id())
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
    message_id: String,
    start: String,
) -> CommandResult<()> {
    if parse_utc(&start).is_none() {
        return Err(CommandError::new(
            ErrorKind::Invalid,
            "Der Zeitpunkt ist ungültig.",
        ));
    }
    let session = state.session().await?;
    let changed = mail_plan::plan(
        &state.db,
        session.account_id(),
        &message_id,
        &start,
        &auth::pkce::random_token(),
    )
    .await?;
    if changed {
        spawn_pending_changes(app);
    }
    Ok(())
}

/// Nimmt einer Mail ihren Platz; sie steht dann wieder unter „Angekommen“.
#[tauri::command]
pub async fn unplan_mail(
    app: AppHandle,
    state: State<'_, AppState>,
    message_id: String,
) -> CommandResult<()> {
    let session = state.session().await?;
    let changed = mail_plan::unplan(
        &state.db,
        session.account_id(),
        &message_id,
        &auth::pkce::random_token(),
    )
    .await?;
    if changed {
        spawn_pending_changes(app);
    }
    Ok(())
}
