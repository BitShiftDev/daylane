//! Entwürfe bei Gmail speichern, von dort übernehmen und löschen.
//!
//! Ein Entwurf hat zwei IDs: Seine eigene bleibt. Die der Mail darin wechselt mit jedem
//! Speichern, denn Gmail ersetzt die Mail, auch wenn jemand im Browser weiterschreibt. So zeigt
//! sich vor jedem Speichern, ob bei Gmail noch liegt, was Daylane zuletzt kannte ([`locate`]).
//! Liegt dort etwas anderes oder nichts mehr, bleibt es dabei, und der eigene Stand wird ein
//! neuer Entwurf. Ein großer ist danach noch lange unterwegs; kurz bevor er gilt, fragt Daylane
//! deshalb noch einmal ([`deliver`]).
//!
//! Ein großer Entwurf ist lange unterwegs. Der Abgleich läuft dabei weiter und sieht den neuen
//! Stand vielleicht zuerst, oder die Antwort geht verloren. Deshalb steht vorher am Eintrag der
//! Outbox, was hinausgeht und woran es zu erkennen ist, siehe [`draft_key`]. Nie warten zwei
//! Stände auf dasselbe. Was als Einziges passt, gilt als der eigene Stand; im Zweifel entsteht
//! ein zweiter Entwurf.
//!
//! Auch zum Senden kommt die Mail erst in ihren Entwurf, siehe [`super::sending`].

use std::collections::BTreeSet;

use reqwest::Method;
use serde::Deserialize;
use serde_json::json;

use super::comparison::current_labels;
use super::http::cost;
use super::messages::{self, LIST_PAGE};
use super::places::{Place, set_labels};
use super::upload::{self, Upload};
use super::{GoogleClient, changes, content, stored};
use crate::civil::{format_utc, now_seconds};
use crate::compose::{Form, WholeMail, compose, read_draft};
use crate::db::{self, DraftAttempt, MissingMail, OutboxEntry, StoredDraft};
use crate::mail_header::{Header, content_key, draft_key};
use crate::mail_structure::Part;
use crate::model::{ComposeKind, GmailDraft, GmailThread, GmailTrace, Message, RemoteDraftContent};
use crate::provider::{DeliveryError, Halt, OutgoingMail, ProviderError};
use crate::text::{collapse_whitespace, preview};

/// Unter so vielen Entwürfen, die Daylane nicht kennt, sucht es einen eigenen, die neuesten
/// zuerst.
const SEARCHED: usize = 50;
/// So lang ist etwa der Anfang einer Mail, den auch Gmail liefert.
const PREVIEW_CHARS: usize = 200;

/// Ein Entwurf, wie Gmail ihn nennt.
#[derive(Debug, Deserialize)]
pub(super) struct Draft {
    id: String,
    pub message: DraftMail,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct DraftMail {
    pub id: String,
    thread_id: Option<String>,
    #[serde(default)]
    label_ids: BTreeSet<String>,
}

/// Wo der eigene Entwurf bei Gmail liegt.
struct Located {
    draft_id: String,
    message_id: String,
    thread_id: Option<String>,
}

// ---------- Speichern ----------

/// Bringt den Stand aus der Outbox zu Gmail. Solange er unterwegs ist, hält er den Abgleich
/// nicht auf, und mit `halt` endet er.
pub(super) async fn save(
    client: &GoogleClient,
    mail: &OutgoingMail<'_>,
    halt: &Halt,
) -> Result<(), DeliveryError> {
    if mail.entry.draft_attempt.is_some() {
        is_there(client, mail).await?;
    }
    if current(mail).await?.uploaded_revision >= mail.entry.revision {
        // Er kam schon an, nur die Antwort nicht.
        return Ok(());
    }
    let form = Form::Draft(mail.entry.revision);
    store(client, mail, form, halt, false).await?;
    Ok(())
}

/// Ob der Entwurf noch so bei Gmail liegt, wie Daylane ihn kennt; siehe [`locate`].
pub(super) async fn is_there(
    client: &GoogleClient,
    mail: &OutgoingMail<'_>,
) -> Result<bool, DeliveryError> {
    let _labels = client.lock_labels().await;
    Ok(locate(client, mail).await?.is_some())
}

/// Was jetzt im Entwurf liegt.
pub(super) struct Stored {
    pub draft_id: String,
    /// Sonst hat jemand den Entwurf bei Gmail schon wieder geändert oder gelöscht.
    pub is_current: bool,
}

/// Legt die Mail aus der Outbox in ihren Entwurf bei Gmail oder in einen neuen. Ein Stand, von dem
/// offen ist, ob er ankam, sollte vorher geklärt sein ([`is_there`]).
///
/// Verschwindet der Entwurf, während die fertige Mail hochgeht, entsteht kein neuer
/// ([`DeliveryError::DraftVanished`]): Vielleicht ging er im Browser hinaus. Dasselbe gilt mit
/// `only_known`, wenn er eben noch da war und schon vorher fehlt.
pub(super) async fn store(
    client: &GoogleClient,
    mail: &OutgoingMail<'_>,
    form: Form,
    halt: &Halt,
    only_known: bool,
) -> Result<Stored, DeliveryError> {
    let OutgoingMail {
        db,
        account_id,
        entry,
    } = *mail;
    let mut written_at = now_seconds();
    let (ready, mut message, key) = loop {
        // Eine Weiterleitung holt dafür vielleicht erst große Anhänge.
        let ready = tokio::select! {
            biased;
            () = halt.raised() => return Err(DeliveryError::Overtaken),
            ready = compose(client, mail, form, written_at) => ready?.own_copy(),
        };
        upload::require_fit(&ready)?;
        let mut message = Message::default();
        Header::read(&ready).fill(&mut message);
        let key = draft_key(&message);
        if !db::is_gmail_draft_awaited(db, account_id, key).await? {
            break (ready, message, key);
        }
        // Zwei offene Stände aus derselben Sekunde wären nicht zu unterscheiden.
        written_at += 1;
    };

    let labels = client.lock_labels().await;
    let history_id = changes::profile(client).await?.history_id;
    // Erst jetzt nachsehen: Was später mit dem Entwurf geschieht, nennt der Verlauf.
    let located = locate(client, mail).await?;
    if only_known && located.is_none() {
        return Err(DeliveryError::DraftVanished);
    }
    let state = db::gmail_history_id(db, account_id).await?;
    let thread = thread_of(mail).await?;
    let thread_id = match &located {
        Some(at) => at.thread_id.clone(),
        None => thread.as_ref().map(|thread| thread.id.clone()),
    };
    let trace = GmailTrace {
        is_open: true,
        ..trace_of(history_id, &ready, thread_id)
    };
    let attempt = DraftAttempt {
        revision: entry.revision,
        key,
        draft_id: located.as_ref().map(|at| at.draft_id.as_str()),
        thread: thread.as_ref(),
        trace: &trace,
    };
    db::begin_gmail_draft(db, account_id, &entry.id, &attempt).await?;
    drop(labels);

    let replaced = located.as_ref();
    let sent = send(client, mail, form, &attempt, replaced, &ready, halt).await;
    let (draft, new_thread) = sent?;

    let _labels = client.lock_labels().await;
    let followed = db::gmail_history_id(db, account_id).await? != state;
    let is_current = !followed || {
        // Der Abgleich war inzwischen weiter und nennt den Stand nicht noch einmal. Vielleicht
        // gibt es ihn schon nicht mehr.
        let now = get(client, &draft.id).await?;
        now.is_some_and(|now| now.message.id == draft.message.id)
    };
    complete(&mut message, &ready, draft.message);
    let stored = StoredDraft {
        revision: entry.revision,
        draft_id: &draft.id,
        message: &message,
        is_current,
        thread: new_thread.as_ref(),
    };
    db::store_gmail_draft(db, account_id, &entry.id, &stored).await?;
    Ok(Stored {
        draft_id: draft.id,
        is_current,
    })
}

/// Woran eine ganze Mail wiederzuerkennen ist, siehe [`content_key`].
pub(super) fn key_of(mail: &[u8]) -> i64 {
    let root = Part::of_mail(mail).unwrap_or_default();
    let layout = root.layout();
    let body = layout.body(|part| part.cut(mail));
    let files = layout.files(|part| part.decode(part.cut(mail)).len());
    content_key(&Header::read(mail), &body, &files)
}

/// Woran sich zeigt, ob der Entwurf mit dem Inhalt `mail` hinausging. `history_id` nennt das
/// Postfach, bevor feststand, dass es den Entwurf noch gibt.
fn trace_of(history_id: String, mail: &[u8], thread_id: Option<String>) -> GmailTrace {
    GmailTrace {
        history_id,
        began_at: now_seconds(),
        thread_id,
        is_open: false,
        key: key_of(mail),
        others: Vec::new(),
    }
}

/// Der Eintrag, wie er gerade in der Datenbank steht: Auch der Abgleich ändert daran etwas. Ist
/// er schon zu einem anderen Konto umgezogen, der bisherige.
async fn current(mail: &OutgoingMail<'_>) -> sqlx::Result<OutboxEntry> {
    let entry = db::get_outbox(mail.db, mail.account_id, &mail.entry.id).await?;
    Ok(entry.unwrap_or_else(|| mail.entry.clone()))
}

/// Lädt den Stand hoch, an die Stelle von `replaced`. Nennt dazu die neue Unterhaltung, wenn Gmail
/// die bisherige nicht mehr kannte.
async fn send(
    client: &GoogleClient,
    mail: &OutgoingMail<'_>,
    form: Form,
    attempt: &DraftAttempt<'_>,
    mut replaced: Option<&Located>,
    ready: &[u8],
    halt: &Halt,
) -> Result<(Draft, Option<GmailThread>), DeliveryError> {
    let subject = &mail.entry.content.subject;
    let wanted = attempt.thread;
    let wanted = wanted.filter(|thread| is_same_subject(&thread.subject, subject));
    let mut thread = wanted;
    loop {
        let about = match thread {
            Some(thread) => json!({ "message": { "threadId": thread.id } }),
            None => json!({}),
        };
        let delivered = match replaced {
            Some(at) => {
                let (path, units) = (["drafts", &at.draft_id], cost::UPDATE_DRAFT);
                let upload = client.upload(Method::PUT, units, &path, &about, ready)?;
                deliver(client, upload, replaced, halt).await
            }
            None => {
                let (path, units) = (["drafts"], cost::CREATE_DRAFT);
                let upload = client.upload(Method::POST, units, &path, &about, ready)?;
                deliver(client, upload, None, halt).await
            }
        };
        match delivered {
            Ok(Delivered::Draft(draft)) => {
                let new = draft.message.thread_id.clone();
                let new = new.filter(|_| wanted.is_some() && thread.is_none());
                let new = new.map(|id| GmailThread {
                    id,
                    subject: subject.clone(),
                });
                return Ok((draft, new));
            }
            Ok(Delivered::Halted) => {
                db::drop_draft_attempt(mail.db, mail.account_id, &mail.entry.id).await?;
                return Err(DeliveryError::Overtaken);
            }
            // Vielleicht gibt es nur die Unterhaltung nicht mehr.
            Err(ProviderError::NotFound(_) | ProviderError::Rejected(_)) if thread.is_some() => {
                thread = None;
            }
            // Inzwischen geändert, gelöscht oder gesendet: Dann wird es ein neuer.
            Ok(Delivered::Replaced) | Err(ProviderError::NotFound(_)) if replaced.is_some() => {
                let OutgoingMail { db, account_id, .. } = *mail;
                db::drop_draft_attempt(db, account_id, &mail.entry.id).await?;
                db::lose_gmail_draft(db, account_id, &mail.entry.id).await?;
                if form == Form::Outgoing {
                    // Vielleicht ging sie im Browser hinaus; das klärt der nächste Lauf.
                    return Err(DeliveryError::DraftVanished);
                }
                replaced = None;
                thread = wanted;
                let attempt = DraftAttempt {
                    draft_id: None,
                    ..*attempt
                };
                db::begin_gmail_draft(db, account_id, &mail.entry.id, &attempt).await?;
            }
            // Angekommen ist er wohl. Der nächste Lauf sieht nach.
            Ok(Delivered::Replaced) | Err(ProviderError::InvalidResponse(_)) => {
                return Err(ProviderError::Reset.into());
            }
            Err(e) => {
                if matches!(e, ProviderError::Rejected(_)) {
                    db::drop_draft_attempt(mail.db, mail.account_id, &mail.entry.id).await?;
                }
                return Err(e.into());
            }
        }
    }
}

/// Was aus einem Upload wurde. Außer bei `Draft` bleibt bei Gmail alles, wie es ist.
enum Delivered {
    Draft(Draft),
    /// Dort liegt nicht mehr, was er ersetzen soll.
    Replaced,
    /// Dieser Stand wird nicht mehr gebraucht.
    Halted,
}

/// Bringt den Upload zu Ende.
///
/// Gmail nimmt keine Bedingung an. Was jemand nach der letzten Frage schreibt, ersetzt der eigene
/// Stand deshalb doch, aber es geht dann nur noch ein kleiner Teil hinaus.
async fn deliver(
    client: &GoogleClient,
    mut upload: Upload<'_>,
    replaced: Option<&Located>,
    halt: &Halt,
) -> Result<Delivered, ProviderError> {
    loop {
        tokio::select! {
            biased;
            () = halt.raised() => return Ok(Delivered::Halted),
            sent = upload.send_ahead() => sent?,
        }
        // Nach einem kurzen ist die erste Frage noch frisch.
        if upload.is_long()
            && let Some(at) = replaced
        {
            let now = get(client, &at.draft_id).await?;
            if now.is_none_or(|now| now.message.id != at.message_id) {
                return Ok(Delivered::Replaced);
            }
        }
        if let Some(draft) = upload.finish().await? {
            return Ok(Delivered::Draft(draft));
        }
    }
}

/// Ergänzt, was außer den Kopfzeilen in der Liste steht. Gmail noch einmal zu fragen erübrigt
/// sich damit.
fn complete(message: &mut Message, ready: &[u8], stored: DraftMail) {
    message.id = stored.id;
    message.conversation_id = stored.thread_id;
    message.received_at = Some(format_utc(now_seconds()));
    message.categories = Some(Vec::new());
    if let Some(root) = Part::of_mail(ready) {
        message.has_attachments = Some(root.layout().has_attachments());
        let text = root.preview().map(|part| part.text(part.cut(ready)));
        let text = collapse_whitespace(&text.unwrap_or_default());
        message.body_preview = Some(preview(&text, PREVIEW_CHARS));
    }
    let mut labels = stored.label_ids;
    labels.insert(Place::Drafts.id().to_owned());
    set_labels(message, labels);
}

// ---------- Unterhaltung ----------

/// Die Unterhaltung, in die der Entwurf gehört: die bisherige oder die der Bezugsmail.
async fn thread_of(mail: &OutgoingMail<'_>) -> sqlx::Result<Option<GmailThread>> {
    let entry = current(mail).await?;
    if entry.gmail_thread.is_some() {
        return Ok(entry.gmail_thread);
    }
    let source = match &entry.source_message_id {
        Some(id) if entry.kind != ComposeKind::New => {
            db::get_message(mail.db, mail.account_id, id).await?
        }
        _ => None,
    };
    Ok(source.and_then(|source| {
        Some(GmailThread {
            id: source.conversation_id?,
            subject: source.subject.unwrap_or_default(),
        })
    }))
}

/// Ob eine Mail mit dem Betreff `b` zur Unterhaltung mit dem Betreff `a` gehört. Was Antworten
/// und Weiterleitungen davor setzen, zählt nicht.
fn is_same_subject(a: &str, b: &str) -> bool {
    let plain = |subject| collapse_whitespace(without_prefixes(subject)).to_lowercase();
    plain(a) == plain(b)
}

/// Der Betreff ohne „Re:“, „AW[2]:“ und Ähnliches davor; dieselben wie in `subject.ts`.
fn without_prefixes(subject: &str) -> &str {
    const PREFIXES: [&str; 12] = [
        "re", "aw", "antw", "wg", "fw", "fwd", "sv", "vs", "tr", "rif", "enc", "res",
    ];
    let mut rest = subject.trim();
    while let Some((start, after)) = rest.split_once([':', '：']) {
        let mut word = start.trim_end();
        for (open, close) in [('[', ']'), ('(', ')')] {
            if let Some((before, number)) =
                word.strip_suffix(close).and_then(|w| w.split_once(open))
                && !number.is_empty()
                && number.bytes().all(|byte| byte.is_ascii_digit())
            {
                word = before.trim_end();
            }
        }
        if !PREFIXES
            .iter()
            .any(|known| word.eq_ignore_ascii_case(known))
        {
            break;
        }
        rest = after.trim_start();
    }
    rest
}

// ---------- Finden ----------

/// Sucht den eigenen Entwurf bei Gmail und klärt dabei, was aus dem Stand wurde, von dem offen
/// ist, ob er ankam. `None`, wenn es den Entwurf dort nicht (mehr) so gibt; dann ist er auch
/// lokal vergessen. Nur mit [`GoogleClient::lock_labels`] aufrufen.
async fn locate(
    client: &GoogleClient,
    mail: &OutgoingMail<'_>,
) -> Result<Option<Located>, DeliveryError> {
    let OutgoingMail { db, account_id, .. } = *mail;
    let entry = current(mail).await?;
    let attempt = entry.draft_attempt.zip(entry.draft_key);
    let arrived = async |draft_id: String, message: &Message, revision| {
        let stored = StoredDraft {
            revision,
            draft_id: &draft_id,
            message,
            is_current: true,
            thread: None,
        };
        db::store_gmail_draft(db, account_id, &entry.id, &stored).await?;
        Ok::<_, DeliveryError>(Some(Located {
            draft_id,
            message_id: message.id.clone(),
            thread_id: message.conversation_id.clone(),
        }))
    };
    let Some(message_id) = &entry.remote_draft_id else {
        let Some((revision, key)) = attempt else {
            return Ok(None);
        };
        return match search(client, key).await? {
            Some((draft_id, message)) => arrived(draft_id, &message, revision).await,
            None => Ok(None),
        };
    };
    let draft = match &entry.gmail_draft_id {
        Some(id) => get(client, id).await?,
        None => find(client, message_id).await?,
    };
    if let Some(draft) = draft {
        if draft.message.id == *message_id {
            return Ok(Some(Located {
                draft_id: draft.id,
                message_id: draft.message.id,
                thread_id: draft.message.thread_id,
            }));
        }
        if let Some((revision, key)) = attempt
            && let Some(message) = fetch(client, &draft.message.id).await?
            && draft_key(&message) == key
        {
            return arrived(draft.id, &message, revision).await;
        }
    }
    db::lose_gmail_draft(db, account_id, &entry.id).await?;
    Ok(None)
}

/// Sucht einen neuen Entwurf unter denen, die Daylane noch nicht kennt: Die übrigen hat der
/// Abgleich schon zugeordnet. Auch verworfene, die Gmail noch löschen soll, sind bekannt, obwohl
/// ihre Mail hier schon fehlt. Passen mehrere, bleibt es offen, welcher der eigene ist, und keiner
/// gilt als gefunden.
async fn search(
    client: &GoogleClient,
    key: i64,
) -> Result<Option<(String, Message)>, ProviderError> {
    let mut drafts = Vec::new();
    each_page(client, |page| {
        drafts.extend(page);
        false
    })
    .await?;
    let ids: Vec<&str> = drafts.iter().map(|d| d.message.id.as_str()).collect();
    let known = db::known_or_changing_mails(&client.db, &client.account_id, &ids);
    let known = known.await.map_err(stored)?;
    drafts.retain(|draft| !known.contains(&draft.message.id));
    drafts.truncate(SEARCHED);
    let wanted = drafts.iter().map(|draft| MissingMail {
        id: draft.message.id.clone(),
        has_attachments: Some(false),
        is_new: false,
    });
    let (found, failure) = messages::fetch_until_failure(client, wanted.collect()).await?;
    if let Some(failure) = failure {
        return Err(failure);
    }
    let mut matching = found.iter().filter(|mail| draft_key(&mail.message) == key);
    let (Some(mail), None) = (matching.next(), matching.next()) else {
        return Ok(None);
    };
    let id = mail.message.id.as_str();
    // Erst ganz zeigt sie, ob sie Anhänge hat.
    let message = fetch(client, id).await?;
    let draft = drafts.iter().find(|draft| draft.message.id == id);
    Ok(draft.map(|draft| draft.id.clone()).zip(message))
}

/// Eine Mail für die Liste; `None`, wenn Gmail sie nicht mehr kennt.
async fn fetch(client: &GoogleClient, id: &str) -> Result<Option<Message>, ProviderError> {
    let wanted = MissingMail {
        id: id.to_owned(),
        has_attachments: None,
        is_new: false,
    };
    let found = messages::fetch(client, vec![wanted]).await?;
    Ok(found.into_iter().next().map(|mail| mail.message))
}

/// Der Entwurf, in dem die Mail `message_id` liegt.
async fn find(client: &GoogleClient, message_id: &str) -> Result<Option<Draft>, ProviderError> {
    let mut found = None;
    each_page(client, |page| {
        found = page
            .into_iter()
            .find(|draft| draft.message.id == message_id);
        found.is_some()
    })
    .await?;
    Ok(found)
}

/// Liest die Liste der Entwürfe, bis `take` genug hat.
async fn each_page(
    client: &GoogleClient,
    mut take: impl FnMut(Vec<Draft>) -> bool,
) -> Result<(), ProviderError> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct DraftPage {
        #[serde(default)]
        drafts: Vec<Draft>,
        next_page_token: Option<String>,
    }
    let mut token: Option<String> = None;
    loop {
        let mut query = vec![("maxResults", LIST_PAGE)];
        query.extend(token.as_deref().map(|token| ("pageToken", token)));
        let page: DraftPage = client.get(cost::LIST, &["drafts"], &query).await?;
        token = page.next_page_token;
        if take(page.drafts) || token.is_none() {
            return Ok(());
        }
    }
}

/// Der Entwurf mit der ID seiner jetzigen Mail; `None`, wenn es ihn nicht mehr gibt.
pub(super) async fn get(
    client: &GoogleClient,
    draft_id: &str,
) -> Result<Option<Draft>, ProviderError> {
    let (path, query) = (["drafts", draft_id], [("format", "minimal")]);
    match client.get(cost::MINIMAL, &path, &query).await {
        Ok(draft) => Ok(Some(draft)),
        Err(ProviderError::NotFound(_)) => Ok(None),
        Err(e) => Err(e),
    }
}

// ---------- Fortsetzen ----------

/// Der ganze Entwurf, um ihn fortzusetzen; `None`, wenn es ihn nicht mehr gibt.
pub(super) async fn read(
    client: &GoogleClient,
    message_id: &str,
) -> Result<Option<RemoteDraftContent>, ProviderError> {
    let state = changes::profile(client).await?.history_id;
    let raw = match content::raw(client, message_id).await {
        Ok(raw) => raw,
        Err(ProviderError::NotFound(_)) => return Ok(None),
        Err(e) => return Err(e),
    };
    let trace = trace_of(state, &raw.content, raw.thread_id.clone());
    let mail = WholeMail::read(raw.content).ok_or_else(content::unreadable)?;
    let is_draft = raw.label_ids.contains(Place::Drafts.id());
    let mut draft = read_draft(mail, is_draft).await?;
    let subject = draft.subject.clone().unwrap_or_default();
    if is_draft && let Some(rest) = &mut draft.rest {
        rest.gmail = Some(GmailDraft {
            id: find(client, message_id).await?.map(|draft| draft.id),
            thread: raw.thread_id.map(|id| GmailThread { id, subject }),
            trace: Some(trace),
        });
    }
    Ok(Some(draft))
}

// ---------- Löschen ----------

/// Löscht den Entwurf zu einer Mail der Outbox, auch einen Stand, von dem noch offen ist, ob er
/// ankam. Was jemand bei Gmail daraus gemacht hat, bleibt liegen. Ist offen, ob die Mail schon
/// hinausging, schadet es nicht: Gesendet, gäbe es den Entwurf nicht mehr.
pub(super) async fn discard(
    client: &GoogleClient,
    mail: &OutgoingMail<'_>,
) -> Result<(), DeliveryError> {
    if mail.entry.accepted {
        return Ok(());
    }
    let _labels = client.lock_labels().await;
    if let Some(at) = locate(client, mail).await? {
        delete_draft(client, &at.draft_id).await?;
        db::forget_gmail_draft(mail.db, mail.account_id, &at.message_id).await?;
    }
    Ok(())
}

/// Löscht den Entwurf, in dem die Mail `message_id` liegt, sofort und endgültig. Fehlt er schon,
/// ist das kein Fehler. Andere Mails löscht Daylane bei Gmail nicht.
pub(super) async fn delete(client: &GoogleClient, message_id: &str) -> Result<(), ProviderError> {
    if let Some(draft) = find(client, message_id).await? {
        return delete_draft(client, &draft.id).await;
    }
    match current_labels(client, message_id).await {
        Err(ProviderError::NotFound(_)) => Ok(()),
        Err(e) => Err(e),
        // Die Liste hinkt nach; später noch einmal.
        Ok(labels) if labels.contains(Place::Drafts.id()) => Err(ProviderError::Reset),
        Ok(_) => Err(ProviderError::Unsupported),
    }
}

async fn delete_draft(client: &GoogleClient, draft_id: &str) -> Result<(), ProviderError> {
    let path = ["drafts", draft_id];
    match client.delete(cost::DELETE_DRAFT, &path).await {
        Err(ProviderError::NotFound(_)) => Ok(()),
        result => result,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefixes_do_not_change_a_subject() {
        for (a, b) in [
            ("Chorprobe", "AW: Chorprobe"),
            ("Re: Chorprobe", "WG: aw[2]:  RE: chorprobe "),
            ("Antw (3) : Chor  probe", "Fwd：Chor probe"),
            ("", "Re:"),
        ] {
            assert!(is_same_subject(a, b), "{a} / {b}");
        }
        for (a, b) in [
            ("Chorprobe", "Chorprobe am Montag"),
            ("Termin: Chor", "Chor"),
            ("AW[x]: Chor", "Chor"),
        ] {
            assert!(!is_same_subject(a, b), "{a} / {b}");
        }
    }
}
