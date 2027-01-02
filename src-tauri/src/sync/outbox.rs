//! Outbox: eigene Mails erst lokal ablegen, dann mit Wiederholung senden.
//!
//! Der Anbieter bekommt jeweils die vollständige Mail ([`OutgoingMail`]). Wie sie
//! hinausgeht, ohne nach einem Abbruch doppelt anzukommen, weiß er selbst; bei
//! Microsoft steht das in [`crate::graph::drafts`].
//!
//! Bei einem Mailserver (SMTP) kann offen bleiben, ob eine Mail hinausging. Dann bleibt sie
//! als „unklar“ liegen, denn ein weiterer Versuch von selbst stellte sie womöglich doppelt
//! zu. Wie es dazu kommt, steht in `imap/sending.rs`.
//!
//! Lehnt der Anbieter eine Mail ab, bleibt sie als „fehlgeschlagen“
//! liegen, bis jemand sie erneut versucht oder verwirft.
//!
//! Entwürfe (Status `draft`) speichert der Anbieter nur. Hochgeladen wird, wenn
//! sich seit dem letzten Upload etwas geändert hat (`revision` > `uploaded_revision`).
//!
//! Bilder im Text sind Anhänge mit einer Content-ID, auf die der Text mit
//! `cid:` verweist. Steht ein Bild nicht (mehr) im Text, geht es nicht hinaus;
//! lokal bleibt es, falls es über „Rückgängig“ im Editor zurückkommt.
//!
//! „Später senden“ und die Bedenkzeit nach „Senden“ sind Mails, deren erster
//! Versuch in der Zukunft liegt (`next_attempt_at`).

use std::time::Duration;

use super::{SyncError, mail_ops};
use crate::db::{self, Db, OutboxAttachment, OutboxEntry, OutboxStatus, Waits};
use crate::model::{
    BodyType, ComposeKind, DraftContent, MailOp, Message, MessageBody, RemoteAttachment,
};
use crate::provider::{DeliveryError, MailProvider, OutgoingMail, ProviderError, Turns};
use crate::texts;

/// Erste Wartezeit nach einem vorübergehenden Fehler; verdoppelt sich je Versuch.
const FIRST_BACKOFF: Duration = Duration::from_secs(30);
/// Längste Wartezeit zwischen zwei Versuchen.
const MAX_BACKOFF: Duration = Duration::from_secs(30 * 60);
/// So oft kommt wieder, was der Anbieter ohne klaren Grund ablehnt; das dauert knapp acht
/// Minuten.
const DECLINED_RETRIES: i64 = 4;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct OutboxReport {
    /// Vom Anbieter angenommene Mails.
    pub sent: usize,
    /// Mails, die auf einen späteren Versuch warten.
    pub deferred: usize,
    /// Vom Anbieter abgelehnte Mails.
    pub failed: usize,
    /// Mails, bei denen offen ist, ob sie hinausgingen.
    pub unclear: usize,
    /// Entwürfe, die beim Anbieter gespeichert wurden.
    pub drafts_uploaded: usize,
}

impl OutboxReport {
    /// Etwas an den Mails im Postausgang hat sich geändert.
    pub fn changed(&self) -> bool {
        self.sent + self.deferred + self.failed + self.unclear > 0
    }
}

/// Sendet alle fälligen Mails der Outbox. Ist das Netz weg oder drosselt der Anbieter, warten auch
/// die übrigen Mails auf den nächsten Lauf, und die Entwürfe ebenso: Dann endet es mit `false`.
/// Nimmt er nur keine Mails zum Senden mehr an, warten allein sie.
pub async fn send_mails<P: MailProvider>(
    db: &Db,
    provider: &P,
    account_id: &str,
    turns: &Turns,
) -> Result<(OutboxReport, bool), sqlx::Error> {
    let mut report = OutboxReport::default();
    for due in db::due_outbox(db, account_id).await? {
        let _turn = turns.take(&due.id).await;
        // Ging sie gerade noch als Entwurf hinaus, steht erst jetzt fest, was daraus wurde.
        let entry = db::get_outbox(db, account_id, &due.id).await?;
        let Some(entry) = entry.filter(|entry| entry.status == OutboxStatus::Queued) else {
            continue;
        };
        let mail = OutgoingMail {
            db,
            account_id,
            entry: &entry,
        };
        let error = match provider.send_mail(&mail).await {
            Ok(()) => {
                db::delete_outbox(db, account_id, &entry.id).await?;
                report.sent += 1;
                continue;
            }
            Err(DeliveryError::Db(e)) => return Err(e),
            Err(DeliveryError::DraftVanished) => {
                // Der Entwurf wurde beim Anbieter gelöscht; beim nächsten Lauf neu anlegen.
                lose_draft(db, account_id, &entry.id).await?;
                db::retry_outbox_later(
                    db,
                    account_id,
                    &entry.id,
                    0,
                    Waits::ForNextTry,
                    texts::mail::draft_recreated(),
                )
                .await?;
                report.deferred += 1;
                continue;
            }
            // Das gibt es nur beim Speichern.
            Err(DeliveryError::Overtaken) => continue,
            Err(DeliveryError::Unclear) => {
                db::doubt_outbox(db, account_id, &entry.id).await?;
                report.unclear += 1;
                continue;
            }
            Err(DeliveryError::Provider(e)) => e,
        };

        let message = error.to_string();
        match classify(&error, entry.attempts) {
            Retry::Later(delay) => {
                let delay = delay.unwrap_or_else(|| backoff(entry.attempts));
                let at_limit = matches!(error, ProviderError::SendLimit { .. });
                let waits = if at_limit {
                    Waits::AtSendLimit
                } else {
                    Waits::ForNextTry
                };
                let delay = delay.as_secs();
                db::retry_outbox_later(db, account_id, &entry.id, delay, waits, &message).await?;
                report.deferred += 1;
                // Den übrigen sagt es der Anbieter gleich, und Entwürfe speichert er weiter.
                if at_limit {
                    continue;
                }
                // Offline oder gedrosselt: die übrigen Mails hätten dasselbe Problem.
                return Ok((report, false));
            }
            Retry::Never => {
                // Der Anbieter hat die Anfrage abgelehnt, also nichts gesendet.
                db::set_outbox_send_attempted(db, account_id, &entry.id, false).await?;
                db::fail_outbox(db, account_id, &entry.id, &message).await?;
                report.failed += 1;
            }
        }
    }

    Ok((report, true))
}

/// Speichert alle geänderten Entwürfe beim Anbieter; liefert, wie viele es wurden. Was sich
/// währenddessen ändert, kommt mit dem nächsten Lauf.
pub async fn upload_drafts<P: MailProvider>(
    db: &Db,
    provider: &P,
    account_id: &str,
    turns: &Turns,
) -> Result<usize, sqlx::Error> {
    let mut uploaded = 0;
    for dirty in db::dirty_drafts(db, account_id).await? {
        let (_turn, halt) = turns.take_for_upload(&dirty.id).await;
        let entry = db::get_outbox(db, account_id, &dirty.id).await?;
        let is_dirty = |entry: &OutboxEntry| {
            entry.status == OutboxStatus::Draft && entry.revision > entry.uploaded_revision
        };
        let Some(mut entry) = entry.filter(is_dirty) else {
            continue;
        };
        // Ein Entwurf darf halb getippte Adressen enthalten; der Anbieter nicht.
        let content = &mut entry.content;
        for list in [&mut content.to, &mut content.cc, &mut content.bcc] {
            list.retain(|r| is_plausible_address(r.address.as_deref()));
        }
        let mail = OutgoingMail {
            db,
            account_id,
            entry: &entry,
        };
        let saved = tokio::select! {
            saved = provider.save_draft(&mail, &halt) => saved,
            () = halt.overdue(), if provider.uploads_drafts_aside() => Err(DeliveryError::Overtaken),
        };
        match saved {
            Ok(()) => {
                db::set_draft_uploaded(db, account_id, &entry.id, entry.revision, None).await?;
                uploaded += 1;
            }
            Err(DeliveryError::Db(e)) => return Err(e),
            // Beim nächsten Lauf neu anlegen; der Entwurf bleibt geändert.
            Err(DeliveryError::DraftVanished) => lose_draft(db, account_id, &entry.id).await?,
            // Er bleibt geändert, oder es gibt ihn gleich nicht mehr.
            Err(DeliveryError::Overtaken) => {}
            // Das gibt es nur beim Senden.
            Err(DeliveryError::Unclear) => {}
            // Entwürfe zählen ihre Versuche nicht; die nächste Änderung ist der nächste.
            Err(DeliveryError::Provider(error)) => match classify(&error, DECLINED_RETRIES) {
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
    Ok(uploaded)
}

/// Ein ganzer Lauf, in dem niemand dazwischenkommt.
#[cfg(test)]
pub async fn process_outbox<P: MailProvider>(
    db: &Db,
    provider: &P,
    account_id: &str,
) -> Result<OutboxReport, sqlx::Error> {
    let turns = Turns::default();
    let (mut report, goes_on) = send_mails(db, provider, account_id, &turns).await?;
    if goes_on {
        report.drafts_uploaded = upload_drafts(db, provider, account_id, &turns).await?;
    }
    Ok(report)
}

/// Der Entwurf beim Anbieter ist weg; samt Zitat und Anhängen dort vergessen.
async fn lose_draft(db: &Db, account_id: &str, outbox_id: &str) -> sqlx::Result<()> {
    db::set_outbox_draft(db, account_id, outbox_id, None).await?;
    db::forget_remote_attachments(db, account_id, outbox_id).await
}

/// Was aus dem Wunsch wurde, einen Entwurf aus dem Postfach fortzusetzen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Adoption {
    Adopted {
        /// Am Entwurf beim Anbieter hängen Dateien, die nicht lokal liegen.
        has_remote_files: bool,
    },
    Gone,
    /// Es ist kein Entwurf mehr.
    Sent,
}

/// Übernimmt den Entwurf `message_id`, der nur beim Anbieter liegt, als lokalen Entwurf `id`.
pub async fn adopt_draft<P: MailProvider>(
    db: &Db,
    provider: &P,
    account_id: &str,
    message_id: &str,
    id: &str,
) -> Result<Adoption, SyncError> {
    let listed = db::get_message(db, account_id, message_id).await?;
    let Some(remote) = provider.draft_content(message_id).await? else {
        db::delete_message(db, account_id, message_id).await?;
        return Ok(Adoption::Gone);
    };
    if !remote.is_draft {
        return Ok(Adoption::Sent);
    }
    let content = DraftContent {
        subject: remote.subject.unwrap_or_default(),
        to: remote.to,
        cc: remote.cc,
        bcc: remote.bcc,
        body_html: as_html(&remote.body),
    };
    let has_remote_files = match &remote.rest {
        Some(rest) => {
            db::adopt_whole_draft(db, account_id, id, message_id, &content, rest).await?;
            false
        }
        None => {
            db::adopt_draft(db, account_id, id, message_id, &content).await?;
            listed.and_then(|m| m.has_attachments).unwrap_or(false)
        }
    };
    Ok(Adoption::Adopted { has_remote_files })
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
/// zum bisherigen; dort verschwindet der Entwurf danach, siehe [`remove_at_provider`].
pub async fn change_sender<P: MailProvider>(
    db: &Db,
    provider: &P,
    from: &str,
    id: &str,
    to: &str,
    op_id: &str,
) -> Result<SenderChange, SyncError> {
    let entry = db::get_outbox(db, from, id).await?;
    let Some(entry) =
        entry.filter(|e| e.status == OutboxStatus::Draft && e.kind == ComposeKind::New)
    else {
        return Ok(SenderChange::NotPossible);
    };
    if let Some(draft_id) = &entry.remote_draft_id
        && provider.keeps_draft_files()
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
    remove_at_provider(db, provider, from, &entry, op_id).await?;
    if let Some(draft_id) = &entry.remote_draft_id {
        db::delete_message(db, from, draft_id).await?;
    }
    Ok(SenderChange::Changed)
}

/// Verwirft eine Mail oder einen Entwurf der Outbox, samt dem Entwurf beim Anbieter, siehe
/// [`remove_at_provider`].
pub async fn discard<P: MailProvider>(
    db: &Db,
    provider: &P,
    account_id: &str,
    entry: &OutboxEntry,
    op_id: &str,
) -> sqlx::Result<()> {
    remove_at_provider(db, provider, account_id, entry, op_id).await?;
    db::delete_outbox(db, account_id, &entry.id).await?;
    if entry.status == OutboxStatus::Draft
        && let Some(draft_id) = &entry.remote_draft_id
    {
        // Sonst stünde der Entwurf bis zum nächsten Abgleich noch im Ordner.
        db::delete_message(db, account_id, draft_id).await?;
    }
    Ok(())
}

/// Löscht den Entwurf beim Anbieter. Geht das gerade nicht, etwa offline, holt es Daylane
/// als Änderung `op_id` nach; bis dahin bringt ihn auch der Abgleich nicht zurück. Nur ein
/// Stand, von dem noch offen ist, ob er beim Anbieter ankam, kann dann liegen bleiben.
async fn remove_at_provider<P: MailProvider>(
    db: &Db,
    provider: &P,
    account_id: &str,
    entry: &OutboxEntry,
    op_id: &str,
) -> sqlx::Result<()> {
    let mail = OutgoingMail {
        db,
        account_id,
        entry,
    };
    if provider.discard_draft(&mail).await.is_ok() {
        return Ok(());
    }
    // Vielleicht hat sich gerade gezeigt, welche Mail sein letzter Stand ist.
    let current = db::get_outbox(db, account_id, &entry.id).await?;
    let entry = current.as_ref().unwrap_or(entry);
    let Some(draft_id) = provider.draft_to_discard(entry) else {
        return Ok(());
    };
    let mut tx = db::begin_write(db).await?;
    // Den Abgleich mit ihm gab es vielleicht noch nicht.
    let draft = db::find_message(&mut tx, account_id, draft_id).await?;
    let draft = draft.unwrap_or_else(|| Message {
        id: draft_id.to_owned(),
        subject: Some(entry.content.subject.clone()),
        ..Message::default()
    });
    mail_ops::queue_one(&mut tx, account_id, op_id, &draft, MailOp::Delete).await?;
    tx.commit().await
}

/// Ob der Anhang beim Anbieter eine Kopie eines lokalen ist. Bei einem Upload
/// mit offenem Ausgang entscheidet der Name.
fn is_known(local: &[OutboxAttachment], remote: &RemoteAttachment) -> bool {
    local.iter().any(|l| match &l.remote_id {
        Some(id) => *id == remote.id,
        None => l.upload_attempted && l.name == remote.name,
    })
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

pub(crate) enum Retry {
    /// Später erneut versuchen; ohne Angabe mit wachsender Wartezeit.
    Later(Option<Duration>),
    Never,
}

/// Ob sich nach `attempts` gescheiterten Versuchen noch einer lohnt.
pub(crate) fn classify(error: &ProviderError, attempts: i64) -> Retry {
    match error {
        ProviderError::Declined(_) if attempts < DECLINED_RETRIES => Retry::Later(None),
        ProviderError::Throttled { retry_after } | ProviderError::SendLimit { retry_after } => {
            Retry::Later(Some(*retry_after))
        }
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
        | ProviderError::Declined(_)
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

pub(crate) fn escape_html(text: &str) -> String {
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

/// Setzt den eigenen Text an den Anfang des Entwurfs mit dem Zitat, also über
/// Trennlinie und Zitat. Ohne `<body>` steht er ganz vorn.
pub fn insert_above_quote(own_html: &str, draft_html: &str) -> String {
    let own = format!("<div>{own_html}</div>");
    match after_body_tag(draft_html) {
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

/// Wo in einem HTML-Dokument der Inhalt von `<body>` beginnt.
pub fn after_body_tag(html: &str) -> Option<usize> {
    let lower = html.to_ascii_lowercase();
    let start = lower.match_indices("<body").map(|(i, _)| i).find(|&i| {
        // `<body` gefolgt von `>` oder Leerraum, nicht etwa `<bodyx`.
        matches!(
            lower.as_bytes().get(i + 5),
            Some(b'>' | b' ' | b'\t' | b'\n' | b'\r')
        )
    })?;
    html[start..].find('>').map(|end| start + end + 1)
}
