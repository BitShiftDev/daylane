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
//! Lehnt der Anbieter eine Mail ab, bleibt sie als „fehlgeschlagen“
//! liegen, bis jemand sie erneut versucht oder verwirft.
//!
//! Entwürfe (Status `draft`) durchlaufen die Schritte 1 bis 3 und die Anhänge,
//! werden aber nicht gesendet. Hochgeladen wird nur, wenn sich seit dem
//! letzten Upload etwas geändert hat (`revision` > `uploaded_revision`).
//!
//! Anhänge gehen vor dem Senden an den Entwurf: kleine in einem Aufruf, große
//! in Teilen. Vor dem Upload wird `upload_attempted` gespeichert. Ging die
//! Antwort verloren, sucht der nächste Versuch am Entwurf einen Anhang mit
//! demselben Namen, der noch keinem lokalen gehört, statt ihn doppelt anzuhängen.
//!
//! Bilder im Text sind Anhänge mit einer Content-ID, auf die der Text mit
//! `cid:` verweist. Steht ein Bild nicht (mehr) im Text, geht es nicht hinaus;
//! lokal bleibt es, falls es über „Rückgängig“ im Editor zurückkommt.
//!
//! „Später senden“ und die Bedenkzeit nach „Senden“ sind Mails, deren erster
//! Versuch in der Zukunft liegt (`next_attempt_at`).

use std::collections::HashSet;
use std::time::Duration;

use super::SyncError;
use crate::db::{self, Db, OutboxAttachment, OutboxEntry, OutboxStatus};
use crate::inline::referenced_ids;
use crate::model::{
    BodyType, ComposeKind, DraftContent, MessageBody, RemoteAttachment, UploadProgress,
};
use crate::provider::{MailProvider, ProviderError, SMALL_ATTACHMENT_LIMIT, UPLOAD_CHUNK_SIZE};
use crate::texts;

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
    /// Entwürfe, die beim Anbieter gespeichert wurden.
    pub drafts_uploaded: usize,
}

impl OutboxReport {
    /// Etwas an den Mails im Postausgang hat sich geändert.
    pub fn changed(&self) -> bool {
        self.sent + self.deferred + self.failed > 0
    }
}

/// Sendet alle fälligen Mails der Outbox. Ist das Netz weg oder drosselt der
/// Anbieter, warten auch die übrigen Mails auf den nächsten Lauf.
pub async fn process_outbox<P: MailProvider>(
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
                lose_draft(db, account_id, &entry.id).await?;
                db::retry_outbox_later(
                    db,
                    account_id,
                    &entry.id,
                    0,
                    texts::mail::draft_recreated(),
                )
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
                return Ok(report);
            }
            Retry::Never => {
                // Der Anbieter hat die Anfrage abgelehnt, also nichts gesendet.
                db::set_outbox_send_attempted(db, account_id, &entry.id, false).await?;
                db::fail_outbox(db, account_id, &entry.id, &message).await?;
                report.failed += 1;
            }
        }
    }

    for entry in db::dirty_drafts(db, account_id).await? {
        match prepare_draft(db, provider, account_id, &entry, Purpose::Save).await {
            Ok(_) => {
                db::set_draft_uploaded(db, account_id, &entry.id, entry.revision, None).await?;
                report.drafts_uploaded += 1;
            }
            Err(Step::Db(e)) => return Err(e),
            // Beim nächsten Lauf neu anlegen; der Entwurf bleibt geändert.
            Err(Step::DraftVanished) => lose_draft(db, account_id, &entry.id).await?,
            Err(Step::Provider(error)) => match classify(&error) {
                // Der Entwurf bleibt geändert und wird beim nächsten Lauf erneut gespeichert.
                Retry::Later(_) => break,
                // Erst die nächste Änderung versucht es wieder; gesendet wird ohnehin neu.
                Retry::Never => {
                    db::set_draft_uploaded(
                        db,
                        account_id,
                        &entry.id,
                        entry.revision,
                        Some(&error.to_string()),
                    )
                    .await?;
                }
            },
        }
    }
    Ok(report)
}

/// Wozu der Entwurf beim Anbieter vorbereitet wird.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Purpose {
    /// Nur speichern; unfertige Empfänger werden weggelassen.
    Save,
    /// Danach senden.
    Send,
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

async fn deliver<P: MailProvider>(
    db: &Db,
    provider: &P,
    account_id: &str,
    entry: &OutboxEntry,
) -> Result<(), Step> {
    if entry.send_attempted {
        return resolve_uncertain_send(db, provider, account_id, entry).await;
    }

    let draft_id = prepare_draft(db, provider, account_id, entry, Purpose::Send).await?;

    db::set_outbox_send_attempted(db, account_id, &entry.id, true).await?;
    if !provider.send_draft(&draft_id).await? {
        lose_draft(db, account_id, &entry.id).await?;
        return Err(Step::DraftVanished);
    }
    Ok(())
}

/// Legt den Entwurf beim Anbieter an (falls nötig), setzt seinen Inhalt und
/// gleicht die Anhänge ab. Gibt die ID des Entwurfs zurück.
async fn prepare_draft<P: MailProvider>(
    db: &Db,
    provider: &P,
    account_id: &str,
    entry: &OutboxEntry,
    purpose: Purpose,
) -> Result<String, Step> {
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
                        lose_draft(db, account_id, &entry.id).await?;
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
    let mut content = DraftContent {
        body_html,
        ..entry.content.clone()
    };
    if purpose == Purpose::Save {
        // Ein Entwurf darf halb getippte Adressen enthalten; der Anbieter nicht.
        for list in [&mut content.to, &mut content.cc, &mut content.bcc] {
            list.retain(|r| is_plausible_address(r.address.as_deref()));
        }
    }

    if !provider
        .update_draft(&draft_id, &content, &entry.id)
        .await?
    {
        lose_draft(db, account_id, &entry.id).await?;
        return Err(Step::DraftVanished);
    }

    // Das Zitat zählt nicht mit: Seine Bilder verwaltet der Anbieter.
    let shown = referenced_ids(&MessageBody {
        content_type: BodyType::Html,
        content: entry.content.body_html.clone(),
    });
    sync_attachments(db, provider, account_id, &entry.id, &draft_id, &shown).await?;
    Ok(draft_id)
}

/// Der Entwurf beim Anbieter ist weg; samt Zitat und Anhängen dort vergessen.
async fn lose_draft(db: &Db, account_id: &str, outbox_id: &str) -> sqlx::Result<()> {
    db::set_outbox_draft(db, account_id, outbox_id, None).await?;
    db::forget_remote_attachments(db, account_id, outbox_id).await
}

/// Bringt die Anhänge des Entwurfs beim Anbieter auf den lokalen Stand:
/// entfernte löschen, neue hochladen. Anhänge, die der Anbieter selbst
/// angelegt hat (etwa bei Weiterleitungen), bleiben unberührt. `shown` sind die
/// Content-IDs der Bilder, die der Text zeigt.
async fn sync_attachments<P: MailProvider>(
    db: &Db,
    provider: &P,
    account_id: &str,
    outbox_id: &str,
    draft_id: &str,
    shown: &HashSet<String>,
) -> Result<(), Step> {
    let attachments = db::outbox_attachments(db, account_id, outbox_id).await?;
    let wanted = |a: &OutboxAttachment| {
        !a.removed
            && a.content_id
                .as_ref()
                .is_none_or(|id| shown.contains(&id.to_ascii_lowercase()))
    };

    for unwanted in attachments.iter().filter(|a| !wanted(a)) {
        if let Some(remote_id) = &unwanted.remote_id {
            provider.delete_attachment(draft_id, remote_id).await?;
        } else if unwanted.upload_attempted {
            // Ob der Upload ankam, ist offen; ein gleichnamiger Anhang ohne
            // lokalen Besitzer wäre dieser.
            if let Some(found) = unclaimed_match(provider, draft_id, &attachments, unwanted).await?
            {
                provider.delete_attachment(draft_id, &found).await?;
            }
        }
        if unwanted.removed {
            db::delete_attachment_row(db, account_id, outbox_id, &unwanted.id).await?;
        } else {
            db::set_attachment_remote_id(db, account_id, outbox_id, &unwanted.id, None).await?;
        }
    }

    let pending: Vec<&OutboxAttachment> = attachments
        .iter()
        .filter(|a| wanted(a) && a.remote_id.is_none())
        .collect();
    let mut claimed: HashSet<String> = attachments
        .iter()
        .filter(|a| wanted(a))
        .filter_map(|a| a.remote_id.clone())
        .collect();
    for attachment in pending {
        if attachment.upload_attempted
            && let Some(found) =
                unclaimed_match(provider, draft_id, &attachments, attachment).await?
            && claimed.insert(found.clone())
        {
            db::set_attachment_remote_id(db, account_id, outbox_id, &attachment.id, Some(&found))
                .await?;
            continue;
        }
        db::set_attachment_upload_attempted(db, account_id, outbox_id, &attachment.id).await?;
        match upload(db, provider, account_id, outbox_id, draft_id, attachment).await? {
            Some(remote_id) => {
                claimed.insert(remote_id.clone());
                db::set_attachment_remote_id(
                    db,
                    account_id,
                    outbox_id,
                    &attachment.id,
                    Some(&remote_id),
                )
                .await?;
            }
            None => {
                // Hochgeladen, aber ohne ID: beim nächsten Abgleich über den Namen zuordnen.
                return Err(Step::Provider(ProviderError::Network(
                    texts::provider::upload_without_id().into(),
                )));
            }
        }
    }
    Ok(())
}

/// Was aus dem Wunsch wurde, einen Entwurf von einem anderen Konto zu senden.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SenderChange {
    Changed,
    /// Es gibt keinen solchen Entwurf, oder er antwortet auf eine Mail des Kontos.
    NotPossible,
    /// Der Entwurf hat Anhänge, die nur beim Anbieter liegen (etwa in Outlook
    /// angehängt); beim Wechsel gingen sie verloren.
    FilesAtProvider,
}

/// Legt den Entwurf `id` von einem Konto zu einem anderen. `provider` gehört
/// zum bisherigen; dort verschwindet der Entwurf danach.
pub async fn change_sender<P: MailProvider>(
    db: &Db,
    provider: &P,
    from: &str,
    id: &str,
    to: &str,
) -> Result<SenderChange, SyncError> {
    let entry = db::get_outbox(db, from, id).await?;
    let Some(entry) =
        entry.filter(|e| e.status == OutboxStatus::Draft && e.kind == ComposeKind::New)
    else {
        return Ok(SenderChange::NotPossible);
    };
    if let Some(draft_id) = &entry.remote_draft_id
        && let Some(remote) = provider.list_attachments(draft_id).await?
    {
        let local = db::outbox_attachments(db, from, id).await?;
        if !remote.iter().all(|r| is_known(&local, r)) {
            return Ok(SenderChange::FilesAtProvider);
        }
    }
    if !db::move_draft(db, from, id, to).await? {
        return Ok(SenderChange::NotPossible);
    }
    if let Some(draft_id) = &entry.remote_draft_id {
        // Fehler hier lassen nur einen Entwurf zurück; der Wechsel gilt trotzdem.
        let _ = provider.delete_message(draft_id).await;
        db::delete_message(db, from, draft_id).await?;
    }
    Ok(SenderChange::Changed)
}

/// Ob der Anhang beim Anbieter eine Kopie eines lokalen ist. Bei einem Upload
/// mit offenem Ausgang entscheidet der Name.
fn is_known(local: &[OutboxAttachment], remote: &RemoteAttachment) -> bool {
    local.iter().any(|l| match &l.remote_id {
        Some(id) => *id == remote.id,
        None => l.upload_attempted && l.name == remote.name,
    })
}

/// Ein Anhang am Entwurf mit dem Namen von `attachment`, bei Bildern im Text mit
/// seiner Content-ID, der keinem lokalen Anhang gehört. Fehlt der Entwurf, ist er verschwunden.
async fn unclaimed_match<P: MailProvider>(
    provider: &P,
    draft_id: &str,
    attachments: &[OutboxAttachment],
    attachment: &OutboxAttachment,
) -> Result<Option<String>, Step> {
    let Some(remote) = provider.list_attachments(draft_id).await? else {
        return Err(Step::DraftVanished);
    };
    let claimed: HashSet<&str> = attachments
        .iter()
        .filter_map(|a| a.remote_id.as_deref())
        .collect();
    Ok(remote
        .into_iter()
        .find(|r| {
            let same = match &attachment.content_id {
                Some(id) => r.content_id.as_ref() == Some(id),
                // Eingefügte Bilder heißen oft gleich; sie gehören zu ihrer Content-ID.
                None => {
                    r.name == attachment.name
                        && !attachments
                            .iter()
                            .any(|a| a.content_id.is_some() && a.content_id == r.content_id)
                }
            };
            same && !claimed.contains(r.id.as_str())
        })
        .map(|r| r.id))
}

/// Lädt einen Anhang hoch und gibt seine ID beim Anbieter zurück, falls bekannt.
async fn upload<P: MailProvider>(
    db: &Db,
    provider: &P,
    account_id: &str,
    outbox_id: &str,
    draft_id: &str,
    attachment: &OutboxAttachment,
) -> Result<Option<String>, Step> {
    let size = attachment.size as u64;
    if size < SMALL_ATTACHMENT_LIMIT {
        let content =
            db::attachment_chunk(db, account_id, outbox_id, &attachment.id, 0, size).await?;
        return match provider
            .add_attachment(draft_id, attachment.info(), &content)
            .await?
        {
            Some(id) => Ok(Some(id)),
            None => Err(Step::DraftVanished),
        };
    }

    let Some(url) = provider
        .create_upload_session(draft_id, attachment.info(), size)
        .await?
    else {
        return Err(Step::DraftVanished);
    };
    let mut offset = 0;
    loop {
        let chunk = db::attachment_chunk(
            db,
            account_id,
            outbox_id,
            &attachment.id,
            offset,
            UPLOAD_CHUNK_SIZE,
        )
        .await?;
        if chunk.is_empty() {
            return Err(Step::Provider(ProviderError::InvalidResponse(
                texts::provider::upload_past_end().into(),
            )));
        }
        match provider.upload_chunk(&url, offset, size, &chunk).await? {
            UploadProgress::More { next_offset } if next_offset > offset => offset = next_offset,
            UploadProgress::More { .. } => {
                return Err(Step::Provider(ProviderError::InvalidResponse(
                    texts::provider::upload_stuck().into(),
                )));
            }
            UploadProgress::Done { attachment_id } => return Ok(attachment_id),
        }
    }
}

/// Nur eine grobe Prüfung; ob es die Adresse gibt, weiß erst der Anbieter.
pub fn is_plausible_address(address: Option<&str>) -> bool {
    let Some(address) = address else {
        return false;
    };
    match address.split_once('@') {
        Some((local, domain)) => {
            !local.is_empty()
                && domain.contains('.')
                && !domain.starts_with('.')
                && !domain.ends_with('.')
                && !address
                    .chars()
                    .any(|c| c.is_whitespace() || c == '<' || c == '>')
                && !domain.contains('@')
        }
        None => false,
    }
}

/// Neue Mails tragen die Markierung schon beim Anlegen. Ist das Anlegen
/// beim letzten Mal nur ohne Antwort geblieben, wird der Entwurf übernommen
/// statt ein zweiter angelegt. Antworten bekommen die Markierung erst im
/// nächsten Schritt; ein verwaister Entwurf bleibt dort im Entwurfsordner.
async fn create_or_adopt_draft<P: MailProvider>(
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
async fn resolve_uncertain_send<P: MailProvider>(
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
            // Anhänge sind schon dran: Gesendet wird erst nach ihrem Upload.
            // Fehlt er jetzt, ist er inzwischen verschickt.
            provider.send_draft(&draft.id).await?;
            Ok(())
        }
        None => Ok(()),
    }
}

pub(super) enum Retry {
    /// Später erneut versuchen; ohne Angabe mit wachsender Wartezeit.
    Later(Option<Duration>),
    Never,
}

pub(super) fn classify(error: &ProviderError) -> Retry {
    match error {
        ProviderError::Throttled { retry_after } => Retry::Later(Some(*retry_after)),
        // Ohne Zugriff aufs Postfach ist nichts abgelehnt; es wartet, bis er wieder da ist.
        ProviderError::Network(_)
        | ProviderError::Auth(_)
        | ProviderError::Reset
        | ProviderError::NoAccess
        | ProviderError::Broken(_)
        | ProviderError::Unavailable(_) => Retry::Later(None),
        ProviderError::Unauthorized(_)
        | ProviderError::Forbidden(_)
        | ProviderError::NotFound(_)
        | ProviderError::Conflict(_)
        | ProviderError::Rejected(_)
        | ProviderError::Unsupported
        | ProviderError::SendAsDenied
        | ProviderError::InvalidResponse(_) => Retry::Never,
    }
}

pub(super) fn backoff(attempts: i64) -> Duration {
    let factor = 1u32 << attempts.clamp(0, 10);
    FIRST_BACKOFF.saturating_mul(factor).min(MAX_BACKOFF)
}

/// Text als HTML; reiner Text wird maskiert und behält seine Zeilen.
pub fn as_html(body: &MessageBody) -> String {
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
