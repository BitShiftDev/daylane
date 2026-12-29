//! Eigene Änderungen an Mailordnern: anlegen, umbenennen, löschen.
//!
//! Anders als Mail-Aktionen gehen sie direkt an den Anbieter und warten nicht
//! in der Outbox. Einen Ordner ändert man selten, und ob ein Name frei ist,
//! weiß nur der Anbieter. Lokal steht das Ergebnis erst, wenn er zugestimmt hat.
//!
//! Löschen heißt zuerst: nach „Gelöschte Elemente“ verschieben. Die ID bleibt
//! dabei gleich, deshalb findet eine Regel ihren Zielordner nach
//! „Rückgängig“ wieder. Solange er dort liegt, hält sie an (`rules::Targets`).

use std::collections::HashSet;

use serde::Serialize;

use crate::db::{self, Db, FolderEntry};
use crate::model::{MailFolder, MailOp, PendingChange};
use crate::provider::{MailProvider, ProviderError};
use crate::sync::{self, SyncError};
use crate::texts;

/// Rolle des Ordners für Gelöschtes.
pub const TRASH: &str = "deleteditems";
/// Oberste Ebene des Postfachs, als Ziel beim Verschieben.
const ROOT: &str = "msgfolderroot";
const MAX_NAME_LENGTH: usize = 255;
/// Höchste Zahl, die ein Ordner im Papierkorb bekommt, wenn sein Name dort vergeben ist.
const MAX_NAME_SUFFIX: u32 = 9;

#[derive(Debug, thiserror::Error)]
pub enum FolderError {
    #[error("{0}")]
    Invalid(String),
    #[error("{}", texts::folders::gone())]
    Missing,
    #[error(transparent)]
    Provider(ProviderError),
    #[error(transparent)]
    Db(#[from] sqlx::Error),
}

impl From<ProviderError> for FolderError {
    fn from(e: ProviderError) -> Self {
        match &e {
            ProviderError::Conflict(_) => name_taken(),
            ProviderError::Forbidden(_) => invalid(texts::folders::not_allowed()),
            _ => Self::Provider(e),
        }
    }
}

impl From<SyncError> for FolderError {
    fn from(e: SyncError) -> Self {
        match e {
            SyncError::Provider(e) => e.into(),
            SyncError::Db(e) => e.into(),
        }
    }
}

fn invalid(message: impl Into<String>) -> FolderError {
    FolderError::Invalid(message.into())
}

fn name_taken() -> FolderError {
    invalid(texts::folders::name_taken())
}

fn is_conflict(e: &ProviderError) -> bool {
    matches!(e, ProviderError::Conflict(_))
}

/// Woher ein gelöschter Ordner kam, für „Rückgängig“.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Trashed {
    /// Name vor dem Löschen; im Papierkorb kann der Ordner anders heißen.
    pub name: String,
    /// Ordner, unter dem er lag; `None` auf oberster Ebene.
    pub parent_id: Option<String>,
}

/// Die Ordner eines Kontos, wie sie lokal bekannt sind.
struct Folders {
    entries: Vec<FolderEntry>,
    trashed: HashSet<String>,
}

impl Folders {
    async fn load(db: &Db, account_id: &str) -> sqlx::Result<Self> {
        let entries = db::list_folder_entries(db, account_id).await?;
        let trashed = db::trashed_folders(&entries);
        Ok(Self { entries, trashed })
    }

    fn find(&self, id: &str) -> Result<&FolderEntry, FolderError> {
        self.entries
            .iter()
            .find(|e| e.folder.id == id)
            .ok_or(FolderError::Missing)
    }

    /// Der Ordner darüber; `None` auf oberster Ebene, denn die Wurzel des
    /// Postfachs steht nicht in der Ordnerliste.
    fn parent_of(&self, folder: &MailFolder) -> Option<&str> {
        let parent = folder.parent_id.as_deref()?;
        self.find(parent).ok().map(|e| e.folder.id.as_str())
    }

    fn trash(&self) -> Option<&FolderEntry> {
        self.entries
            .iter()
            .find(|e| e.well_known_name.as_deref() == Some(TRASH))
    }

    fn trash_id(&self) -> Result<&str, FolderError> {
        self.trash()
            .map(|e| e.folder.id.as_str())
            .ok_or_else(|| invalid(texts::folders::trash_not_synced(self.trash_name())))
    }

    /// Wie der Ordner für Gelöschtes in der Ordnerliste heißt.
    fn trash_name(&self) -> &str {
        self.trash()
            .and_then(FolderEntry::shown_name)
            .unwrap_or_else(|| texts::folders::deleted_items())
    }

    /// Vergeben ist auch der Name, unter dem die Oberfläche einen Standardordner zeigt;
    /// sonst stünden dort zwei gleiche.
    fn name_is_taken(&self, parent_id: Option<&str>, name: &str, except: Option<&str>) -> bool {
        let name = name.to_lowercase();
        self.entries.iter().any(|e| {
            Some(e.folder.id.as_str()) != except
                && self.parent_of(&e.folder) == parent_id
                && [e.folder.display_name.as_deref(), e.shown_name()]
                    .into_iter()
                    .flatten()
                    .any(|n| n.to_lowercase() == name)
        })
    }

    /// Ein eigener Ordner. Posteingang, Archiv und die übrigen Standardordner
    /// ändert Daylane nicht, auch nicht als Unterordner eines gelöschten.
    fn own(&self, id: &str) -> Result<&FolderEntry, FolderError> {
        let entry = self.find(id)?;
        if entry.well_known_name.is_some() {
            return Err(invalid(texts::folders::standard()));
        }
        Ok(entry)
    }

    fn check_removable(&self, id: &str) -> Result<HashSet<String>, FolderError> {
        self.own(id)?;
        let below = db::folders_below(&self.entries, id);
        let holds_standard_folder = self
            .entries
            .iter()
            .any(|e| e.well_known_name.is_some() && below.contains(&e.folder.id));
        if holds_standard_folder {
            return Err(invalid(texts::folders::holds_standard()));
        }
        Ok(below)
    }
}

/// Der Name ohne Leerzeichen am Rand, falls er sich verwenden lässt.
fn clean_name(name: &str) -> Result<&str, FolderError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(invalid(texts::folders::no_name()));
    }
    if name.chars().count() > MAX_NAME_LENGTH {
        return Err(invalid(texts::folders::name_too_long()));
    }
    if name.chars().any(char::is_control) {
        return Err(invalid(texts::folders::name_invalid()));
    }
    Ok(name)
}

async fn save(db: &Db, account_id: &str, folder: &MailFolder) -> sqlx::Result<()> {
    let mut conn = db.acquire().await?;
    db::upsert_folder(&mut conn, account_id, folder).await
}

/// Legt den Ordner für Gelöschtes an, wenn er auch nach einem Abgleich noch fehlt.
pub async fn create_trash<P: MailProvider>(
    db: &Db,
    provider: &P,
    account_id: &str,
) -> Result<(), FolderError> {
    sync::sync_mail_folders(db, provider, account_id).await?;
    sync::sync_folder_roles(db, provider, account_id).await?;
    if Folders::load(db, account_id).await?.trash().is_none() {
        // An seinem Namen erkennt Daylane ihn wieder.
        create(
            db,
            provider,
            account_id,
            None,
            texts::folders::deleted_items(),
        )
        .await?;
        sync::sync_folder_roles(db, provider, account_id).await?;
    }
    Ok(())
}

/// Legt einen Ordner an, unter `parent_id` oder auf oberster Ebene.
pub async fn create<P: MailProvider>(
    db: &Db,
    provider: &P,
    account_id: &str,
    parent_id: Option<&str>,
    name: &str,
) -> Result<MailFolder, FolderError> {
    let name = clean_name(name)?;
    let folders = Folders::load(db, account_id).await?;
    if let Some(parent_id) = parent_id {
        let parent = folders.find(parent_id)?;
        if parent.well_known_name.as_deref() == Some(TRASH) || folders.trashed.contains(parent_id) {
            return Err(invalid(texts::folders::no_folders_in_trash(
                folders.trash_name(),
            )));
        }
    }
    if folders.name_is_taken(parent_id, name, None) {
        return Err(name_taken());
    }
    let folder = provider
        .create_mail_folder(parent_id, name)
        .await?
        .ok_or(FolderError::Missing)?;
    save(db, account_id, &folder).await?;
    Ok(folder)
}

/// Benennt einen eigenen Ordner um. Regeln merken sich die ID und laufen weiter.
pub async fn rename<P: MailProvider>(
    db: &Db,
    provider: &P,
    account_id: &str,
    folder_id: &str,
    name: &str,
) -> Result<(), FolderError> {
    let name = clean_name(name)?;
    let folders = Folders::load(db, account_id).await?;
    let folder = &folders.own(folder_id)?.folder;
    if folder.display_name.as_deref() == Some(name) {
        return Ok(());
    }
    if folders.name_is_taken(folders.parent_of(folder), name, Some(folder_id)) {
        return Err(name_taken());
    }
    let renamed = provider
        .rename_mail_folder(folder_id, name)
        .await?
        .ok_or(FolderError::Missing)?;
    save(db, account_id, &renamed).await?;
    Ok(())
}

/// Verschiebt einen eigenen Ordner samt Inhalt nach „Gelöschte Elemente“.
/// Ist der Name dort vergeben, bekommt er eine Zahl dahinter.
pub async fn trash<P: MailProvider>(
    db: &Db,
    provider: &P,
    account_id: &str,
    folder_id: &str,
) -> Result<Trashed, FolderError> {
    let folders = Folders::load(db, account_id).await?;
    folders.check_removable(folder_id)?;
    if folders.trashed.contains(folder_id) {
        return Err(invalid(texts::folders::already_in_trash(
            folders.trash_name(),
        )));
    }
    let trash_id = folders.trash_id()?;
    let folder = &folders.find(folder_id)?.folder;
    let origin = Trashed {
        name: folder.display_name.clone().unwrap_or_default(),
        parent_id: folders.parent_of(folder).map(str::to_owned),
    };

    let mut suffix = 1;
    let moved = loop {
        match provider.move_mail_folder(folder_id, trash_id).await {
            Err(e) if is_conflict(&e) && suffix < MAX_NAME_SUFFIX => {}
            other => break other,
        }
        // Umbenennen geht nur vor dem Verschieben; auch dieser Name kann vergeben sein.
        let renamed = loop {
            suffix += 1;
            let name = format!("{} ({suffix})", origin.name);
            match provider.rename_mail_folder(folder_id, &name).await {
                Err(e) if is_conflict(&e) && suffix < MAX_NAME_SUFFIX => {}
                other => break other,
            }
        };
        match renamed {
            Ok(Some(_)) => {}
            other => break other,
        }
    };
    if !matches!(moved, Ok(Some(_))) && suffix > 1 {
        // Der Ordner bleibt, wo er war, dann auch unter seinem Namen. Klappt
        // das nicht, zeigt der nächste Abgleich den neuen.
        let _ = provider.rename_mail_folder(folder_id, &origin.name).await;
    }
    let moved = moved?.ok_or(FolderError::Missing)?;
    save(db, account_id, &moved).await?;
    Ok(origin)
}

/// Holt einen Ordner aus „Gelöschte Elemente“ zurück, unter `parent_id` oder
/// auf die oberste Ebene. Dorthin kommt er auch, wenn es den Ordner darüber
/// nicht mehr gibt. Seinen alten Namen bekommt er wieder, solange der frei ist.
pub async fn restore<P: MailProvider>(
    db: &Db,
    provider: &P,
    account_id: &str,
    folder_id: &str,
    parent_id: Option<&str>,
    name: &str,
) -> Result<(), FolderError> {
    let name = clean_name(name)?;
    let folders = Folders::load(db, account_id).await?;
    folders.own(folder_id)?;
    if !folders.trashed.contains(folder_id) {
        return Err(invalid(texts::folders::not_in_trash(folders.trash_name())));
    }
    let parent = parent_id.filter(|id| folders.find(id).is_ok() && !folders.trashed.contains(*id));
    let mut moved = provider
        .move_mail_folder(folder_id, parent.unwrap_or(ROOT))
        .await?;
    if moved.is_none() && parent.is_some() {
        moved = provider.move_mail_folder(folder_id, ROOT).await?;
    }
    let moved = moved.ok_or(FolderError::Missing)?;
    save(db, account_id, &moved).await?;
    if moved.display_name.as_deref() != Some(name) {
        // Klappt das nicht, ist er trotzdem zurück, nur noch mit der Zahl vom Papierkorb.
        if let Ok(Some(renamed)) = provider.rename_mail_folder(folder_id, name).await {
            save(db, account_id, &renamed).await?;
        }
    }
    Ok(())
}

/// Löscht einen Ordner aus „Gelöschte Elemente“ samt Inhalt endgültig.
///
/// Wartet noch eine verschobene Mail auf den Anbieter, geschieht nichts: Sie
/// könnte dort noch in diesem Ordner liegen und ginge mit ihm verloren.
pub async fn delete_forever<P: MailProvider>(
    db: &Db,
    provider: &P,
    account_id: &str,
    folder_id: &str,
) -> Result<(), FolderError> {
    let folders = Folders::load(db, account_id).await?;
    let mut doomed = folders.check_removable(folder_id)?;
    if !folders.trashed.contains(folder_id) {
        return Err(invalid(texts::folders::deleted_only_from_trash(
            folders.trash_name(),
        )));
    }
    let moves_waiting = db::list_pending_ops(db, account_id)
        .await?
        .iter()
        .any(|op| matches!(op.op, PendingChange::Mail(MailOp::Move { .. })));
    if moves_waiting {
        return Err(invalid(texts::folders::moves_waiting()));
    }
    provider.delete_mail_folder(folder_id).await?;
    doomed.insert(folder_id.to_owned());
    let mut tx = db::begin_write(db).await?;
    for id in &doomed {
        db::delete_folder(&mut tx, account_id, id).await?;
    }
    tx.commit().await?;
    Ok(())
}
