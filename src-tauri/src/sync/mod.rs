//! Sync-Engine: Delta-Abfragen, Outbox mit Wiederholung, Umgang mit ungültigem Stand und Drosselung.
//!
//! Regeln (aus dem Projektplan):
//! - Den Delta-Link je Bestand speichern und unverändert wiederverwenden.
//! - Bei ungültigem Abgleichstand (`ProviderError::Reset`) den Bestand neu laden.
//! - Änderungen doppelt verarbeiten können: jede Seite wird als Upsert geschrieben.
//! - Bei Drosselung die Wartezeit des Servers einhalten.
//!
//! Jede Seite wird in einer eigenen Transaktion geschrieben, der Delta-Link erst
//! mit der letzten Seite. Bricht ein Lauf ab, beginnt der nächste beim zuletzt
//! gespeicherten Delta-Link und verarbeitet manche Änderungen ein zweites Mal.
//!
//! Dauert der erste Abgleich lange, liefert ein Anbieter ihn in Abschnitten
//! (`Next::Later`): Jeder ist ein eigener Lauf, dazwischen kann anderes geschehen.
//!
//! Meldet ein Anbieter Änderungen an Mails nicht je Ordner, sondern für das ganze Postfach,
//! übernimmt er sie vorher in einem eigenen Schritt (`follow_changes`).
//!
//! Kontakte gleichen sich je Ordner per Delta ab (`contacts`).
//!
//! Neue Mails im Posteingang sortieren danach die Regeln (`rules`).
//!
//! Eigene Mails laufen über die Outbox (`outbox`), andere eigene Änderungen
//! (Termine, Mail-Aktionen und Kontakte) über die allgemeine Outbox (`pending_op`).
//! Nur Änderungen an Ordnern (`folder_ops`) gehen direkt an den Anbieter.

pub mod calendar;
#[cfg(test)]
mod calendar_tests;
pub mod contact_ops;
#[cfg(test)]
mod contact_ops_tests;
pub mod contacts;
#[cfg(test)]
mod contacts_tests;
pub mod folder_ops;
#[cfg(test)]
mod folder_ops_tests;
pub mod mail_ops;
#[cfg(test)]
mod mail_ops_tests;
pub mod mail_plan;
#[cfg(test)]
mod mail_plan_tests;
pub mod outbox;
#[cfg(test)]
mod outbox_tests;
pub mod pending;
#[cfg(test)]
mod pending_tests;
pub mod rule_habits;
pub mod rules;
#[cfg(test)]
mod rules_tests;
#[cfg(test)]
mod tests;

pub use calendar::{months_around, sync_calendar_list, sync_events, window_around};
pub use contacts::{sync_contact_folders, sync_contacts};
#[cfg(test)]
pub use outbox::process_outbox;
pub use outbox::{OutboxReport, send_mails, upload_drafts};
pub use pending::{PendingReport, process_pending_ops};

use std::collections::HashSet;
use std::future::Future;

use sqlx::SqliteConnection;

use crate::db::{self, Db};
#[cfg(test)]
use crate::graph::drafts::DraftCalls;
use crate::model::{Change, MailFolder, MailboxChanges, Message, MessageBody, Next, Page};
use crate::provider::{MailProvider, ProviderError};

/// Wie oft eine gedrosselte Anfrage höchstens wiederholt wird.
const MAX_THROTTLE_RETRIES: u32 = 5;

#[derive(Debug, thiserror::Error)]
pub enum SyncError {
    #[error(transparent)]
    Provider(#[from] ProviderError),
    #[error(transparent)]
    Db(#[from] sqlx::Error),
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct SyncReport {
    /// Angelegte oder geänderte Einträge.
    pub upserted: usize,
    /// Entfernte Einträge, auch die beim Neuabgleich aussortierten.
    pub removed: usize,
    /// Der Lauf hat den Bestand vollständig geladen (erster Lauf oder Neuabgleich).
    pub full: bool,
    /// Ältere Einträge fehlen noch; ein weiterer Lauf holt sie nach.
    pub partial: bool,
}

/// Gleicht die Ordnerliste ab.
pub async fn sync_mail_folders<P: MailProvider>(
    db: &Db,
    provider: &P,
    account_id: &str,
) -> Result<SyncReport, SyncError> {
    run(
        db,
        &Folders {
            provider,
            account_id,
        },
    )
    .await
}

/// Übernimmt, was sich am ganzen Postfach geändert hat, siehe
/// [`MailProvider::follow_changes`].
pub async fn follow_changes<P: MailProvider>(provider: &P) -> Result<MailboxChanges, SyncError> {
    Ok(with_retry(|| provider.follow_changes()).await?)
}

/// Gleicht die Mails eines Ordners ab.
pub async fn sync_messages<P: MailProvider>(
    db: &Db,
    provider: &P,
    account_id: &str,
    folder_id: &str,
) -> Result<SyncReport, SyncError> {
    Ok(
        sync_messages_tracking_new(db, provider, account_id, folder_id)
            .await?
            .0,
    )
}

/// Wie `sync_messages`, liefert dazu die IDs der Mails, die dieser Lauf neu
/// angelegt hat, in der Reihenfolge des Anbieters. Ein Vollabgleich (erster
/// Lauf oder Neuabgleich) liefert keine: Dann ist alles „neu“, aber nichts
/// davon eine neue Mail. Nachgeholte ältere Mails zählen auch später nicht dazu. Bricht der
/// Lauf ab, gehen die IDs der schon gespeicherten Seiten verloren; der nächste Lauf kennt die
/// Mails dann.
pub async fn sync_messages_tracking_new<P: MailProvider>(
    db: &Db,
    provider: &P,
    account_id: &str,
    folder_id: &str,
) -> Result<(SyncReport, Vec<String>), SyncError> {
    let target = Messages {
        provider,
        account_id,
        folder_id,
        inserted: std::sync::Mutex::new(Vec::new()),
    };
    let report = run(db, &target).await?;
    let inserted = if report.full {
        Vec::new()
    } else {
        target
            .inserted
            .into_inner()
            .expect("Sperre nicht vergiftet")
    };
    Ok((report, inserted))
}

/// Standardordner, deren Rolle die Oberfläche kennt (Symbol, Reihenfolge).
pub const WELL_KNOWN_FOLDERS: &[&str] = &[
    "inbox",
    "drafts",
    "sentitems",
    "outbox",
    "archive",
    "junkemail",
    "deleteditems",
];

/// Ordnet den Standardordnern ihre Rolle zu. Graph liefert sie nicht im
/// Ordnerabgleich, deshalb wird jede Rolle einzeln erfragt. Gibt es einen
/// Standardordner nicht (z. B. kein Archiv), verliert er seine Rolle.
pub async fn sync_folder_roles<P: MailProvider>(
    db: &Db,
    provider: &P,
    account_id: &str,
) -> Result<(), SyncError> {
    for &name in WELL_KNOWN_FOLDERS {
        let id = fetch_role_with_retry(provider, name).await?;
        // Eine Rolle für einen noch nicht abgeglichenen Ordner wird verworfen;
        // der nächste Ordnerabgleich holt das nach.
        let assigned = match &id {
            Some(id) => db::set_well_known_folder(db, account_id, name, id).await?,
            None => false,
        };
        if !assigned {
            db::clear_well_known_folder(db, account_id, name).await?;
        }
    }
    Ok(())
}

async fn fetch_role_with_retry<P: MailProvider>(
    provider: &P,
    name: &str,
) -> Result<Option<String>, ProviderError> {
    with_retry(|| provider.well_known_folder_id(name)).await
}

/// Text einer Mail: aus der Datenbank, sonst vom Anbieter geholt und
/// gespeichert. `None`, wenn es die Mail nicht mehr gibt; dann wird sie auch
/// lokal entfernt.
pub async fn message_body<P: MailProvider>(
    db: &Db,
    provider: &P,
    account_id: &str,
    message_id: &str,
) -> Result<Option<MessageBody>, SyncError> {
    if let Some(body) = db::message_body(db, account_id, message_id).await? {
        return Ok(Some(body));
    }
    match with_retry(|| provider.message_body(message_id)).await? {
        Some(body) => {
            db::store_message_body(db, account_id, message_id, &body).await?;
            Ok(Some(body))
        }
        None => {
            db::delete_message(db, account_id, message_id).await?;
            Ok(None)
        }
    }
}

/// Welche Texte [`prefetch_bodies`] lädt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    /// Nur die der neuesten `limit` Mails.
    Newest,
    /// Je Lauf die nächsten `limit`, bis keiner mehr fehlt.
    All,
}

/// Lädt Texte eines Ordners vorab, damit sie auch offline lesbar und zu finden sind, die der
/// neuesten Mails zuerst. Gibt die Zahl der neu gespeicherten zurück.
///
/// Eine Mail, die sich nicht lesen lässt, kommt nach `unreadable`, und kein weiterer Lauf
/// fragt noch einmal nach ihr. Scheitert der Anbieter aus einem anderen Grund an einer
/// einzelnen Mail, endet der Lauf, und der nächste lässt sie ebenfalls aus. Sonst hielte sie
/// alle älteren auf. Trifft der Fehler alles, macht der nächste Lauf dort weiter.
pub async fn prefetch_bodies<P: MailProvider>(
    db: &Db,
    provider: &P,
    account_id: &str,
    folder_id: &str,
    limit: i64,
    reach: Reach,
    unreadable: &mut HashSet<String>,
) -> Result<usize, SyncError> {
    let only_newest = reach == Reach::Newest;
    let missing =
        db::messages_without_body(db, account_id, folder_id, limit, only_newest, unreadable);
    let mut stored = 0;
    for id in missing.await? {
        provider.ready_to_prefetch().await;
        match message_body(db, provider, account_id, &id).await {
            Ok(body) => stored += usize::from(body.is_some()),
            Err(SyncError::Provider(ProviderError::InvalidResponse(_))) => {
                unreadable.insert(id);
            }
            Err(e) => {
                if matches!(&e, SyncError::Provider(e) if !rules::is_outage(e)) {
                    unreadable.insert(id);
                }
                return Err(e);
            }
        }
    }
    Ok(stored)
}

/// Ein abzugleichender Bestand: woher die Seiten kommen und wie sie gespeichert werden.
trait Target {
    type Item;

    /// Der Bestand kennt Delta-Abfragen. Ohne wird jeder Lauf vollständig
    /// geladen und kein Delta-Link gespeichert.
    const INCREMENTAL: bool = true;

    /// Was ein Vollabgleich nicht liefert, gibt es nicht mehr.
    fn lists_everything(&self) -> bool {
        true
    }
    fn account_id(&self) -> &str;
    fn resource(&self) -> String;
    fn id(item: &Self::Item) -> &str;
    async fn fetch(&self, cursor: Option<&str>) -> Result<Page<Self::Item>, ProviderError>;
    async fn upsert(&self, conn: &mut SqliteConnection, item: &Self::Item) -> sqlx::Result<()>;
    /// Speichert einen nachgeholten Eintrag (`Change::Older`).
    async fn add_older(&self, conn: &mut SqliteConnection, item: &Self::Item) -> sqlx::Result<()> {
        self.upsert(conn, item).await
    }
    async fn remove(&self, conn: &mut SqliteConnection, id: &str) -> sqlx::Result<()>;
    async fn known_ids(&self, conn: &mut SqliteConnection) -> sqlx::Result<HashSet<String>>;
}

struct Folders<'a, P> {
    provider: &'a P,
    account_id: &'a str,
}

impl<P: MailProvider> Target for Folders<'_, P> {
    type Item = MailFolder;

    fn account_id(&self) -> &str {
        self.account_id
    }
    fn resource(&self) -> String {
        db::MAIL_FOLDERS_RESOURCE.to_owned()
    }
    fn id(item: &MailFolder) -> &str {
        &item.id
    }
    async fn fetch(&self, cursor: Option<&str>) -> Result<Page<MailFolder>, ProviderError> {
        self.provider.mail_folders_delta(cursor).await
    }
    async fn upsert(&self, conn: &mut SqliteConnection, item: &MailFolder) -> sqlx::Result<()> {
        db::upsert_folder(conn, self.account_id, item).await
    }
    async fn remove(&self, conn: &mut SqliteConnection, id: &str) -> sqlx::Result<()> {
        db::delete_folder(conn, self.account_id, id).await
    }
    async fn known_ids(&self, conn: &mut SqliteConnection) -> sqlx::Result<HashSet<String>> {
        db::folder_ids(conn, self.account_id).await
    }
}

struct Messages<'a, P> {
    provider: &'a P,
    account_id: &'a str,
    folder_id: &'a str,
    /// Mails, die es lokal vorher nicht gab.
    inserted: std::sync::Mutex<Vec<String>>,
}

impl<P: MailProvider> Target for Messages<'_, P> {
    type Item = Message;

    fn lists_everything(&self) -> bool {
        self.provider.lists_every_message()
    }
    fn account_id(&self) -> &str {
        self.account_id
    }
    fn resource(&self) -> String {
        db::messages_resource(self.folder_id)
    }
    fn id(item: &Message) -> &str {
        &item.id
    }
    async fn fetch(&self, cursor: Option<&str>) -> Result<Page<Message>, ProviderError> {
        self.provider.messages_delta(self.folder_id, cursor).await
    }
    /// Eigene Änderungen, die noch ausstehen, überschreibt der Abgleich nicht.
    async fn upsert(&self, conn: &mut SqliteConnection, item: &Message) -> sqlx::Result<()> {
        let known = db::message_exists(conn, self.account_id, &item.id).await?;
        db::upsert_synced_message(conn, self.account_id, item).await?;
        if !known {
            db::mark_for_rules(conn, self.account_id, &item.id).await?;
            self.inserted
                .lock()
                .expect("Sperre nicht vergiftet")
                .push(item.id.clone());
        }
        Ok(())
    }
    async fn add_older(&self, conn: &mut SqliteConnection, item: &Message) -> sqlx::Result<()> {
        let known = db::message_exists(conn, self.account_id, &item.id).await?;
        db::upsert_synced_message(conn, self.account_id, item).await?;
        if !known && db::mark_missed_for_rules(conn, self.account_id, &item.id).await? {
            // Ohne Vermerk kommt sie nicht noch einmal vor die Regeln, falls auch die
            // Änderungen am Postfach sie gleich nennen.
            db::forget_missing_mail(conn, self.account_id, &item.id).await?;
        }
        Ok(())
    }
    async fn remove(&self, conn: &mut SqliteConnection, id: &str) -> sqlx::Result<()> {
        db::delete_synced_message_in_folder(conn, self.account_id, self.folder_id, id).await
    }
    async fn known_ids(&self, conn: &mut SqliteConnection) -> sqlx::Result<HashSet<String>> {
        db::message_ids_in_folder(conn, self.account_id, self.folder_id).await
    }
}

async fn run<T: Target>(db: &Db, target: &T) -> Result<SyncReport, SyncError> {
    if !T::INCREMENTAL {
        return pull(db, target, None).await;
    }
    let resource = target.resource();
    // Leer ist er bei Google-Konten aus der Zeit, als ihr Postfach noch leer blieb.
    let known = db::delta_link(db, target.account_id(), &resource).await?;
    let Some(delta_link) = known.filter(|link| !link.is_empty()) else {
        return pull(db, target, None).await;
    };

    match pull(db, target, Some(delta_link)).await {
        Err(SyncError::Provider(ProviderError::Reset)) => {
            db::clear_delta_link(db, target.account_id(), &resource).await?;
            pull(db, target, None).await
        }
        result => result,
    }
}

/// Holt alle Seiten eines Laufs. Ohne Startcursor ist es ein Vollabgleich:
/// Danach wird alles entfernt, was schon vorher lokal lag, aber nicht mehr geliefert
/// wurde, sofern der Anbieter alles liefert. Was während des Laufs dazukam, etwa eine
/// hierher verschobene Mail, kann darin fehlen; ob es sie noch gibt, zeigt der nächste Lauf.
async fn pull<T: Target>(
    db: &Db,
    target: &T,
    start: Option<String>,
) -> Result<SyncReport, SyncError> {
    let full = start.is_none();
    let mut report = SyncReport {
        full,
        ..SyncReport::default()
    };
    let known = if full {
        target.known_ids(&mut *db.acquire().await?).await?
    } else {
        HashSet::new()
    };
    let mut seen = HashSet::new();
    let mut cursor = start;

    loop {
        let page = fetch_with_retry(target, cursor.as_deref()).await?;
        let mut tx = db::begin_write(db).await?;

        for change in &page.changes {
            match change {
                Change::Upsert(item) => {
                    target.upsert(&mut tx, item).await?;
                    if full {
                        seen.insert(T::id(item).to_owned());
                    }
                    report.upserted += 1;
                }
                Change::Older(item) => {
                    target.add_older(&mut tx, item).await?;
                    if full {
                        seen.insert(T::id(item).to_owned());
                    }
                    report.upserted += 1;
                }
                Change::Removed { id } => {
                    target.remove(&mut tx, id).await?;
                    seen.remove(id);
                    report.removed += 1;
                }
            }
        }

        match page.next {
            Next::More(next) => {
                tx.commit().await?;
                cursor = Some(next);
            }
            Next::Later(delta_link) => {
                let (account_id, resource) = (target.account_id(), target.resource());
                db::set_partial_delta_link(&mut tx, account_id, &resource, &delta_link).await?;
                tx.commit().await?;
                report.partial = true;
                return Ok(report);
            }
            Next::Done(delta_link) => {
                if full && target.lists_everything() {
                    let left = target.known_ids(&mut tx).await?;
                    for stale in left.difference(&seen).filter(|id| known.contains(*id)) {
                        target.remove(&mut tx, stale).await?;
                        report.removed += 1;
                    }
                }
                if T::INCREMENTAL {
                    db::set_delta_link(
                        &mut tx,
                        target.account_id(),
                        &target.resource(),
                        &delta_link,
                    )
                    .await?;
                }
                tx.commit().await?;
                return Ok(report);
            }
        }
    }
}

async fn fetch_with_retry<T: Target>(
    target: &T,
    cursor: Option<&str>,
) -> Result<Page<T::Item>, ProviderError> {
    with_retry(|| target.fetch(cursor)).await
}

/// Wiederholt eine gedrosselte Anfrage nach der vom Server genannten Wartezeit.
async fn with_retry<T, F, Fut>(mut request: F) -> Result<T, ProviderError>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<T, ProviderError>>,
{
    let mut attempts = 0;
    loop {
        match request().await {
            Err(ProviderError::Throttled { retry_after }) if attempts < MAX_THROTTLE_RETRIES => {
                attempts += 1;
                tokio::time::sleep(retry_after).await;
            }
            result => return result,
        }
    }
}
