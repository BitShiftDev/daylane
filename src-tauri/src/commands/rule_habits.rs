//! Regeln ohne Aufwand: Vorschläge aus dem, was jemand von Hand wegräumt, und
//! der passende Ordner für eine Regel aus einer Mail (`sync/rule_habits.rs`).

use tauri::State;

use super::{AppState, CommandResult};
use crate::db;
use crate::sync::rule_habits::{self, Suggestion};

impl AppState {
    /// Sind Vorschläge für Regeln eingeschaltet?
    pub(super) fn suggests_rules(&self) -> bool {
        let slot = self.settings.read().expect("Sperre nicht vergiftet");
        slot.settings.mail.suggest_rules
    }
}

/// Eine Regel, die sich lohnen könnte; `None`, wenn es keine gibt oder
/// Vorschläge abgeschaltet sind.
#[tauri::command]
pub async fn rule_suggestion(state: State<'_, AppState>) -> CommandResult<Option<Suggestion>> {
    if !state.suggests_rules() {
        return Ok(None);
    }
    let session = state.session().await?;
    Ok(rule_habits::suggest(&state.db, session.account_id()).await?)
}

/// Schlägt für diesen Absender nie wieder etwas vor.
#[tauri::command]
pub async fn decline_rule_suggestion(
    state: State<'_, AppState>,
    address: String,
) -> CommandResult<()> {
    let session = state.session().await?;
    db::decline_suggestion(&state.db, session.account_id(), &address).await?;
    Ok(())
}

/// Eigener Ordner, in dem die meisten Mails dieses Absenders liegen.
#[tauri::command]
pub async fn sender_folder(
    state: State<'_, AppState>,
    address: String,
) -> CommandResult<Option<String>> {
    let session = state.session().await?;
    Ok(db::usual_folder(&state.db, session.account_id(), &address).await?)
}
