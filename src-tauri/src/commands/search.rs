//! Suche in Mails: lokal per Volltextindex, auf Wunsch auch beim Anbieter.

use std::collections::HashSet;

use tauri::{AppHandle, Manager, State};

use super::{AppState, CommandResult, MessageSummary};
use crate::db;
use crate::model::Message;
use crate::provider::MailProvider;

/// So viele Treffer liefert eine Suche höchstens.
const SEARCH_LIMIT: i64 = 200;

/// Mails zu `query`, neueste zuerst, aus allen Ordnern.
///
/// Lokal durchsucht werden Betreff, Absender, Empfänger, Vorschau und die
/// gespeicherten Texte. Mit `include_server` fragt die Suche auch den Anbieter,
/// der das ganze Postfach samt aller Texte kennt; seine Treffer werden
/// gespeichert und mit den lokalen zusammengeführt. Offline schlägt das mit
/// `network` fehl, die lokale Suche (ohne `include_server`) geht immer.
#[tauri::command]
pub async fn search_messages(
    state: State<'_, AppState>,
    account_id: String,
    query: String,
    include_server: bool,
) -> CommandResult<Vec<MessageSummary>> {
    let account = state.account(&account_id)?;
    let account_id = account.id();
    let Some(fts) = db::fts_query(&query) else {
        return Ok(Vec::new());
    };
    let server = if include_server {
        let found = account.client()?.search_messages(&query).await?;
        db::upsert_messages(&state.db, account_id, &found).await?;
        found
    } else {
        Vec::new()
    };
    let local = db::search_messages(&state.db, account_id, &fts, SEARCH_LIMIT).await?;
    Ok(merge(local, server)
        .into_iter()
        .map(|m| MessageSummary::of(account_id, m))
        .collect())
}

/// Ergänzt beim Start den Suchtext für Mailtexte, die vor der Volltextsuche
/// gespeichert wurden. Schlägt das fehl, fehlen nur diese Texte in der Suche.
pub async fn backfill_search(app: AppHandle) {
    let _ = db::backfill_search_text(&app.state::<AppState>().db).await;
}

/// Lokale und entfernte Treffer ohne Doppelte, neueste zuerst. Entfernte
/// Treffer tragen nur die Felder der Suche; die lokale Fassung ist vollständiger.
fn merge(local: Vec<Message>, server: Vec<Message>) -> Vec<Message> {
    let mut seen: HashSet<String> = local.iter().map(|m| m.id.clone()).collect();
    let mut all = local;
    all.extend(server.into_iter().filter(|m| seen.insert(m.id.clone())));
    all.sort_by(|a, b| {
        b.received_at
            .cmp(&a.received_at)
            .then_with(|| b.id.cmp(&a.id))
    });
    all.truncate(SEARCH_LIMIT as usize);
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mail(id: &str, at: &str) -> Message {
        Message {
            id: id.into(),
            folder_id: "f".into(),
            received_at: Some(at.into()),
            ..Message::default()
        }
    }

    #[test]
    fn merges_without_duplicates_newest_first() {
        let merged = merge(
            vec![mail("a", "2026-12-03"), mail("b", "2026-12-01")],
            vec![mail("b", "2026-12-01"), mail("c", "2026-12-02")],
        );
        let ids: Vec<_> = merged.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["a", "c", "b"]);
    }
}
