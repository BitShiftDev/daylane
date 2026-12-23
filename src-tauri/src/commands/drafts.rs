//! Entwürfe: lokal speichern, wieder öffnen, in Outlook angefangene übernehmen.
//!
//! Ein Entwurf ist eine Mail in der Outbox mit Status `draft`. Gespeichert
//! wird lokal; der Abgleich legt ihn im Hintergrund auch beim Anbieter ab
//! (siehe `sync::outbox`), damit er in Outlook im Web erscheint.

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};

use super::{AppState, CommandError, CommandResult, ErrorKind, MessageSummary, spawn_outbox};
use crate::auth;
use crate::db::{self, DraftSaved, OutboxEntry};
use crate::graph::Provider;
use crate::model::{ComposeKind, DraftContent, Recipient};
use crate::sync::outbox::{SenderChange, as_html, change_sender};
use crate::text;

/// Länge der Vorschau eines Entwurfs in der Liste.
const PREVIEW_CHARS: usize = 160;

/// Ein Entwurf, wie ihn die Oberfläche zum Speichern übergibt.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftInput {
    /// `None` beim ersten Speichern; danach die zurückgegebene ID.
    id: Option<String>,
    kind: ComposeKind,
    source_message_id: Option<String>,
    subject: String,
    #[serde(default)]
    to: Vec<Recipient>,
    #[serde(default)]
    cc: Vec<Recipient>,
    #[serde(default)]
    bcc: Vec<Recipient>,
    /// HTML aus dem Editor, ohne Zitat.
    body_html: String,
}

/// Speichert einen Entwurf lokal und gibt seine ID zurück. Mit `upload_now`
/// geht er sofort an den Anbieter (etwa beim Schließen des Formulars), sonst
/// mit dem nächsten Abruf.
#[tauri::command]
pub async fn save_draft(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
    draft: DraftInput,
    upload_now: bool,
) -> CommandResult<String> {
    let account = state.account(&account_id)?;
    let account_id = account.id();
    let content = DraftContent {
        subject: draft.subject.trim().to_owned(),
        to: draft.to,
        cc: draft.cc,
        bcc: draft.bcc,
        body_html: draft.body_html,
    };
    let mut id = draft.id.unwrap_or_else(auth::pkce::random_token);
    let mut saved = db::save_draft(
        &state.db,
        account_id,
        &id,
        draft.kind,
        draft.source_message_id.as_deref(),
        &content,
    )
    .await?;
    if saved == DraftSaved::NotADraft {
        // Schon unterwegs zum Anbieter: Die Änderung wird ein neuer Entwurf.
        id = auth::pkce::random_token();
        saved = db::save_draft(
            &state.db,
            account_id,
            &id,
            draft.kind,
            draft.source_message_id.as_deref(),
            &content,
        )
        .await?;
    }
    debug_assert_ne!(saved, DraftSaved::NotADraft);
    if upload_now {
        spawn_outbox(app, account);
    }
    Ok(id)
}

/// Ein Entwurf in der Liste des Entwurfsordners.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftItem {
    id: String,
    kind: ComposeKind,
    subject: String,
    to: Vec<Recipient>,
    preview: String,
    updated_at: String,
    /// Entwurf beim Anbieter; dieselbe Mail steht dann auch im Entwurfsordner.
    remote_draft_id: Option<String>,
    has_attachments: bool,
    /// Warum der Anbieter den Entwurf nicht speichern konnte.
    last_error: Option<String>,
}

/// Lokale Entwürfe, zuletzt bearbeitete zuerst.
#[tauri::command]
pub async fn drafts(
    state: State<'_, AppState>,
    account_id: String,
) -> CommandResult<Vec<DraftItem>> {
    let account = state.account(&account_id)?;
    let account_id = account.id();
    let mut items = Vec::new();
    for entry in db::list_drafts(&state.db, account_id).await? {
        let has_attachments = db::outbox_attachments(&state.db, account_id, &entry.id)
            .await?
            .iter()
            .any(|a| !a.removed && a.content_id.is_none());
        items.push(DraftItem {
            preview: text::preview(&text::html_to_text(&entry.content.body_html), PREVIEW_CHARS),
            id: entry.id,
            kind: entry.kind,
            subject: entry.content.subject,
            to: entry.content.to,
            updated_at: entry.updated_at,
            remote_draft_id: entry.remote_draft_id,
            has_attachments,
            last_error: entry.last_error,
        });
    }
    Ok(items)
}

/// Ein angehängte Datei einer ausgehenden Mail.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentItem {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) content_type: String,
    pub(super) size: i64,
    /// Bild im Text, der mit `cid:` darauf verweist; `None` bei gewöhnlichen Anhängen.
    pub(super) content_id: Option<String>,
}

/// Alles, was das Formular zum Weiterbearbeiten eines Entwurfs braucht.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftDetail {
    id: String,
    kind: ComposeKind,
    /// Bezugsmail bei Antworten und Weiterleitungen, falls sie noch lokal liegt.
    source: Option<MessageSummary>,
    source_message_id: Option<String>,
    subject: String,
    to: Vec<Recipient>,
    cc: Vec<Recipient>,
    bcc: Vec<Recipient>,
    /// Eigener Text ohne Zitat.
    body_html: String,
    attachments: Vec<AttachmentItem>,
    /// Der Entwurf beim Anbieter hat Anhänge, die nicht lokal liegen (etwa
    /// in Outlook angehängt); sie gehen beim Senden mit.
    has_remote_attachments: bool,
}

/// Öffnet einen lokalen Entwurf zum Weiterbearbeiten.
#[tauri::command]
pub async fn open_draft(
    state: State<'_, AppState>,
    account_id: String,
    id: String,
) -> CommandResult<DraftDetail> {
    let account = state.account(&account_id)?;
    let account_id = account.id();
    let entry = db::get_outbox(&state.db, account_id, &id)
        .await?
        .filter(|e| e.status == db::OutboxStatus::Draft)
        .ok_or_else(|| CommandError::new(ErrorKind::NotFound, "Den Entwurf gibt es nicht mehr."))?;
    detail(&state, account_id, entry, false).await
}

/// Öffnet einen Entwurf aus dem Entwurfsordner. Liegt er lokal, wird der
/// lokale geöffnet; sonst (etwa in Outlook angefangen) wird er beim Anbieter
/// geholt und als lokaler Entwurf übernommen. Sein Text kommt dabei ganz in
/// den Editor, der nur einfache Formatierungen kennt.
#[tauri::command]
pub async fn adopt_draft(
    state: State<'_, AppState>,
    account_id: String,
    message_id: String,
) -> CommandResult<DraftDetail> {
    let account = state.account(&account_id)?;
    let account_id = account.id();
    if let Some(entry) = db::draft_by_remote_id(&state.db, account_id, &message_id).await? {
        return detail(&state, account_id, entry, false).await;
    }
    if db::is_queued_draft(&state.db, account_id, &message_id).await? {
        return Err(CommandError::new(
            ErrorKind::Invalid,
            "Diese Mail wartet im Postausgang. Über „Bearbeiten“ holst du sie dort zurück.",
        ));
    }
    let not_found = || CommandError::new(ErrorKind::NotFound, "Den Entwurf gibt es nicht mehr.");
    let local = db::get_message(&state.db, account_id, &message_id).await?;
    let Some(remote) = account.graph()?.draft_content(&message_id).await? else {
        db::delete_message(&state.db, account_id, &message_id).await?;
        return Err(not_found());
    };
    if !remote.is_draft {
        return Err(CommandError::new(
            ErrorKind::Invalid,
            "Diese Mail ist schon gesendet und kein Entwurf mehr.",
        ));
    }
    let id = auth::pkce::random_token();
    let content = DraftContent {
        subject: remote.subject.unwrap_or_default(),
        to: remote.to,
        cc: remote.cc,
        bcc: remote.bcc,
        body_html: as_html(&remote.body),
    };
    db::adopt_draft(&state.db, account_id, &id, &message_id, &content).await?;
    let entry = db::get_outbox(&state.db, account_id, &id)
        .await?
        .ok_or_else(not_found)?;
    let has_remote_attachments = local.and_then(|m| m.has_attachments).unwrap_or(false);
    detail(&state, account_id, entry, has_remote_attachments).await
}

/// Sendet einen neuen Entwurf von einem anderen Konto: Er zieht samt Anhängen
/// zu `sender_id` um. Antworten gehören zum Konto ihrer Bezugsmail.
#[tauri::command]
pub async fn change_draft_sender(
    state: State<'_, AppState>,
    account_id: String,
    id: String,
    sender_id: String,
) -> CommandResult<()> {
    let account = state.account(&account_id)?;
    let sender = state.account(&sender_id)?;
    if account.id() == sender.id() {
        return Ok(());
    }
    // Sonst lüde ein Lauf der Outbox den Entwurf noch beim alten Konto hoch.
    let _outbox = account.outbox_lock.lock().await;
    let changed =
        change_sender(&state.db, &account.graph()?, account.id(), &id, sender.id()).await?;
    match changed {
        SenderChange::Changed => Ok(()),
        SenderChange::NotPossible => Err(CommandError::new(
            ErrorKind::NotFound,
            "Den Entwurf gibt es nicht mehr.",
        )),
        SenderChange::FilesAtProvider => Err(CommandError::new(
            ErrorKind::Invalid,
            "Dieser Entwurf hat Anhänge, die nur im Postfach liegen. Lade sie herunter und \
             hänge sie an eine neue Mail an.",
        )),
    }
}

pub(super) async fn detail(
    state: &AppState,
    account_id: &str,
    entry: OutboxEntry,
    has_remote_attachments: bool,
) -> CommandResult<DraftDetail> {
    let source = match &entry.source_message_id {
        Some(source_id) => db::get_message(&state.db, account_id, source_id)
            .await?
            .map(|m| MessageSummary::of(account_id, m)),
        None => None,
    };
    let attachments = db::outbox_attachments(&state.db, account_id, &entry.id)
        .await?
        .into_iter()
        .filter(|a| !a.removed)
        .map(|a| AttachmentItem {
            id: a.id,
            name: a.name,
            content_type: a.content_type,
            size: a.size,
            content_id: a.content_id,
        })
        .collect();
    Ok(DraftDetail {
        id: entry.id,
        kind: entry.kind,
        source,
        source_message_id: entry.source_message_id,
        subject: entry.content.subject,
        to: entry.content.to,
        cc: entry.content.cc,
        bcc: entry.content.bcc,
        body_html: entry.content.body_html,
        attachments,
        has_remote_attachments,
    })
}
