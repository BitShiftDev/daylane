//! Mails über Gmail senden.
//!
//! Eine Mail darf weder verloren gehen noch ungefragt doppelt ankommen. Deshalb geht sie nicht in
//! einem Stück hinaus, sondern über ihren Entwurf, und jeder Schritt steht an ihrem Eintrag der
//! Outbox, bevor der nächste beginnt:
//!
//! 1. Die fertige Mail kommt in den Entwurf ([`drafts::store`]), auch wenn sie dort schon lag. Bis
//!    hierhin ist nichts gesendet, und der nächste Versuch beginnt von vorn.
//! 2. `send_attempted`: Gleich bekommt Gmail die Anfrage zum Senden. Sie nennt nur den Entwurf und
//!    ist winzig.
//! 3. `accepted`: Gmail hat sie gesendet. Den Entwurf gibt es dann nicht mehr; die gesendete Mail
//!    ist eine neue, und der Abgleich bringt sie.
//!
//! Kommt auf die Anfrage keine klare Antwort, sieht der nächste Versuch erst nach ([`settle`]). Gmail
//! löscht den Entwurf mit dem Senden: Gibt es ihn noch, ging nichts hinaus, und denselben noch einmal
//! zu senden ist sicher, denn ein zweites Mal geht er nie hinaus. Ist er weg, muss die Mail unter den
//! gesendeten der Unterhaltung stehen. Sonst bleibt es offen, und der Nutzer entscheidet.
//!
//! Auch wer den Entwurf im Browser sendet, hat die Mail gesendet, gleich ob sie hier auf ihre Zeit,
//! das Netz oder das Sendelimit wartet oder gerade hochgeht. Deshalb steht schon mit jedem Speichern
//! da, woran das zu sehen ist ([`GmailTrace`]). Fehlt der Entwurf, sucht Daylane erst danach
//! ([`fate`]), und nur wenn ihn jemand gelöscht hat, entsteht ein neuer.
//!
//! Hat das Konto sein Sendelimit erreicht, wartet nur das Senden ([`ProviderError::SendLimit`]).

use std::collections::HashSet;
use std::time::Duration;

use reqwest::header::RETRY_AFTER;
use serde_json::json;

use super::error::{NotSent, classify_send};
use super::http::cost;
use super::messages::{self, Listed};
use super::places::Place;
use super::{GoogleClient, changes, content, drafts};
use crate::civil::now_seconds;
use crate::compose::{Form, compose};
use crate::db::{self, MissingMail};
use crate::mail_header::Header;
use crate::model::{DraftContent, GmailTrace, Recipient};
use crate::provider::{DeliveryError, Halt, OutgoingMail, ProviderError};
use crate::sync::outbox::{Retry, classify};
use crate::text::collapse_whitespace;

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
    let mut is_known = false;
    if let Some(trace) = &entry.gmail_trace {
        let unless_final = |e: DeliveryError| unclear_if_final(e, entry.attempts);
        let is_there = drafts::is_there(client, mail).await;
        is_known = is_there.map_err(unless_final)?;
        if !is_known {
            match fate(client, mail, trace).await.map_err(unless_final)? {
                Fate::Sent(id) => return finish(mail, &id).await,
                Fate::Changed => return Err(DeliveryError::Unclear),
                Fate::Deleted => {}
            }
        }
    }

    may_send(client)?;
    let stored = drafts::store(client, mail, Form::Outgoing, &Halt::never(), is_known).await?;
    if !stored.is_current {
        // Was jetzt im Entwurf steht, hat niemand zum Senden gegeben.
        return Err(DeliveryError::DraftVanished);
    }
    db::set_outbox_send_attempted(db, account_id, &entry.id, true).await?;
    let refused = match submit(client, &stored.draft_id).await {
        Ok(id) => return finish(mail, &id).await,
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

/// Die Mail ging als `sent_id` hinaus.
async fn finish(mail: &OutgoingMail<'_>, sent_id: &str) -> Result<(), DeliveryError> {
    Ok(db::finish_gmail_send(mail.db, mail.account_id, &mail.entry.id, sent_id).await?)
}

/// Wer jetzt nicht nachsehen kann, sieht später nach. Geht es nie, bleibt es offen;
/// „fehlgeschlagen“ hieße, dass die Mail nicht hinausging.
fn unclear_if_final(e: impl Into<DeliveryError>, attempts: i64) -> DeliveryError {
    match e.into() {
        DeliveryError::Provider(e) if is_final(&e, attempts) => DeliveryError::Unclear,
        e => e,
    }
}

fn is_final(e: &ProviderError, attempts: i64) -> bool {
    matches!(classify(e, attempts), Retry::Never)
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

/// Lässt Gmail den Entwurf senden. Liefert die ID der gesendeten Mail.
async fn submit(client: &GoogleClient, draft_id: &str) -> Result<String, NotSent> {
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
        Ok(sent) => {
            client.budget.sent();
            Ok(sent.id)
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
    /// Als diese Mail.
    Sent(String),
    Unknown,
}

/// Der vorige Versuch blieb ohne klare Antwort.
async fn settle(client: &GoogleClient, mail: &OutgoingMail<'_>) -> Result<(), DeliveryError> {
    let OutgoingMail { entry, .. } = *mail;
    let unless_final = |e: ProviderError| unclear_if_final(e, entry.attempts);
    let Some(trace) = &entry.gmail_trace else {
        return Err(DeliveryError::Unclear);
    };
    match outcome(client, mail, trace).await.map_err(unless_final)? {
        Outcome::Sent(id) => return finish(mail, &id).await,
        Outcome::Unknown => return Err(DeliveryError::Unclear),
        Outcome::Waiting(draft_id) => {
            may_send(client)?;
            match submit(client, &draft_id).await {
                Ok(id) => return finish(mail, &id).await,
                // `send_attempted` bleibt: Was aus der ersten Anfrage wird, weiß nur der Entwurf.
                Err(NotSent::Open(e) | NotSent::Refused(e)) => return Err(e.into()),
                Err(NotSent::Limited(told)) => return Err(limit(client, told).into()),
                Err(NotSent::Gone) => {}
            }
        }
    }
    // Eben gab es ihn noch: gesendet oder gelöscht.
    match as_stored(client, trace).await.map_err(unless_final)? {
        Some(id) => finish(mail, &id).await,
        None => Err(DeliveryError::Unclear),
    }
}

async fn outcome(
    client: &GoogleClient,
    mail: &OutgoingMail<'_>,
    trace: &GmailTrace,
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
    let sent = as_stored(client, trace).await?;
    Ok(sent.map_or(Outcome::Unknown, Outcome::Sent))
}

/// Die ID, unter der genau das hinausging, was Daylane zuletzt in den Entwurf legte.
async fn as_stored(
    client: &GoogleClient,
    trace: &GmailTrace,
) -> Result<Option<String>, ProviderError> {
    let sent = find_sent(client, trace, false).await?;
    let same = sent.into_iter().find(|mail| mail.key == trace.key);
    Ok(same.map(|mail| mail.id))
}

/// Was aus dem Entwurf einer wartenden Mail wurde, der nicht mehr so bei Gmail liegt, wie Daylane
/// ihn kennt.
enum Fate {
    /// Jemand hat ihn im Browser gesendet, und es ist genau die Mail, die hinaussoll.
    Sent(String),
    /// Gesendet wurde wohl er, aber mit einem anderen Stand: ein älterer oder einer aus dem Browser.
    Changed,
    /// Gelöscht, oder er liegt geändert noch da.
    Deleted,
}

async fn fate(
    client: &GoogleClient,
    mail: &OutgoingMail<'_>,
    trace: &GmailTrace,
) -> Result<Fate, DeliveryError> {
    let OutgoingMail { entry, .. } = *mail;
    // Kam auf das letzte Speichern keine Antwort, liegt er vielleicht in einer anderen Unterhaltung.
    let sent = find_sent(client, trace, entry.draft_attempt.is_some()).await?;
    if sent.is_empty() {
        return Ok(Fate::Deleted);
    }
    let wanted = match compose(client, mail, Form::Outgoing, now_seconds()).await {
        Ok(ready) => Some(drafts::key_of(&ready.own_copy())),
        // Etwa weil es die weitergeleitete Mail nicht mehr gibt.
        Err(DeliveryError::Provider(e)) if is_final(&e, entry.attempts) => None,
        Err(e) => return Err(e),
    };
    if let Some(same) = sent.iter().find(|mail| Some(mail.key) == wanted) {
        return Ok(Fate::Sent(same.id.clone()));
    }
    let is_former = |sent: &SentMail| sent.key == trace.key || sent.resembles(&entry.content);
    Ok(match sent.iter().any(is_former) {
        true => Fate::Changed,
        false => Fate::Deleted,
    })
}

/// Eine Mail unter den Gesendeten, die Daylane nicht von hier kennt.
struct SentMail {
    id: String,
    header: Header,
    /// Siehe [`content_key`](crate::mail_header::content_key).
    key: i64,
    /// Sie gehört zur Unterhaltung des Entwurfs.
    is_in_thread: bool,
}

impl SentMail {
    /// Ob aus `content` im Browser diese Mail geworden sein kann. In derselben Unterhaltung genügt
    /// der Betreff oder ein gemeinsamer Empfänger, denn eins von beidem ändert vielleicht jemand.
    fn resembles(&self, content: &DraftContent) -> bool {
        let Header {
            subject,
            to,
            cc,
            bcc,
            ..
        } = &self.header;
        let has_subject = collapse_whitespace(subject) == collapse_whitespace(&content.subject);
        let addresses = |lists: [&[Recipient]; 3]| -> HashSet<String> {
            let addresses = lists
                .into_iter()
                .flatten()
                .filter_map(|r| r.address.as_ref());
            addresses.map(|address| address.to_lowercase()).collect()
        };
        let own = addresses([&content.to, &content.cc, &content.bcc]);
        let shares_recipient = !own.is_disjoint(&addresses([to, cc, bcc]));
        match self.is_in_thread {
            true => has_subject || shares_recipient,
            false => has_subject && shares_recipient,
        }
    }
}

/// Was seit `trace` im Browser aus der Unterhaltung des Entwurfs hinausging; mit `everywhere`, und
/// solange Daylane sie nicht kennt, auch aus jeder anderen.
async fn find_sent(
    client: &GoogleClient,
    trace: &GmailTrace,
    everywhere: bool,
) -> Result<Vec<SentMail>, ProviderError> {
    let thread_id = trace.thread_id.as_deref();
    let everywhere = everywhere || thread_id.is_none();
    let candidates = match changes::read(client, &trace.history_id).await {
        Ok(history) => {
            let mut candidates = match thread_id {
                Some(_) => history.arrived_in(thread_id),
                None => Vec::new(),
            };
            let arrived: HashSet<String> = match everywhere {
                true => history.arrived_in(None).into_iter().collect(),
                false => HashSet::new(),
            };
            if !arrived.is_empty() {
                // Der Verlauf sagt nicht, was davon gesendet ist.
                let sent = listed_as_sent(client, trace.began_at, None).await?;
                let sent = sent.into_iter().filter(|id| arrived.contains(id));
                let sent = sent.filter(|id| !candidates.contains(id));
                candidates.extend(sent.collect::<Vec<_>>());
            }
            candidates
        }
        // So weit reicht der Verlauf nicht mehr zurück.
        Err(ProviderError::NotFound(_)) => {
            let thread_id = thread_id.filter(|_| !everywhere);
            listed_as_sent(client, trace.began_at, thread_id).await?
        }
        Err(e) => return Err(e),
    };
    let wanted = candidates
        .into_iter()
        .filter(|id| !trace.others.contains(id));
    let wanted = wanted.map(|id| MissingMail {
        id,
        has_attachments: Some(false),
        is_new: false,
    });
    let (found, failure) = messages::fetch_until_failure(client, wanted.collect()).await?;
    if let Some(failure) = failure {
        return Err(failure);
    }
    let mut sent = Vec::new();
    for messages::Fetched { message, .. } in found {
        let is_in_thread = thread_id.is_some() && message.conversation_id.as_deref() == thread_id;
        let mut labels = message.labels.iter().flatten();
        if (everywhere || is_in_thread)
            && labels.any(|label| label == Place::Sent.id())
            && let Some((header, key)) = content::recognize(client, &message.id).await?
        {
            sent.push(SentMail {
                id: message.id,
                header,
                key,
                is_in_thread,
            });
        }
    }
    Ok(sent)
}

/// Die Mails, die Gmail seit `began_at` unter den Gesendeten führt, auch im Papierkorb; mit
/// `thread_id` nur die dieser Unterhaltung.
async fn listed_as_sent(
    client: &GoogleClient,
    began_at: i64,
    thread_id: Option<&str>,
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
        let mails =
            mails.filter(|mail| thread_id.is_none() || mail.thread_id.as_deref() == thread_id);
        sent.extend(mails.map(|mail| mail.id));
        token = page.next_page_token;
        if token.is_none() {
            return Ok(sent);
        }
    }
}
