//! Suche im ganzen Postfach.
//!
//! Gmail nennt zu einer Suche nur IDs. Was es lokal schon gibt, bleibt, wie es ist; von den
//! übrigen holt Daylane die Kopfzeilen.
//!
//! Die Suche läuft neben dem Abgleich her, sonst hielte ihn jede Drosselung auf. Ändert sich
//! währenddessen etwas an einer Mail, die nur die Suche kennt, übergeht der Abgleich sie, und
//! niemand nennt die Änderung noch einmal. Deshalb gehört zu den Treffern ein Stand des
//! Postfachs ([`SearchHits::as_of`]): Ist der Abgleich beim Speichern weiter, holt
//! [`catch_up`] erst nach, was seither geschah.

use std::collections::BTreeSet;

use super::http::cost;
use super::messages::{self, ListPage};
use super::places::set_labels;
use super::{GoogleClient, changes, comparison, stored};
use crate::db::{self, MissingMail};
use crate::model::Message;
use crate::provider::{ProviderError, SearchHits};

/// So viele Treffer liefert eine Suche höchstens. Kennt Daylane keinen davon, kostet sie 1.010
/// Einheiten und passt damit in das, was der Hintergrund frei lässt.
const HITS: &str = "50";

pub(super) async fn search(
    client: &GoogleClient,
    query: &str,
) -> Result<SearchHits, ProviderError> {
    let Some(query) = gmail_query(query) else {
        return Ok(SearchHits::default());
    };
    let (db, account_id) = (&client.db, client.account_id.as_str());
    // Vor der ersten Anfrage: Was danach geschieht, fehlt den Treffern vielleicht.
    let as_of = match db::gmail_history_id(db, account_id).await.map_err(stored)? {
        Some(state) => state,
        None => changes::profile(client).await?.history_id,
    };
    let everywhere = [("q", query.as_str()), ("includeSpamTrash", "true")];
    let mut first_page = everywhere.to_vec();
    first_page.push(("maxResults", HITS));
    let page: ListPage = client.get(cost::LIST, &["messages"], &first_page).await?;

    let ids: Vec<&str> = page.messages.iter().map(|m| m.id.as_str()).collect();
    let local = db::labels_of_messages(db, account_id, &ids)
        .await
        .map_err(stored)?;
    let ids = page.messages.into_iter().map(|m| m.id);
    let (known, unknown): (Vec<_>, Vec<_>) = ids.partition(|id| local.contains_key(id));
    if unknown.is_empty() {
        return Ok(SearchHits {
            known,
            ..SearchHits::default()
        });
    }

    let with_attachments = messages::with_attachments(client, &everywhere, 1).await?;
    let wanted = unknown.into_iter().map(|id| MissingMail {
        has_attachments: Some(with_attachments.contains(&id)),
        id,
        is_new: false,
    });
    let (fetched, failure) = messages::fetch_until_failure(client, wanted.collect()).await?;
    Ok(SearchHits {
        messages: fetched.into_iter().map(|mail| mail.message).collect(),
        known,
        as_of: Some(as_of),
        failure,
    })
}

/// Die Eingabe als Suche bei Gmail: Jedes Wort muss vorkommen. In Anführungszeichen sind
/// `from:`, `OR`, `-` und Klammern nur Text. `None`, wenn nichts zu suchen bleibt.
fn gmail_query(input: &str) -> Option<String> {
    // Was Gmail für das Ende eines Wortes halten könnte.
    let is_quote = |c: char| matches!(c, '"' | '\\' | '“' | '”' | '„' | '‟' | '＂');
    let words = db::search_words(input).into_iter();
    let words = words.map(|word| {
        let parts = word.split(is_quote).filter(|part| !part.is_empty());
        format!("\"{}\"", parts.collect::<Vec<_>>().join(" "))
    });
    let words: Vec<String> = words.collect();
    (!words.is_empty()).then(|| words.join(" "))
}

/// Überträgt auf die Treffer, was seit ihrem Stand mit ihnen geschah. Danach stimmen sie
/// mindestens bis zu dem, den der Abgleich jetzt hat.
pub(super) async fn catch_up(
    client: &GoogleClient,
    mut hits: SearchHits,
) -> Result<SearchHits, ProviderError> {
    let Some(since) = hits.as_of.clone() else {
        return Ok(hits);
    };
    // Erst den Stand lesen, dann fragen: Die Antwort reicht dann mindestens so weit.
    let state = db::gmail_history_id(&client.db, &client.account_id)
        .await
        .map_err(stored)?;
    match changes::read(client, &since).await {
        Ok(history) => hits
            .messages
            .retain_mut(|message| match history.of(&message.id) {
                Some(change) if change.is_gone => false,
                Some(change) => {
                    let before = message.labels.take().unwrap_or_default();
                    relabel(message, change.applied_to(&before.into_iter().collect()));
                    true
                }
                None => true,
            }),
        // So weit reicht das Buch über die Änderungen nicht mehr zurück.
        Err(ProviderError::NotFound(_)) => {
            let ids = hits.messages.iter().map(|m| m.id.clone()).collect();
            let mut answers = comparison::ask(client, ids).await;
            hits.messages
                .retain_mut(|message| match answers.labels.remove(&message.id) {
                    Some(labels) => {
                        relabel(message, labels);
                        true
                    }
                    None => false,
                });
            hits.failure = hits.failure.or(answers.failure);
        }
        Err(e) => return Err(e),
    }
    hits.as_of = state.or(hits.as_of);
    Ok(hits)
}

fn relabel(message: &mut Message, labels: BTreeSet<String>) {
    set_labels(message, labels.into_iter().collect());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whatever_someone_types_is_only_text() {
        for (input, expected) in [
            ("Rechnung", "\"Rechnung\""),
            ("  Grüße\taus Köln ", "\"Grüße\" \"aus\" \"Köln\""),
            ("jana@example.org", "\"jana@example.org\""),
            ("from:x OR in:trash", "\"from:x\" \"OR\" \"in:trash\""),
            ("-wichtig {a b} (c)", "\"-wichtig\" \"{a\" \"b}\" \"(c)\""),
            ("\"Angebot\" OR\" in:spam", "\"Angebot\" \"OR\" \"in:spam\""),
            ("„Neues Angebot“", "\"Neues\" \"Angebot\""),
            ("a\\ b\\\"c", "\"a\" \"b c\""),
            ("Rechnung - !", "\"Rechnung\""),
        ] {
            assert_eq!(gmail_query(input).as_deref(), Some(expected), "{input}");
        }
        for nothing in ["", "  ", "\"", "- \" …", "“”"] {
            assert_eq!(gmail_query(nothing), None, "{nothing}");
        }
    }
}
