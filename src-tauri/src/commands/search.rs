//! Suche in Mails: lokal per Volltextindex, auf Wunsch auch beim Anbieter.

use std::collections::HashSet;

use tauri::State;

use super::{AccountState, AppState, CommandResult, MessageSummary};
use crate::db;
use crate::model::Message;
use crate::provider::{MailProvider, SearchHits};

/// So viele Treffer liefert eine Suche höchstens.
const SEARCH_LIMIT: i64 = 200;

/// Mails zu `query`, neueste zuerst, aus allen Ordnern.
///
/// Lokal durchsucht werden Betreff, Absender, Empfänger, Vorschau und die
/// gespeicherten Texte. Mit `include_server` fragt die Suche auch den Anbieter,
/// der das ganze Postfach samt aller Texte kennt; neue Mails darunter werden
/// gespeichert und alle Treffer mit den lokalen zusammengeführt. Offline schlägt das mit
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
        account.search_at_provider(&query).await?
    } else {
        Vec::new()
    };
    let local = db::search_messages(&state.db, account_id, &fts, SEARCH_LIMIT).await?;
    Ok(merge(local, server)
        .into_iter()
        .map(|m| MessageSummary::of(account_id, m))
        .collect())
}

impl AccountState {
    /// Sucht beim Anbieter, speichert, was lokal noch fehlt, und nennt alle Treffer, wie sie
    /// jetzt lokal stehen. Endet mit dem Abmelden.
    pub(crate) async fn search_at_provider(&self, query: &str) -> CommandResult<Vec<Message>> {
        let client = self.client()?;
        let search = async {
            let mut hits = client.search_messages(query).await?;
            let found = loop {
                match self.store_hits(&hits).await? {
                    Some(found) => break found,
                    None => hits = client.catch_up(hits).await?,
                }
            };
            hits.failure.map_or(Ok(found), |e| Err(e.into()))
        };
        self.sign_out_signal
            .run(async {
                if client.search_ends_previous() {
                    self.latest_search.run(search).await
                } else {
                    search.await
                }
            })
            .await
    }

    /// `None`, wenn der Abgleich inzwischen weiter ist als die Treffer.
    async fn store_hits(&self, hits: &SearchHits) -> CommandResult<Option<Vec<Message>>> {
        let mut found = match &hits.as_of {
            None => db::store_found_messages(&self.db, self.id(), &hits.messages).await?,
            Some(as_of) => {
                let _sync = self.sync_lock.lock().await;
                let stored = db::store_found_gmail(&self.db, self.id(), &hits.messages, as_of);
                match stored.await? {
                    Some(found) => found,
                    None => return Ok(None),
                }
            }
        };
        for id in &hits.known {
            // Inzwischen kann sie gelöscht sein.
            found.extend(db::get_message(&self.db, self.id(), id).await?);
        }
        Ok(Some(found))
    }
}

/// Lokale und entfernte Treffer ohne Doppelte, neueste zuerst.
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
