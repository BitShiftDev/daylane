//! Anhänge: an Entwürfe hängen, von empfangenen Mails speichern und öffnen.

use std::collections::HashSet;
use std::io::Write;
use std::path::{Path, PathBuf};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};
use tauri::ipc::{InvokeBody, Request};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_opener::OpenerExt;

use super::{AppState, AttachmentItem, CommandError, CommandResult, ErrorKind};
use crate::accounts::AccountState;
use crate::auth;
use crate::db;
use crate::inline::{embedded_image_type, is_embeddable, referenced_ids};
use crate::model::{AttachmentKind, BodyType, FileInfo, MessageBody, RemoteAttachment};
use crate::provider::{MAX_ATTACHMENT_SIZE, MailProvider};
use crate::sync;
use crate::texts;

/// Angaben zu einer Datei, die vor ihrem Inhalt im Aufruf steht.
#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct AttachmentHeader {
    account_id: String,
    outbox_id: String,
    name: String,
    #[serde(default)]
    content_type: String,
    /// Bild für den Text statt eines gewöhnlichen Anhangs.
    #[serde(default)]
    inline: bool,
}

/// Zerlegt den Inhalt von `add_attachment`: 4 Byte Länge (Little Endian),
/// dann die Angaben als JSON, dann die Datei. So kommen die Bytes ohne
/// Umweg über JSON an, und die Angaben brauchen keine eigenen Header.
fn split_upload(body: &[u8]) -> CommandResult<(AttachmentHeader, &[u8])> {
    let invalid = || CommandError::new(ErrorKind::Invalid, texts::attachments::incomplete());
    let (len, rest) = body.split_first_chunk::<4>().ok_or_else(invalid)?;
    let len = u32::from_le_bytes(*len) as usize;
    if rest.len() < len {
        return Err(invalid());
    }
    let (header, content) = rest.split_at(len);
    let header = serde_json::from_slice(header).map_err(|_| invalid())?;
    Ok((header, content))
}

/// Ein Dateiname ohne Pfadanteile und Steuerzeichen, nicht leer.
pub(super) fn clean_file_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let cleaned: String = base
        .chars()
        .filter(|c| !c.is_control())
        .map(|c| {
            if matches!(c, ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.trim().trim_start_matches('.').trim();
    if trimmed.is_empty() {
        texts::attachments::unnamed().into()
    } else {
        shorten(trimmed, MAX_NAME_BYTES)
    }
}

/// Linux erlaubt 255 Byte je Dateiname, und ein Umlaut braucht zwei. Der Rest
/// bleibt für ein angehängtes `.eml` und eine Nummer wie ` (999)`.
const MAX_NAME_BYTES: usize = 240;

/// Kürzt einen Dateinamen vor seiner Endung auf höchstens `max` Byte.
fn shorten(name: &str, max: usize) -> String {
    if name.len() <= max {
        return name.to_owned();
    }
    // Was nach dem letzten Punkt noch lang ist, ist keine Endung.
    let (stem, ext) = match name.rfind('.') {
        Some(dot) if dot > 0 && name.len() - dot <= 20 => name.split_at(dot),
        _ => (name, ""),
    };
    let end = stem.floor_char_boundary(max - ext.len());
    format!("{}{ext}", stem[..end].trim_end())
}

/// Hängt eine Datei an einen Entwurf. Erwartet den Inhalt roh (siehe
/// `split_upload`); hochgeladen wird im Hintergrund.
#[tauri::command]
pub async fn add_attachment(
    state: State<'_, AppState>,
    request: Request<'_>,
) -> CommandResult<AttachmentItem> {
    let InvokeBody::Raw(body) = request.body() else {
        return Err(CommandError::new(
            ErrorKind::Invalid,
            texts::attachments::empty(),
        ));
    };
    let (header, content) = split_upload(body)?;
    if content.len() as u64 > MAX_ATTACHMENT_SIZE {
        return Err(CommandError::new(
            ErrorKind::Invalid,
            texts::attachments::too_large(&header.name, MAX_ATTACHMENT_SIZE / 1024 / 1024),
        ));
    }
    let account = state.account(&header.account_id)?;
    let account_id = account.id();
    if header.inline && !is_embeddable(&header.content_type, content.len()) {
        return Err(CommandError::new(
            ErrorKind::Invalid,
            texts::attachments::not_an_image(&header.name),
        ));
    }
    let id = auth::pkce::random_token();
    let content_id = header.inline.then(|| format!("{id}@daylane"));
    let name = clean_file_name(&header.name);
    let content_type = if header.content_type.trim().is_empty() {
        "application/octet-stream".to_owned()
    } else {
        header.content_type
    };
    if !db::add_attachment(
        &state.db,
        account_id,
        &header.outbox_id,
        &id,
        FileInfo {
            name: &name,
            content_type: &content_type,
            content_id: content_id.as_deref(),
        },
        content,
    )
    .await?
    {
        return Err(CommandError::new(
            ErrorKind::NotFound,
            texts::mail::draft_gone(),
        ));
    }
    account.turns.changed(&header.outbox_id);
    Ok(AttachmentItem {
        id,
        name,
        content_type,
        size: content.len() as i64,
        content_id,
    })
}

/// Entfernt eine angehängte Datei von einem Entwurf.
#[tauri::command]
pub async fn remove_attachment(
    state: State<'_, AppState>,
    account_id: String,
    outbox_id: String,
    attachment_id: String,
) -> CommandResult<()> {
    let account = state.account(&account_id)?;
    db::remove_attachment(&state.db, account.id(), &outbox_id, &attachment_id).await?;
    account.turns.changed(&outbox_id);
    Ok(())
}

/// Anhänge einer empfangenen Mail, ohne die Bilder, die ihr Text selbst zeigt.
/// Sie werden beim Anbieter abgefragt; offline schlägt das mit `network` fehl.
#[tauri::command]
pub async fn message_attachments(
    state: State<'_, AppState>,
    account_id: String,
    message_id: String,
) -> CommandResult<Vec<RemoteAttachment>> {
    let account = state.account(&account_id)?;
    let (list, referenced) = account.attachments_and_references(&message_id).await?;
    Ok(list
        .into_iter()
        .filter(|a| embedded_image_type(a, &referenced).is_none())
        .collect())
}

/// Ein Bild, auf das der Mailtext mit `cid:` verweist.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InlineImage {
    content_id: String,
    /// `data:`-Adresse mit dem Inhalt.
    url: String,
}

impl InlineImage {
    fn new(content_id: String, media_type: &str, content: &[u8]) -> Self {
        Self {
            content_id,
            url: format!("data:{media_type};base64,{}", STANDARD.encode(content)),
        }
    }
}

/// Bilder, die der Text einer Mail selbst zeigt, etwa das Logo einer Signatur.
/// Sie gehören zur Mail; der Absender erfährt davon nichts. Offline schlägt
/// das mit `network` fehl.
#[tauri::command]
pub async fn message_inline_images(
    state: State<'_, AppState>,
    account_id: String,
    message_id: String,
) -> CommandResult<Vec<InlineImage>> {
    let account = state.account(&account_id)?;
    let (list, referenced) = account.attachments_and_references(&message_id).await?;
    let client = account.client()?;
    let mut images = Vec::new();
    // Nacheinander: Graph lässt je Postfach nur wenige Anfragen zugleich zu.
    for attachment in list {
        let Some(media_type) = embedded_image_type(&attachment, &referenced) else {
            continue;
        };
        if let Some(content) = client
            .attachment_content(&message_id, &attachment.id)
            .await?
        {
            images.push(InlineImage::new(
                attachment.content_id.unwrap_or_default(),
                media_type,
                &content,
            ));
        }
    }
    Ok(images)
}

/// Bilder, die der Text eines Entwurfs zeigt. Die eigenen liegen lokal; bei
/// einem in Outlook angefangenen kommen sie vom Anbieter und fehlen offline.
#[tauri::command]
pub async fn draft_inline_images(
    state: State<'_, AppState>,
    account_id: String,
    id: String,
) -> CommandResult<Vec<InlineImage>> {
    let account = state.account(&account_id)?;
    let account_id = account.id();
    let Some(entry) = db::get_outbox(&state.db, account_id, &id).await? else {
        return Ok(Vec::new());
    };
    let mut missing = referenced_ids(&MessageBody {
        content_type: BodyType::Html,
        content: entry.content.body_html,
    });
    let mut images = Vec::new();
    for attachment in db::outbox_attachments(&state.db, account_id, &id).await? {
        let Some(content_id) = attachment.content_id else {
            continue;
        };
        if attachment.removed || !missing.remove(&content_id.to_ascii_lowercase()) {
            continue;
        }
        let size = attachment.size as u64;
        let content =
            db::attachment_chunk(&state.db, account_id, &id, &attachment.id, 0, size).await?;
        images.push(InlineImage::new(
            content_id,
            &attachment.content_type,
            &content,
        ));
    }
    if let Some(draft_id) = entry.remote_draft_id
        && !missing.is_empty()
    {
        let client = account.client()?;
        let list = client.list_attachments(&draft_id).await.ok().flatten();
        for attachment in list.unwrap_or_default() {
            let Some(media_type) = embedded_image_type(&attachment, &missing) else {
                continue;
            };
            if let Ok(Some(content)) = client.attachment_content(&draft_id, &attachment.id).await {
                let content_id = attachment.content_id.unwrap_or_default();
                images.push(InlineImage::new(content_id, media_type, &content));
            }
        }
    }
    Ok(images)
}

impl AccountState {
    /// Alle Anhänge einer Mail und die Content-IDs, auf die ihr Text verweist.
    async fn attachments_and_references(
        &self,
        message_id: &str,
    ) -> CommandResult<(Vec<RemoteAttachment>, HashSet<String>)> {
        let client = self.client()?;
        let list = client
            .list_attachments(message_id)
            .await?
            .ok_or_else(|| CommandError::new(ErrorKind::NotFound, texts::mail::gone()))?;
        let referenced = if list.iter().any(|a| a.content_id.is_some()) {
            sync::message_body(&self.db, &client, self.id(), message_id)
                .await?
                .map(|body| referenced_ids(&body))
                .unwrap_or_default()
        } else {
            HashSet::new()
        };
        Ok((list, referenced))
    }
}

/// Eine gespeicherte Datei.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedFile {
    path: String,
    name: String,
    /// Die Datei hat eine Endung, die das System gefahrlos öffnen kann.
    can_open: bool,
}

impl SavedFile {
    pub(super) fn at(path: &Path) -> Self {
        Self {
            can_open: can_open(path),
            name: path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            path: path.display().to_string(),
        }
    }
}

/// Speichert einen Anhang im Download-Ordner, ohne Vorhandenes zu überschreiben.
/// Angehängte Mails werden als `.eml` gespeichert.
#[tauri::command]
pub async fn save_attachment(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
    message_id: String,
    attachment: RemoteAttachmentRef,
) -> CommandResult<SavedFile> {
    if attachment.kind == AttachmentKind::Reference {
        return Err(CommandError::new(
            ErrorKind::Invalid,
            texts::attachments::cloud_link(),
        ));
    }
    let account = state.account(&account_id)?;
    let content = account
        .client()?
        .attachment_content(&message_id, &attachment.id)
        .await?
        .ok_or_else(|| CommandError::new(ErrorKind::NotFound, texts::attachments::gone()))?;
    let dir = downloads(&app)?;
    let mut name = clean_file_name(&attachment.name);
    if attachment.kind == AttachmentKind::Item && !name.to_ascii_lowercase().ends_with(".eml") {
        name.push_str(".eml");
    }
    let path = tauri::async_runtime::spawn_blocking(move || write_new(&dir, &name, &content))
        .await
        .map_err(|e| CommandError::new(ErrorKind::Other, e.to_string()))?
        .map_err(|e| {
            CommandError::new(ErrorKind::Other, texts::common::not_saved(&e.to_string()))
        })?;
    Ok(SavedFile::at(&path))
}

/// Welcher Anhang gespeichert werden soll; Name und Art kommen aus der Liste.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteAttachmentRef {
    id: String,
    name: String,
    kind: AttachmentKind,
}

/// Öffnet eine gespeicherte Datei mit dem Standardprogramm oder zeigt sie im
/// Dateimanager. Nur Dateien im Download-Ordner; geöffnet werden nur
/// Endungen aus `OPENABLE_EXTENSIONS`, damit kein Anhang ein Programm startet.
#[tauri::command]
pub fn open_saved_file(app: AppHandle, path: String, reveal: bool) -> CommandResult<()> {
    let dir = downloads(&app)?;
    let path = PathBuf::from(path);
    let inside = path
        .canonicalize()
        .ok()
        .zip(dir.canonicalize().ok())
        .is_some_and(|(file, dir)| file.parent() == Some(dir.as_path()));
    if !inside {
        return Err(CommandError::new(
            ErrorKind::Invalid,
            texts::attachments::only_saved_files(),
        ));
    }
    let result = if reveal {
        app.opener().reveal_item_in_dir(&path)
    } else if can_open(&path) {
        app.opener()
            .open_path(path.display().to_string(), None::<&str>)
    } else {
        return Err(CommandError::new(
            ErrorKind::Invalid,
            texts::attachments::not_openable(),
        ));
    };
    result.map_err(|e| CommandError::new(ErrorKind::Other, e.to_string()))
}

/// Endungen, die das Standardprogramm öffnen darf: Dokumente, Bilder, Text.
/// Ausführbares (Skripte, `.desktop`, AppImages) ist nicht dabei.
const OPENABLE_EXTENSIONS: &[&str] = &[
    "pdf", "png", "jpg", "jpeg", "gif", "webp", "bmp", "tif", "tiff", "heic", "txt", "csv", "md",
    "rtf", "odt", "ods", "odp", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "eml", "ics", "vcf",
    "mp3", "mp4", "m4a", "wav", "ogg", "zip",
];

fn can_open(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| OPENABLE_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

pub(super) fn downloads(app: &AppHandle) -> CommandResult<PathBuf> {
    app.path()
        .download_dir()
        .map_err(|_| CommandError::new(ErrorKind::Other, texts::common::no_downloads_folder()))
}

/// Schreibt in eine neue Datei `name`, bei Bedarf `name (2)`, `name (3)` usw.
pub(super) fn write_new(dir: &Path, name: &str, content: &[u8]) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let (stem, ext) = match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => (stem, Some(ext)),
        _ => (name, None),
    };
    for n in 1..1000 {
        let candidate = match (n, ext) {
            (1, _) => name.to_owned(),
            (n, Some(ext)) => format!("{stem} ({n}).{ext}"),
            (n, None) => format!("{stem} ({n})"),
        };
        let path = dir.join(candidate);
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut file) => {
                file.write_all(content)?;
                return Ok(path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::other(texts::common::too_many_files()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::tests_support::in_english;

    fn upload_body(header: &str, content: &[u8]) -> Vec<u8> {
        let mut body = (header.len() as u32).to_le_bytes().to_vec();
        body.extend_from_slice(header.as_bytes());
        body.extend_from_slice(content);
        body
    }

    #[test]
    fn splits_header_and_content() {
        let body = upload_body(
            r#"{"accountId":"user-1","outboxId":"o-1","name":"Plan.pdf","contentType":"application/pdf"}"#,
            b"%PDF",
        );
        let (header, content) = split_upload(&body).unwrap();
        assert_eq!(
            header,
            AttachmentHeader {
                account_id: "user-1".into(),
                outbox_id: "o-1".into(),
                name: "Plan.pdf".into(),
                content_type: "application/pdf".into(),
                inline: false,
            }
        );
        assert_eq!(content, b"%PDF");
    }

    #[test]
    fn rejects_truncated_upload() {
        assert!(split_upload(&[1, 0]).is_err());
        assert!(split_upload(&upload_body("{", b"")).is_err());
        // Ohne Konto wäre offen, an wessen Entwurf der Anhang geht.
        let nobody = upload_body(r#"{"outboxId":"o","name":"a"}"#, b"");
        assert!(split_upload(&nobody).is_err());
        let mut short = upload_body(r#"{"accountId":"u","outboxId":"o","name":"a"}"#, b"");
        short.truncate(10);
        assert!(split_upload(&short).is_err());
    }

    #[test]
    fn file_names_lose_paths_and_control_characters() {
        assert_eq!(clean_file_name("../../.bashrc"), "bashrc");
        assert_eq!(
            clean_file_name("C:\\Users\\a\\Bericht.docx"),
            "Bericht.docx"
        );
        assert_eq!(clean_file_name("a\u{0}b\nc?.txt"), "abc_.txt");
        assert_eq!(clean_file_name("  "), "Anhang");
        assert_eq!(clean_file_name("..."), "Anhang");
    }

    #[test]
    fn long_file_names_fit_and_keep_their_extension() {
        let long = format!("{}.pdf", "ä".repeat(200));
        let name = clean_file_name(&long);
        assert!(name.len() <= MAX_NAME_BYTES);
        assert!(name.ends_with("ä.pdf"));
        // Ohne echte Endung zählt alles zum Namen.
        let sentence = format!("Bericht. {}", "ü".repeat(200));
        assert!(clean_file_name(&sentence).ends_with('ü'));

        // Auch mit Nummer und `.eml` passt der Name noch auf die Platte.
        let dir = std::env::temp_dir().join(format!("daylane-test-{}", auth::pkce::random_token()));
        let mail = format!("{}.eml", clean_file_name(&"ö".repeat(200)));
        write_new(&dir, &mail, b"1").unwrap();
        let second = write_new(&dir, &mail, b"2").unwrap();
        assert!(second.to_string_lossy().ends_with(" (2).eml"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn writes_without_overwriting() {
        let dir = std::env::temp_dir().join(format!("daylane-test-{}", auth::pkce::random_token()));
        let first = write_new(&dir, "Plan.pdf", b"1").unwrap();
        let second = write_new(&dir, "Plan.pdf", b"2").unwrap();
        let third = write_new(&dir, "README", b"3").unwrap();
        let fourth = write_new(&dir, "README", b"4").unwrap();
        assert_eq!(first.file_name().unwrap(), "Plan.pdf");
        assert_eq!(second.file_name().unwrap(), "Plan (2).pdf");
        assert_eq!(fourth.file_name().unwrap(), "README (2)");
        assert_eq!(std::fs::read(&first).unwrap(), b"1");
        assert_eq!(std::fs::read(&third).unwrap(), b"3");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn opens_only_harmless_file_types() {
        for ok in ["a.PDF", "b.docx", "c.png", "d.eml"] {
            assert!(can_open(Path::new(ok)), "{ok}");
        }
        for bad in [
            "a.sh",
            "b.desktop",
            "c.AppImage",
            "d",
            "e.exe",
            "f.jar",
            "g.py",
        ] {
            assert!(!can_open(Path::new(bad)), "{bad}");
        }
    }

    #[test]
    fn attachments_without_a_name_get_an_english_one() {
        let _english = in_english();
        assert_eq!(clean_file_name("..."), "Attachment");
    }
}
