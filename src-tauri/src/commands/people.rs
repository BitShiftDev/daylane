//! Personenseite: was mit jemandem war und was kommt, aus Mails und Terminen.
//! Gelesen wird nur die lokale Kopie; gespeichert wird dafür nichts.

use serde::Serialize;
use tauri::State;

use super::calendar::EventSummary;
use super::{AppState, CommandResult, MessageSummary};
use crate::civil::format_utc;
use crate::civil::now_seconds;
use crate::db;

/// So viele Mails und je so viele vergangene und kommende Termine.
const MESSAGE_LIMIT: i64 = 200;
const EVENT_LIMIT: i64 = 20;
/// Mehr Adressen hat kein Kontakt.
const MAX_ADDRESSES: usize = 10;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonHistory {
    /// Mails von und an die Person, neueste zuerst.
    messages: Vec<MessageSummary>,
    /// Gemeinsame Termine, früheste zuerst.
    events: Vec<EventSummary>,
}

/// Mails und Termine mit einer Person, die unter `addresses` erreichbar ist.
/// Aus einem geteilten Postfach kommen nur die Mails, die Termine aus dem
/// Kalender des Kontos.
#[tauri::command]
pub async fn person_history(
    state: State<'_, AppState>,
    account_id: String,
    addresses: Vec<String>,
) -> CommandResult<PersonHistory> {
    let account = state.account(&account_id)?;
    let account_id = account.id();
    let addresses = normalize(addresses);
    let messages = db::person_messages(&state.db, account_id, &addresses, MESSAGE_LIMIT).await?;
    let now = format_utc(now_seconds());
    let events = db::person_events(
        &state.db,
        account.person_id(),
        &addresses,
        &now,
        EVENT_LIMIT,
    )
    .await?;
    Ok(PersonHistory {
        messages: messages
            .into_iter()
            .map(|m| MessageSummary::of(account_id, m))
            .collect(),
        events: events
            .into_iter()
            .filter_map(EventSummary::from_event)
            .collect(),
    })
}

fn normalize(addresses: Vec<String>) -> Vec<String> {
    addresses
        .iter()
        .map(|a| a.trim().to_ascii_lowercase())
        .filter(|a| !a.is_empty())
        .take(MAX_ADDRESSES)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_addresses() {
        let given = vec![" Anna@Example.org ".into(), "  ".into()];
        assert_eq!(normalize(given), ["anna@example.org"]);
    }
}
