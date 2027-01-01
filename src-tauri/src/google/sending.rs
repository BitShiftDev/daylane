//! Mails über Gmail senden.
//!
//! Eine Mail darf weder verloren gehen noch ungefragt doppelt ankommen. Deshalb geht sie nicht in
//! einem Stück hinaus, sondern über ihren Entwurf, und jeder Schritt steht an ihrem Eintrag der
//! Outbox, bevor der nächste beginnt:
//!
//! 1. Die fertige Mail kommt in den Entwurf ([`drafts::store`]), auch wenn sie dort schon lag. Bis
//!    hierhin ist nichts gesendet, und der nächste Versuch beginnt von vorn.
//! 2. `send_attempted` und [`GmailSend`]: Gleich bekommt Gmail die Anfrage zum Senden. Sie nennt nur
//!    den Entwurf und ist winzig.
//! 3. `accepted`: Gmail hat sie gesendet. Den Entwurf gibt es dann nicht mehr; die gesendete Mail
//!    ist eine neue, und der Abgleich bringt sie.
//!
//! Kommt auf die Anfrage keine klare Antwort, sieht der nächste Versuch erst nach ([`settle`]). Gmail
//! löscht den Entwurf mit dem Senden: Gibt es ihn noch, ging nichts hinaus, und denselben noch einmal
//! zu senden ist sicher, denn ein zweites Mal geht er nie hinaus. Ist er weg, muss die Mail unter den
//! gesendeten der Unterhaltung stehen. Sonst bleibt es offen, und der Nutzer entscheidet.
//!
//! Hat das Konto sein Sendelimit erreicht, wartet nur das Senden ([`ProviderError::SendLimit`]).

use std::time::Duration;

use reqwest::header::RETRY_AFTER;
use serde_json::json;

use super::error::{NotSent, classify_send};
use super::http::cost;
use super::messages::{self, Listed};
use super::places::Place;
use super::{GoogleClient, changes, content, drafts};
use crate::civil::now_seconds;
use crate::compose::Form;
use crate::db::{self, MissingMail};
use crate::mail_header::content_key;
use crate::model::GmailSend;
use crate::provider::{DeliveryError, Halt, OutgoingMail, ProviderError};
use crate::sync::outbox::{Retry, classify};

/// So lange darf Gmail für eine große Mail brauchen.
const SEND_TIMEOUT: Duration = Duration::from_secs(2 * 60);

/// So weit darf die Uhr dieses Rechners vorgehen, damit die Liste der Gesendeten die Mail noch nennt.
const CLOCK_TOLERANCE: i64 = 10 * 60;

/// Sendet die Mail oder klärt, was aus dem vorigen Versuch wurde.
pub(super) async fn deliver(
    client: &GoogleClient,
    mail: &OutgoingMail<'_>,
) -> Result<(), DeliveryError> {
    let OutgoingMail {
        db,
        account_id,
        entry,
    } = *mail;
    if entry.accepted {
        return Ok(());
    }
    if entry.send_attempted {
        return settle(client, mail).await;
    }
    if (entry.draft_attempt.is_some() || entry.gmail_send.is_some())
        && !drafts::is_there(client, mail).await?
        // Gmail lehnte das Senden ab, und seitdem lag die fertige Mail im Entwurf. Vielleicht hat
        // ihn jemand im Browser gesendet.
        && let Some(send) = &entry.gmail_send
        && is_sent(client, send).await?
    {
        return finish(mail).await;
    }

    may_send(client)?;
    let stored = drafts::store(client, mail, Form::Outgoing, &Halt::never()).await?;
    if !stored.is_current {
        // Was jetzt im Entwurf steht, hat niemand zum Senden gegeben.
        return Err(DeliveryError::DraftVanished);
    }
    let send = GmailSend {
        history_id: changes::profile(client).await?.history_id,
        began_at: now_seconds(),
        key: stored.content_key,
        thread_id: stored.thread_id,
    };
    db::begin_gmail_send(db, account_id, &entry.id, &send).await?;
    let refused = match submit(client, &stored.draft_id).await {
        Ok(()) => return finish(mail).await,
        Err(NotSent::Open(e)) => return Err(e.into()),
        Err(NotSent::Gone) => {
            db::lose_gmail_draft(db, account_id, &entry.id).await?;
            DeliveryError::DraftVanished
        }
        Err(NotSent::Refused(e)) => e.into(),
        Err(NotSent::Limited(told)) => limit(client, told).into(),
    };
    db::set_outbox_send_attempted(db, account_id, &entry.id, false).await?;
    Err(refused)
}

async fn finish(mail: &OutgoingMail<'_>) -> Result<(), DeliveryError> {
    Ok(db::finish_gmail_send(mail.db, mail.account_id, &mail.entry.id).await?)
}

/// Solange Gmail keine Mails annimmt, geht auch keine Anfrage hinaus.
fn may_send(client: &GoogleClient) -> Result<(), ProviderError> {
    match client.budget.sending_stopped(now_seconds()) {
        Some(retry_after) => Err(ProviderError::SendLimit { retry_after }),
        None => Ok(()),
    }
}

/// Gmail nimmt vorerst keine Mails mehr an.
fn limit(client: &GoogleClient, told: Option<Duration>) -> ProviderError {
    let retry_after = client.budget.stop_sending(told, now_seconds());
    ProviderError::SendLimit { retry_after }
}

/// Lässt Gmail den Entwurf senden.
async fn submit(client: &GoogleClient, draft_id: &str) -> Result<(), NotSent> {
    let request = client
        .login
        .http()
        .post(client.url(&["drafts", "send"], &[]));
    let request = request
        .timeout(SEND_TIMEOUT)
        .json(&json!({ "id": draft_id }));
    let answer = client.ask(cost::SEND, request).await.map_err(|e| match e {
        // Ohne Token ging keine Anfrage hinaus.
        ProviderError::Auth(_) => NotSent::Refused(e),
        e => NotSent::Open(e),
    })?;
    if !answer.is_success() {
        let (retry_after, now) = (answer.header(&RETRY_AFTER), now_seconds());
        return Err(classify_send(answer.status, retry_after, &answer.body, now));
    }
    client.budget.answered();
    // Was nicht von Gmail kommt, sagt auch nichts zu.
    match serde_json::from_str::<Listed>(&answer.body) {
        Ok(_) => {
            client.budget.sent();
            Ok(())
        }
        Err(e) => {
            let e = ProviderError::InvalidResponse(e.to_string());
            Err(NotSent::Open(ProviderError::Unavailable(e.to_string())))
        }
    }
}

// ---------- Nachsehen ----------

/// Was aus einer Mail wurde, von der offen ist, ob Gmail sie gesendet hat.
enum Outcome {
    /// Sie liegt noch in diesem Entwurf.
    Waiting(String),
    Sent,
    Unknown,
}

/// Der vorige Versuch blieb ohne klare Antwort.
async fn settle(client: &GoogleClient, mail: &OutgoingMail<'_>) -> Result<(), DeliveryError> {
    let OutgoingMail { entry, .. } = *mail;
    // Wer jetzt nicht nachsehen kann, sieht später nach. Geht es nie, bleibt es offen;
    // „fehlgeschlagen“ hieße, dass die Mail nicht hinausging.
    let unless_final = |e| match classify(&e, entry.attempts) {
        Retry::Never => DeliveryError::Unclear,
        Retry::Later(_) => e.into(),
    };
    let Some(send) = &entry.gmail_send else {
        return Err(DeliveryError::Unclear);
    };
    match outcome(client, mail, send).await.map_err(unless_final)? {
        Outcome::Sent => return finish(mail).await,
        Outcome::Unknown => return Err(DeliveryError::Unclear),
        Outcome::Waiting(draft_id) => {
            may_send(client)?;
            match submit(client, &draft_id).await {
                Ok(()) => return finish(mail).await,
                // `send_attempted` bleibt: Was aus der ersten Anfrage wird, weiß nur der Entwurf.
                Err(NotSent::Open(e) | NotSent::Refused(e)) => return Err(e.into()),
                Err(NotSent::Limited(told)) => return Err(limit(client, told).into()),
                Err(NotSent::Gone) => {}
            }
        }
    }
    // Eben gab es ihn noch: gesendet oder gelöscht.
    match is_sent(client, send).await.map_err(unless_final)? {
        true => finish(mail).await,
        false => Err(DeliveryError::Unclear),
    }
}

async fn outcome(
    client: &GoogleClient,
    mail: &OutgoingMail<'_>,
    send: &GmailSend,
) -> Result<Outcome, ProviderError> {
    let OutgoingMail { entry, .. } = *mail;
    if let Some(draft_id) = &entry.gmail_draft_id
        && let Some(draft) = drafts::get(client, draft_id).await?
    {
        if Some(&draft.message.id) == entry.remote_draft_id.as_ref() {
            return Ok(Outcome::Waiting(draft_id.clone()));
        }
        // Jemand hat im Browser weitergeschrieben. Diesen Text hat niemand zum Senden gegeben, und
        // den eigenen in einen neuen Entwurf zu legen wäre nicht mehr sicher.
        return Ok(Outcome::Unknown);
    }
    Ok(match is_sent(client, send).await? {
        true => Outcome::Sent,
        false => Outcome::Unknown,
    })
}

/// Ob seit der Anfrage `send` genau diese Mail aus der Unterhaltung hinausging, siehe
/// [`content_key`].
async fn is_sent(client: &GoogleClient, send: &GmailSend) -> Result<bool, ProviderError> {
    let Some(thread_id) = &send.thread_id else {
        return Ok(false);
    };
    let candidates = match changes::read(client, &send.history_id).await {
        Ok(history) => history.sent_in(thread_id),
        // So weit reicht der Verlauf nicht mehr zurück.
        Err(ProviderError::NotFound(_)) => listed_as_sent(client, send.began_at, thread_id).await?,
        Err(e) => return Err(e),
    };
    let wanted = candidates.into_iter().map(|id| MissingMail {
        id,
        has_attachments: Some(false),
        is_new: false,
    });
    let (found, failure) = messages::fetch_until_failure(client, wanted.collect()).await?;
    for messages::Fetched { message, .. } in found {
        let mut labels = message.labels.iter().flatten();
        if message.conversation_id.as_ref() == Some(thread_id)
            && labels.any(|label| label == Place::Sent.id())
            && let Some(body) = content::body(client, &message.id).await?
            && content_key(&message, &body) == send.key
        {
            return Ok(true);
        }
    }
    failure.map_or(Ok(false), Err)
}

/// Die Mails der Unterhaltung, die Gmail seit `began_at` unter den Gesendeten führt, auch im
/// Papierkorb.
async fn listed_as_sent(
    client: &GoogleClient,
    began_at: i64,
    thread_id: &str,
) -> Result<Vec<String>, ProviderError> {
    let after = format!("after:{}", began_at - CLOCK_TOLERANCE);
    let query = [
        ("labelIds", Place::Sent.id()),
        ("includeSpamTrash", "true"),
        ("q", &after),
    ];
    let mut sent = Vec::new();
    let mut token: Option<String> = None;
    loop {
        let page = messages::list_page(client, &query, false, token.as_deref()).await?;
        let mails = page.messages.into_iter();
        let mails = mails.filter(|mail| mail.thread_id.as_deref() == Some(thread_id));
        sent.extend(mails.map(|mail| mail.id));
        token = page.next_page_token;
        if token.is_none() {
            return Ok(sent);
        }
    }
}
