//! Abgleich der Kontaktordner und ihrer Kontakte.
//!
//! - Die Ordnerliste kommt bei jedem Lauf vollständig, wie bei den Kalendern;
//!   es sind wenige Ordner, und so fällt auch ein gelöschter Ordner auf.
//! - Die Kontakte jedes Ordners werden per `contacts/delta` abgeglichen.
//! - Bei Konflikten gewinnt die letzte Änderung: Solange eine eigene
//!   Änderung an einem Kontakt aussteht (`contact_ops`), überschreibt der
//!   Abgleich ihn nicht, und ein Vollabgleich entfernt keinen neuen Kontakt,
//!   den der Anbieter noch nicht kennt. Danach gilt der Stand des Anbieters.

use std::collections::HashSet;

use sqlx::SqliteConnection;

use super::{SyncError, SyncReport, Target, run, with_retry};
use crate::db::{self, Db};
use crate::model::{Contact, ContactFolder, Page};
use crate::provider::{ContactsProvider, ProviderError};

/// Gleicht die Liste der Kontaktordner ab. Ordner, die der Anbieter nicht
/// mehr nennt, verschwinden samt ihren Kontakten.
pub async fn sync_contact_folders<P: ContactsProvider>(
    db: &Db,
    provider: &P,
    account_id: &str,
) -> Result<SyncReport, SyncError> {
    let folders = with_retry(|| provider.contact_folders()).await?;
    let mut report = SyncReport {
        full: true,
        ..SyncReport::default()
    };
    let mut tx = db::begin_write(db).await?;
    let before = db::list_contact_folders_in(&mut tx, account_id).await?;
    let current: HashSet<&str> = folders.iter().map(|f| f.id.as_str()).collect();
    for (position, folder) in folders.iter().enumerate() {
        if before.iter().find(|f| f.id == folder.id) != Some(folder) {
            report.upserted += 1;
        }
        db::upsert_contact_folder(&mut tx, account_id, folder, position as i64).await?;
    }
    for stale in before.iter().filter(|f| !current.contains(f.id.as_str())) {
        db::delete_contact_folder(&mut tx, account_id, &stale.id).await?;
        report.removed += 1;
    }
    tx.commit().await?;
    Ok(report)
}

/// Gleicht die Kontakte eines Ordners per Delta ab.
pub async fn sync_contacts<P: ContactsProvider>(
    db: &Db,
    provider: &P,
    account_id: &str,
    folder: &ContactFolder,
) -> Result<SyncReport, SyncError> {
    run(
        db,
        &Contacts {
            provider,
            account_id,
            folder_id: &folder.id,
        },
    )
    .await
}

struct Contacts<'a, P> {
    provider: &'a P,
    account_id: &'a str,
    folder_id: &'a str,
}

impl<P: ContactsProvider> Target for Contacts<'_, P> {
    type Item = Contact;

    fn account_id(&self) -> &str {
        self.account_id
    }
    fn resource(&self) -> String {
        db::contacts_resource(self.folder_id)
    }
    fn id(item: &Contact) -> &str {
        &item.id
    }
    async fn fetch(&self, cursor: Option<&str>) -> Result<Page<Contact>, ProviderError> {
        self.provider.contacts_delta(self.folder_id, cursor).await
    }
    async fn upsert(&self, conn: &mut SqliteConnection, item: &Contact) -> sqlx::Result<()> {
        if db::has_pending_op(conn, self.account_id, &item.id).await? {
            return Ok(());
        }
        db::upsert_contact(conn, self.account_id, item).await
    }
    async fn remove(&self, conn: &mut SqliteConnection, id: &str) -> sqlx::Result<()> {
        db::delete_contact_in_folder(conn, self.account_id, self.folder_id, id).await
    }
    /// Ohne Kontakte mit ausstehenden Änderungen: Neue kennt der Anbieter
    /// noch nicht, und die übrigen klärt die Änderung selbst.
    async fn known_ids(&self, conn: &mut SqliteConnection) -> sqlx::Result<HashSet<String>> {
        let pending = db::pending_targets(conn, self.account_id).await?;
        let ids = db::contact_ids_in_folder(conn, self.account_id, self.folder_id).await?;
        Ok(ids.difference(&pending).cloned().collect())
    }
}
