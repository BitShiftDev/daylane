//! Senden und Entwürfe speichern über Graph.
//!
//! Gesendet wird in Schritten über einen Entwurf bei Microsoft, damit eine
//! abgebrochene Übertragung keine Mail doppelt verschickt:
//!
//! 1. Entwurf anlegen (neu, als Antwort oder Weiterleitung) und seine ID speichern.
//! 2. Bei Antworten den von Microsoft erzeugten Text samt Zitat einmal holen und speichern.
//! 3. Entwurf vollständig setzen (Betreff, Empfänger, Text, Markierung); wiederholbar.
//! 4. `send_attempted` speichern, dann senden.
//!
//! Bleibt nach Schritt 4 offen, ob Microsoft gesendet hat (Netzwerkfehler),
//! klärt der nächste Versuch das über die Markierung: Gibt es noch einen
//! markierten Entwurf, wird er gesendet; sonst gilt die Mail als verschickt.
//!
//! Zum Speichern durchläuft ein Entwurf die Schritte 1 bis 3 und die Anhänge.
//!
//! Anhänge gehen vor dem Senden an den Entwurf: kleine in einem Aufruf, große
//! in Teilen. Vor dem Upload wird `upload_attempted` gespeichert. Ging die
//! Antwort verloren, sucht der nächste Versuch am Entwurf einen Anhang mit
//! demselben Namen, der noch keinem lokalen gehört, statt ihn doppelt anzuhängen.

use std::collections::HashSet;
use std::future::Future;

use crate::db::{self, OutboxAttachment, OutboxEntry};
use crate::model::{ComposeKind, DraftContent, FileInfo, RemoteDraft, UploadProgress};
use crate::provider::{
    DeliveryError, MailProvider, OutgoingMail, ProviderError, SMALL_ATTACHMENT_LIMIT,
    UPLOAD_CHUNK_SIZE,
};
use crate::sync::outbox::{as_html, insert_above_quote};
use crate::texts;

/// Die einzelnen Aufrufe an einem Entwurf. Ein eigener Trait, damit die Tests
/// dieselben Schritte gegen ein nachgebautes Postfach gehen.
pub trait DraftCalls: MailProvider {
    /// Legt einen Entwurf an: neu oder als Antwort bzw. Weiterleitung zu
    /// `source_id`. Bei Antworten setzt der Anbieter Betreff, Empfänger und Zitat.
    /// `marker` kennzeichnet neue Entwürfe, damit `find_by_marker` sie nach
    /// einem Abbruch wiederfindet. Gibt die ID des Entwurfs zurück.
    fn create_draft(
        &self,
        kind: ComposeKind,
        source_id: Option<&str>,
        marker: &str,
    ) -> impl Future<Output = Result<String, ProviderError>> + Send;

    /// Entwürfe und verschickte Mails mit der Markierung `marker`.
    fn find_by_marker(
        &self,
        marker: &str,
    ) -> impl Future<Output = Result<Vec<RemoteDraft>, ProviderError>> + Send;

    /// Setzt Betreff, Empfänger, Text und Markierung eines Entwurfs. Dasselbe
    /// zweimal zu schicken ergibt denselben Entwurf. `false`, wenn es den
    /// Entwurf nicht mehr gibt.
    fn update_draft(
        &self,
        draft_id: &str,
        content: &DraftContent,
        marker: &str,
    ) -> impl Future<Output = Result<bool, ProviderError>> + Send;

    /// Verschickt einen Entwurf. `false`, wenn es den Entwurf nicht (mehr) gibt.
    fn send_draft(
        &self,
        draft_id: &str,
    ) -> impl Future<Output = Result<bool, ProviderError>> + Send;

    /// Hängt eine kleine Datei (unter `SMALL_ATTACHMENT_LIMIT`) in einem Aufruf
    /// an einen Entwurf. Gibt die ID des Anhangs zurück; `None`, wenn es den
    /// Entwurf nicht mehr gibt.
    fn add_attachment(
        &self,
        draft_id: &str,
        file: FileInfo<'_>,
        content: &[u8],
    ) -> impl Future<Output = Result<Option<String>, ProviderError>> + Send;

    /// Beginnt den Upload einer großen Datei in Teilen und gibt die Adresse
    /// für die Teile zurück; `None`, wenn es den Entwurf nicht mehr gibt.
    fn create_upload_session(
        &self,
        draft_id: &str,
        file: FileInfo<'_>,
        size: u64,
    ) -> impl Future<Output = Result<Option<String>, ProviderError>> + Send;

    /// Schickt den Teil ab `offset` an die Adresse aus `create_upload_session`.
    fn upload_chunk(
        &self,
        upload_url: &str,
        offset: u64,
        total: u64,
        chunk: &[u8],
    ) -> impl Future<Output = Result<UploadProgress, ProviderError>> + Send;

    /// Entfernt einen Anhang von einem Entwurf; fehlt er schon, ist das kein Fehler.
    fn delete_attachment(
        &self,
        draft_id: &str,
        attachment_id: &str,
    ) -> impl Future<Output = Result<(), ProviderError>> + Send;
}

/// Verschickt die Mail über einen Entwurf; siehe oben.
pub async fn send<P: DraftCalls>(
    provider: &P,
    mail: &OutgoingMail<'_>,
) -> Result<(), DeliveryError> {
    if mail.entry.send_attempted {
        return resolve_uncertain_send(provider, mail).await;
    }

    let draft_id = prepare_draft(provider, mail).await?;

    db::set_outbox_send_attempted(mail.db, mail.account_id, &mail.entry.id, true).await?;
    if !provider.send_draft(&draft_id).await? {
        return Err(DeliveryError::DraftVanished);
    }
    Ok(())
}

/// Speichert die Mail als Entwurf, ohne sie zu senden.
pub async fn save<P: DraftCalls>(
    provider: &P,
    mail: &OutgoingMail<'_>,
) -> Result<(), DeliveryError> {
    prepare_draft(provider, mail).await.map(|_| ())
}

/// Legt den Entwurf bei Microsoft an (falls nötig), setzt seinen Inhalt und
/// gleicht die Anhänge ab. Gibt die ID des Entwurfs zurück.
async fn prepare_draft<P: DraftCalls>(
    provider: &P,
    mail: &OutgoingMail<'_>,
) -> Result<String, DeliveryError> {
    let OutgoingMail {
        db,
        account_id,
        entry,
    } = *mail;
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
                        return Err(DeliveryError::DraftVanished);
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
        return Err(DeliveryError::DraftVanished);
    }

    // Bilder im Zitat gehören nicht dazu; die verwaltet Microsoft.
    sync_attachments(provider, mail, &draft_id).await?;
    Ok(draft_id)
}

/// Bringt die Anhänge des Entwurfs beim Anbieter auf den lokalen Stand:
/// entfernte löschen, neue hochladen. Anhänge, die der Anbieter selbst
/// angelegt hat (etwa bei Weiterleitungen), bleiben unberührt.
async fn sync_attachments<P: DraftCalls>(
    provider: &P,
    mail: &OutgoingMail<'_>,
    draft_id: &str,
) -> Result<(), DeliveryError> {
    let OutgoingMail {
        db,
        account_id,
        entry,
    } = *mail;
    let outbox_id = &entry.id;
    let attachments = db::outbox_attachments(db, account_id, outbox_id).await?;
    let wanted = mail.goes_along();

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
        match upload(provider, mail, draft_id, attachment).await? {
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
                return Err(DeliveryError::Provider(ProviderError::Network(
                    texts::provider::upload_without_id().into(),
                )));
            }
        }
    }
    Ok(())
}

/// Ein Anhang am Entwurf mit dem Namen von `attachment`, bei Bildern im Text mit
/// seiner Content-ID, der keinem lokalen Anhang gehört. Fehlt der Entwurf, ist er verschwunden.
async fn unclaimed_match<P: DraftCalls>(
    provider: &P,
    draft_id: &str,
    attachments: &[OutboxAttachment],
    attachment: &OutboxAttachment,
) -> Result<Option<String>, DeliveryError> {
    let Some(remote) = provider.list_attachments(draft_id).await? else {
        return Err(DeliveryError::DraftVanished);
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
async fn upload<P: DraftCalls>(
    provider: &P,
    mail: &OutgoingMail<'_>,
    draft_id: &str,
    attachment: &OutboxAttachment,
) -> Result<Option<String>, DeliveryError> {
    let OutgoingMail {
        db,
        account_id,
        entry,
    } = *mail;
    let outbox_id = &entry.id;
    let size = attachment.size as u64;
    if size < SMALL_ATTACHMENT_LIMIT {
        let content =
            db::attachment_chunk(db, account_id, outbox_id, &attachment.id, 0, size).await?;
        return match provider
            .add_attachment(draft_id, attachment.info(), &content)
            .await?
        {
            Some(id) => Ok(Some(id)),
            None => Err(DeliveryError::DraftVanished),
        };
    }

    let Some(url) = provider
        .create_upload_session(draft_id, attachment.info(), size)
        .await?
    else {
        return Err(DeliveryError::DraftVanished);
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
            return Err(DeliveryError::Provider(ProviderError::InvalidResponse(
                texts::provider::upload_past_end().into(),
            )));
        }
        match provider.upload_chunk(&url, offset, size, &chunk).await? {
            UploadProgress::More { next_offset } if next_offset > offset => offset = next_offset,
            UploadProgress::More { .. } => {
                return Err(DeliveryError::Provider(ProviderError::InvalidResponse(
                    texts::provider::upload_stuck().into(),
                )));
            }
            UploadProgress::Done { attachment_id } => return Ok(attachment_id),
        }
    }
}

/// Neue Mails tragen die Markierung schon beim Anlegen. Ist das Anlegen
/// beim letzten Mal nur ohne Antwort geblieben, wird der Entwurf übernommen
/// statt ein zweiter angelegt. Antworten bekommen die Markierung erst im
/// nächsten Schritt; ein verwaister Entwurf bleibt dort im Entwurfsordner.
async fn create_or_adopt_draft<P: DraftCalls>(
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
async fn resolve_uncertain_send<P: DraftCalls>(
    provider: &P,
    mail: &OutgoingMail<'_>,
) -> Result<(), DeliveryError> {
    let OutgoingMail {
        db,
        account_id,
        entry,
    } = *mail;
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
