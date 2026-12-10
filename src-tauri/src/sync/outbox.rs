//! Outbox: eigene Mails erst lokal ablegen, dann mit Wiederholung senden.
//!
//! Gesendet wird in Schritten über einen Entwurf beim Anbieter, damit eine
//! abgebrochene Übertragung keine Mail doppelt verschickt:
//!
//! 1. Entwurf anlegen (neu, als Antwort oder Weiterleitung) und seine ID speichern.
//! 2. Bei Antworten den vom Anbieter erzeugten Text samt Zitat einmal holen und speichern.
//! 3. Entwurf vollständig setzen (Betreff, Empfänger, Text, Markierung); wiederholbar.
//! 4. `send_attempted` speichern, dann senden.
//!
//! Bleibt nach Schritt 4 offen, ob der Anbieter gesendet hat (Netzwerkfehler),
//! klärt der nächste Versuch das über die Markierung: Gibt es noch einen
//! markierten Entwurf, wird er gesendet; sonst gilt die Mail als verschickt.
//! Lehnt der Anbieter eine Mail ab (4xx), bleibt sie als „fehlgeschlagen“
//! liegen, bis jemand sie erneut versucht oder verwirft.

use std::time::Duration;

use crate::db::{self, Db, OutboxEntry};
use crate::graph::{Provider, ProviderError};
use crate::model::{BodyType, ComposeKind, DraftContent, MessageBody};

/// Erste Wartezeit nach einem vorübergehenden Fehler; verdoppelt sich je Versuch.
const FIRST_BACKOFF: Duration = Duration::from_secs(30);
/// Längste Wartezeit zwischen zwei Versuchen.
const MAX_BACKOFF: Duration = Duration::from_secs(30 * 60);

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct OutboxReport {
    /// Vom Anbieter angenommene Mails.
    pub sent: usize,
    /// Mails, die auf einen späteren Versuch warten.
    pub deferred: usize,
    /// Vom Anbieter abgelehnte Mails.
    pub failed: usize,
}

impl OutboxReport {
    pub fn changed(&self) -> bool {
        self.sent + self.deferred + self.failed > 0
    }
}

/// Sendet alle fälligen Mails der Outbox. Ist das Netz weg oder drosselt der
/// Anbieter, warten auch die übrigen Mails auf den nächsten Lauf.
pub async fn process_outbox<P: Provider>(
    db: &Db,
    provider: &P,
    account_id: &str,
) -> Result<OutboxReport, sqlx::Error> {
    let mut report = OutboxReport::default();
    for entry in db::due_outbox(db, account_id).await? {
        let error = match deliver(db, provider, account_id, &entry).await {
            Ok(()) => {
                db::delete_outbox(db, account_id, &entry.id).await?;
                report.sent += 1;
                continue;
            }
            Err(Step::Db(e)) => return Err(e),
            Err(Step::DraftVanished) => {
                // Der Entwurf wurde beim Anbieter gelöscht; beim nächsten Lauf neu anlegen.
                db::retry_outbox_later(db, account_id, &entry.id, 0, "Entwurf neu angelegt")
                    .await?;
                report.deferred += 1;
                continue;
            }
            Err(Step::Provider(e)) => e,
        };

        let message = error.to_string();
        match classify(&error) {
            Retry::Later(delay) => {
                let delay = delay.unwrap_or_else(|| backoff(entry.attempts));
                db::retry_outbox_later(db, account_id, &entry.id, delay.as_secs(), &message)
                    .await?;
                report.deferred += 1;
                // Offline oder gedrosselt: die übrigen Mails hätten dasselbe Problem.
                break;
            }
            Retry::Never => {
                // Der Anbieter hat die Anfrage abgelehnt, also nichts gesendet.
                db::set_outbox_send_attempted(db, account_id, &entry.id, false).await?;
                db::fail_outbox(db, account_id, &entry.id, &message).await?;
                report.failed += 1;
            }
        }
    }
    Ok(report)
}

enum Step {
    Provider(ProviderError),
    Db(sqlx::Error),
    DraftVanished,
}

impl From<ProviderError> for Step {
    fn from(e: ProviderError) -> Self {
        Step::Provider(e)
    }
}

impl From<sqlx::Error> for Step {
    fn from(e: sqlx::Error) -> Self {
        Step::Db(e)
    }
}

async fn deliver<P: Provider>(
    db: &Db,
    provider: &P,
    account_id: &str,
    entry: &OutboxEntry,
) -> Result<(), Step> {
    if entry.send_attempted {
        return resolve_uncertain_send(db, provider, account_id, entry).await;
    }

    let draft_id = match &entry.remote_draft_id {
        Some(id) => id.clone(),
        None => {
            let id = create_or_adopt_draft(provider, entry).await?;
            db::set_outbox_draft(db, account_id, &entry.id, Some(&id)).await?;
            id
        }
    };

    let body_html = match entry.kind {
        ComposeKind::New => entry.content.body_html.clone(),
        _ => {
            let quoted = match &entry.quoted_html {
                Some(quoted) => quoted.clone(),
                None => {
                    let Some(body) = provider.message_body(&draft_id).await? else {
                        db::set_outbox_draft(db, account_id, &entry.id, None).await?;
                        return Err(Step::DraftVanished);
                    };
                    let quoted = as_html(&body);
                    db::set_outbox_quoted(db, account_id, &entry.id, &quoted).await?;
                    quoted
                }
            };
            insert_above_quote(&entry.content.body_html, &quoted)
        }
    };
    let content = DraftContent {
        body_html,
        ..entry.content.clone()
    };

    if !provider
        .update_draft(&draft_id, &content, &entry.id)
        .await?
    {
        db::set_outbox_draft(db, account_id, &entry.id, None).await?;
        return Err(Step::DraftVanished);
    }

    db::set_outbox_send_attempted(db, account_id, &entry.id, true).await?;
    if !provider.send_draft(&draft_id).await? {
        db::set_outbox_draft(db, account_id, &entry.id, None).await?;
        return Err(Step::DraftVanished);
    }
    Ok(())
}

/// Neue Mails tragen die Markierung schon beim Anlegen. Ist das Anlegen
/// beim letzten Mal nur ohne Antwort geblieben, wird der Entwurf übernommen
/// statt ein zweiter angelegt. Antworten bekommen die Markierung erst im
/// nächsten Schritt; ein verwaister Entwurf bleibt dort im Entwurfsordner.
async fn create_or_adopt_draft<P: Provider>(
    provider: &P,
    entry: &OutboxEntry,
) -> Result<String, ProviderError> {
    if entry.kind == ComposeKind::New
        && let Some(existing) = provider
            .find_by_marker(&entry.id)
            .await?
            .into_iter()
            .find(|d| d.is_draft)
    {
        return Ok(existing.id);
    }
    provider
        .create_draft(entry.kind, entry.source_message_id.as_deref(), &entry.id)
        .await
}

/// Der letzte Sendeversuch blieb ohne Antwort. Liegt der markierte Entwurf
/// noch da, wird er gesendet; gibt es eine verschickte Kopie oder gar nichts
/// mehr, hat der Anbieter die Mail angenommen.
async fn resolve_uncertain_send<P: Provider>(
    db: &Db,
    provider: &P,
    account_id: &str,
    entry: &OutboxEntry,
) -> Result<(), Step> {
    let found = provider.find_by_marker(&entry.id).await?;
    if found.iter().any(|d| !d.is_draft) {
        return Ok(());
    }
    match found.into_iter().find(|d| d.is_draft) {
        Some(draft) => {
            if draft.id.as_str() != entry.remote_draft_id.as_deref().unwrap_or_default() {
                db::set_outbox_draft(db, account_id, &entry.id, Some(&draft.id)).await?;
            }
            // 404 heißt hier: inzwischen verschickt.
            provider.send_draft(&draft.id).await?;
            Ok(())
        }
        None => Ok(()),
    }
}

enum Retry {
    /// Später erneut versuchen; ohne Angabe mit wachsender Wartezeit.
    Later(Option<Duration>),
    Never,
}

fn classify(error: &ProviderError) -> Retry {
    match error {
        ProviderError::Throttled { retry_after } => Retry::Later(Some(*retry_after)),
        ProviderError::Network(_) | ProviderError::Auth(_) | ProviderError::Reset => {
            Retry::Later(None)
        }
        ProviderError::Http { status, .. } if *status >= 500 || *status == 408 => {
            Retry::Later(None)
        }
        ProviderError::Http { .. } | ProviderError::InvalidResponse(_) => Retry::Never,
    }
}

fn backoff(attempts: i64) -> Duration {
    let factor = 1u32 << attempts.clamp(0, 10);
    FIRST_BACKOFF.saturating_mul(factor).min(MAX_BACKOFF)
}

fn as_html(body: &MessageBody) -> String {
    match body.content_type {
        BodyType::Html => body.content.clone(),
        BodyType::Text => format!(
            "<pre style=\"white-space: pre-wrap\">{}</pre>",
            escape_html(&body.content)
        ),
    }
}

fn escape_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}

/// Setzt den eigenen Text an den Anfang des vom Anbieter erzeugten Entwurfs,
/// also über Trennlinie und Zitat. Ohne `<body>` steht er ganz vorn.
pub fn insert_above_quote(own_html: &str, draft_html: &str) -> String {
    let own = format!("<div>{own_html}</div>");
    let lower = draft_html.to_ascii_lowercase();
    let body_start = lower.match_indices("<body").map(|(i, _)| i).find(|&i| {
        // `<body` gefolgt von `>` oder Leerraum, nicht etwa `<bodyx`.
        matches!(
            lower.as_bytes().get(i + 5),
            Some(b'>' | b' ' | b'\t' | b'\n' | b'\r')
        )
    });
    match body_start.and_then(|start| draft_html[start..].find('>').map(|end| start + end + 1)) {
        Some(insert_at) => {
            let mut merged = String::with_capacity(draft_html.len() + own.len());
            merged.push_str(&draft_html[..insert_at]);
            merged.push_str(&own);
            merged.push_str(&draft_html[insert_at..]);
            merged
        }
        None => format!("{own}{draft_html}"),
    }
}
