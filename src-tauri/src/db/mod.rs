//! Lokale SQLite-Datenbank (sqlx): Verbindung, Migrationen, Lesen und Upserts.
//!
//! Schreibende Funktionen nehmen eine Verbindung, damit der Aufrufer sie in eine
//! Transaktion legen kann. Alle Schreibvorgänge sind wiederholbar: Dieselbe
//! Änderung zweimal anzuwenden ergibt denselben Stand.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePool, SqlitePoolOptions};
use sqlx::{Row, Sqlite, SqliteConnection, SqliteExecutor, Transaction};

use crate::auth::{GoogleGrant, Registration};
use crate::model::{
    Account, BodyType, MailFolder, MailServer, Message, MessageBody, OutgoingServer, Recipient,
};
use crate::provider::ProviderKind;
use crate::texts;

mod arrived;
mod calendar;
mod contacts;
pub mod crypt;
mod gmail;
mod gmail_drafts;
mod imap;
mod local_calendar;
mod mailboxes;
mod outbox;
mod pending;
mod plans;
mod recipients;
mod rule_habits;
mod rule_log;
mod rules;
pub use arrived::*;
pub use calendar::*;
pub use contacts::*;
pub use crypt::DbKey;
pub use gmail::*;
pub use gmail_drafts::*;
pub use imap::*;
pub use local_calendar::*;
pub use mailboxes::*;
pub use outbox::*;
pub use pending::*;
pub use plans::*;
pub use recipients::*;
pub use rule_habits::*;
pub use rule_log::*;
pub use rules::*;

pub type Db = SqlitePool;

/// So lange wartet ein Zugriff, bis ein anderer fertig geschrieben hat. Das
/// Aufräumen nach dem Abmelden schreibt die ganze Datei neu; so lange müssen
/// die Abgleiche der anderen Konten aushalten.
const BUSY_TIMEOUT: Duration = Duration::from_secs(60);

/// Beginnt eine Transaktion, die schreibt. Sie sperrt sofort: Finge sie lesend
/// an und schriebe inzwischen ein anderes Konto, scheiterte sie, ohne zu warten.
pub async fn begin_write(db: &Db) -> sqlx::Result<Transaction<'static, Sqlite>> {
    db.begin_with("BEGIN IMMEDIATE").await
}

#[derive(Debug, thiserror::Error)]
pub enum DbError {
    #[error(transparent)]
    Sqlx(#[from] sqlx::Error),
    #[error(transparent)]
    Migrate(#[from] sqlx::migrate::MigrateError),
}

/// Ergebnis von [`open`].
#[derive(Debug)]
pub struct Opened {
    pub db: Db,
    /// Hierhin kam die bisherige Datei, weil sie sich nicht öffnen ließ.
    pub set_aside: Option<PathBuf>,
}

/// Öffnet die verschlüsselte Datenbankdatei, legt sie bei Bedarf an und
/// führt Migrationen aus (siehe [`crypt`]).
///
/// `key_is_new`: Der Schlüssel wurde gerade erst angelegt. Liegt dann schon
/// eine verschlüsselte Datei da, gehört sie zu einem verlorenen Schlüssel.
/// Ebenso, wenn die Datei sich mit dem Schlüssel nicht öffnen lässt. In
/// beiden Fällen legt die App die Datei beiseite und beginnt mit einer leeren.
pub async fn open(path: &Path, key: &DbKey, key_is_new: bool) -> Result<Opened, DbError> {
    let mut set_aside = None;
    if crypt::is_plaintext(path) {
        crypt::encrypt_plaintext(path, key).await?;
    } else if key_is_new && path.exists() {
        eprintln!("Daylane: Schlüssel der Datenbank fehlt, beginne mit leerer Datenbank");
        set_aside = Some(crypt::set_aside(path).map_err(sqlx::Error::Io)?);
    }
    let db = match open_encrypted(path, key).await {
        Err(DbError::Sqlx(e)) if is_not_a_database(&e) => {
            eprintln!("Daylane: Datenbank passt nicht zum Schlüssel, beginne mit leerer Datenbank");
            set_aside = Some(crypt::set_aside(path).map_err(sqlx::Error::Io)?);
            open_encrypted(path, key).await?
        }
        result => result?,
    };
    Ok(Opened { db, set_aside })
}

async fn open_encrypted(path: &Path, key: &DbKey) -> Result<Db, DbError> {
    let options = SqliteConnectOptions::new()
        .filename(path)
        .pragma("key", key.pragma_value())
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .busy_timeout(BUSY_TIMEOUT)
        .foreign_keys(true);
    let pool = SqlitePoolOptions::new()
        // Genug, damit mehrere Konten zugleich abgleichen und die Oberfläche liest.
        .max_connections(8)
        .acquire_timeout(BUSY_TIMEOUT)
        .connect_with(options)
        .await?;
    sqlx::migrate!("./migrations").run(&pool).await?;
    Ok(pool)
}

/// SQLITE_NOTADB (26): falscher Schlüssel oder keine Datenbank.
fn is_not_a_database(e: &sqlx::Error) -> bool {
    e.as_database_error()
        .and_then(|d| d.code())
        .is_some_and(|code| code == "26")
}

/// Datenbank im Speicher für Tests. Eine einzige, nie geschlossene Verbindung,
/// weil jede neue Verbindung eine eigene, leere Datenbank sähe.
#[cfg(test)]
pub async fn open_in_memory() -> Db {
    let options = SqliteConnectOptions::new()
        .in_memory(true)
        .foreign_keys(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .idle_timeout(None)
        .max_lifetime(None)
        .connect_with(options)
        .await
        .expect("Datenbank im Speicher");
    sqlx::migrate!("./migrations")
        .run(&pool)
        .await
        .expect("Migrationen");
    pool
}

// ---------- Konten ----------

/// Ein Konto, wie es in der Datenbank steht.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredAccount {
    pub account: Account,
    pub provider: ProviderKind,
    /// Nur bei Microsoft; `None` auch bei Konten von vor Version 18 der Datenbank.
    pub registration: Option<Registration>,
    /// Nur bei Google.
    pub google: Option<GoogleGrant>,
    /// Nur bei einem geteilten Postfach.
    pub mailbox: Option<StoredMailbox>,
    /// Nur bei IMAP.
    pub mail_server: Option<MailServer>,
    /// Nur bei IMAP, und auch dort nicht bei jedem alten Konto.
    pub outgoing_server: Option<OutgoingServer>,
    /// Der lokale Kalender ist eingeschaltet; nur bei IMAP.
    pub local_calendar: bool,
}

pub async fn upsert_account(
    db: &Db,
    id: &str,
    email: &str,
    display_name: Option<&str>,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO account (id, email, display_name, signed_in_at)
         VALUES (?, ?, ?, strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
         ON CONFLICT (id) DO UPDATE SET email = excluded.email, display_name = excluded.display_name",
    )
    .bind(id)
    .bind(email)
    .bind(display_name)
    .execute(db)
    .await?;
    Ok(())
}

/// Speichert ein Google-Konto samt dem, womit es sich angemeldet hat.
pub async fn upsert_google_account(
    db: &Db,
    account: &Account,
    grant: &GoogleGrant,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO account
             (id, email, display_name, provider, client_id, granted_scopes, signed_in_at)
         VALUES (?, ?, ?, ?, ?, ?, strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
         ON CONFLICT (id) DO UPDATE SET
             email = excluded.email, display_name = excluded.display_name,
             client_id = excluded.client_id, granted_scopes = excluded.granted_scopes",
    )
    .bind(&account.id)
    .bind(&account.email)
    .bind(&account.display_name)
    .bind(ProviderKind::Google.name())
    .bind(&grant.client_id)
    .bind(&grant.scopes)
    .execute(db)
    .await?;
    Ok(())
}

/// Merkt sich, zu welcher App-Registrierung das Token eines Kontos gehört.
pub async fn set_registration(
    db: &Db,
    account_id: &str,
    registration: &Registration,
) -> sqlx::Result<()> {
    sqlx::query("UPDATE account SET client_id = ?, tenant = ?, own_registration = ? WHERE id = ?")
        .bind(&registration.client_id)
        .bind(&registration.tenant)
        .bind(registration.own)
        .bind(account_id)
        .execute(db)
        .await?;
    Ok(())
}

/// Alle Konten und geteilten Postfächer in der Reihenfolge, in der sie dazukamen.
pub async fn list_accounts(db: &Db) -> sqlx::Result<Vec<StoredAccount>> {
    let rows = sqlx::query(
        "SELECT id, email, display_name, provider, client_id, tenant, own_registration,
                granted_scopes,
                shared_via, mailbox_notify, mailbox_mark_read, mailbox_rules,
                mailbox_joint, host, port, user_name,
                smtp_host, smtp_port, smtp_encryption, smtp_user_name,
                COALESCE(local_calendar, 0) AS local_calendar
         FROM account LEFT JOIN imap_account ON account_id = id
         ORDER BY signed_in_at IS NOT NULL, signed_in_at, account.rowid",
    )
    .fetch_all(db)
    .await?;
    rows.iter()
        .map(|r| {
            let client_id: Option<String> = r.try_get("client_id")?;
            let tenant: Option<String> = r.try_get("tenant")?;
            let own: bool = r.try_get("own_registration")?;
            let provider: String = r.try_get("provider")?;
            let provider = ProviderKind::from_name(&provider)
                .ok_or_else(|| sqlx::Error::Decode(format!("provider {provider}").into()))?;
            let scopes: Option<String> = r.try_get("granted_scopes")?;
            let google = (provider == ProviderKind::Google).then(|| GoogleGrant {
                client_id: client_id.clone().unwrap_or_default(),
                scopes: scopes.unwrap_or_default(),
            });
            Ok(StoredAccount {
                account: Account {
                    id: r.try_get("id")?,
                    email: r.try_get("email")?,
                    display_name: r.try_get("display_name")?,
                },
                provider,
                registration: client_id
                    .zip(tenant)
                    .map(|(client_id, tenant)| Registration {
                        client_id,
                        tenant,
                        own,
                    }),
                google,
                mailbox: mailboxes::stored_mailbox(r)?,
                mail_server: imap::stored_server(r)?,
                outgoing_server: imap::stored_outgoing_server(r)?,
                local_calendar: r.try_get("local_calendar")?,
            })
        })
        .collect()
}

/// Ein Konto; `None`, wenn es inzwischen abgemeldet ist.
pub async fn get_account(db: &Db, id: &str) -> sqlx::Result<Option<Account>> {
    let row = sqlx::query("SELECT id, email, display_name FROM account WHERE id = ?")
        .bind(id)
        .fetch_optional(db)
        .await?;
    row.map(|r| {
        Ok(Account {
            id: r.try_get("id")?,
            email: r.try_get("email")?,
            display_name: r.try_get("display_name")?,
        })
    })
    .transpose()
}

/// Mailadresse eines Kontos, also „ich“ in seinem Postfach; leer, wenn es
/// inzwischen abgemeldet ist.
pub async fn own_address(db: &Db, account_id: &str) -> sqlx::Result<String> {
    let account = get_account(db, account_id).await?;
    Ok(account.map(|a| a.email).unwrap_or_default())
}

/// Entfernt ein Konto samt aller Daten (über `ON DELETE CASCADE`) und
/// überschreibt die frei gewordenen Seiten, damit nichts in der Datei
/// zurückbleibt. Andere Konten lesen dabei weiter; was sie schreiben wollen,
/// wartet, bis die Datei neu geschrieben ist (`BUSY_TIMEOUT`).
pub async fn remove_account(db: &Db, id: &str) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM account WHERE id = ?")
        .bind(id)
        .execute(db)
        .await?;
    sqlx::query("VACUUM").execute(db).await?;
    sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
        .execute(db)
        .await?;
    Ok(())
}

// ---------- Sync-Stand ----------

pub fn messages_resource(folder_id: &str) -> String {
    format!("messages:{folder_id}")
}

pub const MAIL_FOLDERS_RESOURCE: &str = "mail_folders";

pub async fn delta_link(db: &Db, account_id: &str, resource: &str) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar("SELECT delta_link FROM sync_state WHERE account_id = ? AND resource = ?")
        .bind(account_id)
        .bind(resource)
        .fetch_optional(db)
        .await
}

/// Der Bestand ist abgeglichen; `delta_link` startet den nächsten Lauf.
pub async fn set_delta_link(
    conn: &mut SqliteConnection,
    account_id: &str,
    resource: &str,
    delta_link: &str,
) -> sqlx::Result<()> {
    set_sync_state(conn, account_id, resource, delta_link, false).await
}

/// Wie [`set_delta_link`], aber es fehlen noch ältere Einträge.
pub async fn set_partial_delta_link(
    conn: &mut SqliteConnection,
    account_id: &str,
    resource: &str,
    delta_link: &str,
) -> sqlx::Result<()> {
    set_sync_state(conn, account_id, resource, delta_link, true).await
}

async fn set_sync_state(
    conn: &mut SqliteConnection,
    account_id: &str,
    resource: &str,
    delta_link: &str,
    is_partial: bool,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO sync_state (account_id, resource, delta_link, is_partial)
         VALUES (?, ?, ?, ?)
         ON CONFLICT (account_id, resource) DO UPDATE SET
             delta_link = excluded.delta_link,
             is_partial = excluded.is_partial,
             updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')",
    )
    .bind(account_id)
    .bind(resource)
    .bind(delta_link)
    .bind(is_partial)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Ordner und eigene Labels, von denen noch Mails fehlen, der Posteingang zuerst und Labels
/// zuletzt. Der Posteingang zählt auch dazu, solange Mails zu holen sind, deren Platz noch
/// niemand kennt ([`CHANGED_MAIL`]).
pub async fn partly_synced_lists(db: &Db, account_id: &str) -> sqlx::Result<Vec<String>> {
    sqlx::query_scalar(
        "SELECT id FROM (
             SELECT f.id, COALESCE(f.well_known_name, '') <> 'inbox' AS turn FROM mail_folder f
             JOIN sync_state s ON s.account_id = f.account_id AND s.resource = 'messages:' || f.id
             WHERE f.account_id = ?1
               AND (s.is_partial = 1
                    OR (f.well_known_name = 'inbox'
                        AND EXISTS (SELECT 1 FROM gmail_missing
                                    WHERE account_id = ?1 AND folder_id = ?2
                                      AND is_unreadable = 0)))
             UNION ALL
             SELECT g.id, 2 FROM gmail_label g
             JOIN sync_state s ON s.account_id = g.account_id AND s.resource = 'messages:' || g.id
             WHERE g.account_id = ?1 AND g.kind = 'user' AND s.is_partial = 1)
         ORDER BY turn, id",
    )
    .bind(account_id)
    .bind(CHANGED_MAIL)
    .fetch_all(db)
    .await
}

pub async fn clear_delta_link(db: &Db, account_id: &str, resource: &str) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM sync_state WHERE account_id = ? AND resource = ?")
        .bind(account_id)
        .bind(resource)
        .execute(db)
        .await?;
    Ok(())
}

// ---------- Ordner ----------

/// Legt einen Ordner an oder aktualisiert ihn. Nicht gelieferte Felder behalten
/// ihren bisherigen Wert.
pub async fn upsert_folder(
    conn: &mut SqliteConnection,
    account_id: &str,
    folder: &MailFolder,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO mail_folder
             (account_id, id, parent_id, display_name, is_hidden, child_count, total_count, unread_count)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT (account_id, id) DO UPDATE SET
             parent_id    = COALESCE(excluded.parent_id,    mail_folder.parent_id),
             display_name = COALESCE(excluded.display_name, mail_folder.display_name),
             is_hidden    = COALESCE(excluded.is_hidden,    mail_folder.is_hidden),
             child_count  = COALESCE(excluded.child_count,  mail_folder.child_count),
             total_count  = COALESCE(excluded.total_count,  mail_folder.total_count),
             unread_count = COALESCE(excluded.unread_count, mail_folder.unread_count)",
    )
    .bind(account_id)
    .bind(&folder.id)
    .bind(&folder.parent_id)
    .bind(&folder.display_name)
    .bind(folder.is_hidden)
    .bind(folder.child_count)
    .bind(folder.total_count)
    .bind(folder.unread_count)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Löscht einen Ordner samt seinen Mails und seinem Sync-Stand.
pub async fn delete_folder(
    conn: &mut SqliteConnection,
    account_id: &str,
    folder_id: &str,
) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM message WHERE account_id = ? AND folder_id = ?")
        .bind(account_id)
        .bind(folder_id)
        .execute(&mut *conn)
        .await?;
    sqlx::query("DELETE FROM sync_state WHERE account_id = ? AND resource = ?")
        .bind(account_id)
        .bind(messages_resource(folder_id))
        .execute(&mut *conn)
        .await?;
    sqlx::query("DELETE FROM mail_folder WHERE account_id = ? AND id = ?")
        .bind(account_id)
        .bind(folder_id)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

pub async fn folder_ids(
    conn: &mut SqliteConnection,
    account_id: &str,
) -> sqlx::Result<HashSet<String>> {
    let ids: Vec<String> = sqlx::query_scalar("SELECT id FROM mail_folder WHERE account_id = ?")
        .bind(account_id)
        .fetch_all(&mut *conn)
        .await?;
    Ok(ids.into_iter().collect())
}

pub async fn list_folders(db: &Db, account_id: &str) -> sqlx::Result<Vec<MailFolder>> {
    let rows = sqlx::query(
        "SELECT id, parent_id, display_name, is_hidden, child_count, total_count, unread_count
         FROM mail_folder WHERE account_id = ? ORDER BY display_name",
    )
    .bind(account_id)
    .fetch_all(db)
    .await?;
    rows.iter()
        .map(|r| {
            Ok(MailFolder {
                id: r.try_get("id")?,
                parent_id: r.try_get("parent_id")?,
                display_name: r.try_get("display_name")?,
                is_hidden: r.try_get("is_hidden")?,
                child_count: r.try_get("child_count")?,
                total_count: r.try_get("total_count")?,
                unread_count: r.try_get("unread_count")?,
            })
        })
        .collect()
}

/// Standardrollen, die der Kern selbst braucht.
pub const INBOX: &str = "inbox";
pub const SENT_ITEMS: &str = "sentitems";
pub const DRAFTS: &str = "drafts";

/// Weist einem Ordner eine Standardrolle wie `inbox` zu; ein bisheriger
/// Träger dieser Rolle verliert sie. Der Ordner muss schon abgeglichen sein.
pub async fn set_well_known_folder(
    db: &Db,
    account_id: &str,
    name: &str,
    folder_id: &str,
) -> sqlx::Result<bool> {
    let mut tx = begin_write(db).await?;
    sqlx::query(
        "UPDATE mail_folder SET well_known_name = NULL
         WHERE account_id = ? AND well_known_name = ? AND id <> ?",
    )
    .bind(account_id)
    .bind(name)
    .bind(folder_id)
    .execute(&mut *tx)
    .await?;
    let updated =
        sqlx::query("UPDATE mail_folder SET well_known_name = ? WHERE account_id = ? AND id = ?")
            .bind(name)
            .bind(account_id)
            .bind(folder_id)
            .execute(&mut *tx)
            .await?
            .rows_affected();
    tx.commit().await?;
    Ok(updated == 1)
}

/// Nimmt eine Standardrolle weg, z. B. wenn es den Ordner nicht mehr gibt.
pub async fn clear_well_known_folder(db: &Db, account_id: &str, name: &str) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE mail_folder SET well_known_name = NULL WHERE account_id = ? AND well_known_name = ?",
    )
    .bind(account_id)
    .bind(name)
    .execute(db)
    .await?;
    Ok(())
}

/// Ein gespeicherter Ordner mit seiner Standardrolle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderEntry {
    pub folder: MailFolder,
    pub well_known_name: Option<String>,
}

impl FolderEntry {
    /// Name für die Oberfläche: Standardordner heißen in ihrer Sprache, alle anderen wie
    /// im Postfach.
    pub fn shown_name(&self) -> Option<&str> {
        shown_folder_name(
            self.well_known_name.as_deref(),
            self.folder.display_name.as_deref(),
        )
    }
}

fn shown_folder_name<'a>(role: Option<&str>, name: Option<&'a str>) -> Option<&'a str> {
    role.and_then(texts::folders::role_name).or(name)
}

/// Alle Ordner eines Kontos samt Rolle, sortiert nach Name.
pub async fn list_folder_entries(db: &Db, account_id: &str) -> sqlx::Result<Vec<FolderEntry>> {
    let rows = sqlx::query(
        "SELECT id, parent_id, display_name, is_hidden, child_count, total_count, unread_count,
                well_known_name
         FROM mail_folder WHERE account_id = ? ORDER BY display_name COLLATE NOCASE, id",
    )
    .bind(account_id)
    .fetch_all(db)
    .await?;
    rows.iter()
        .map(|r| {
            Ok(FolderEntry {
                folder: MailFolder {
                    id: r.try_get("id")?,
                    parent_id: r.try_get("parent_id")?,
                    display_name: r.try_get("display_name")?,
                    is_hidden: r.try_get("is_hidden")?,
                    child_count: r.try_get("child_count")?,
                    total_count: r.try_get("total_count")?,
                    unread_count: r.try_get("unread_count")?,
                },
                well_known_name: r.try_get("well_known_name")?,
            })
        })
        .collect()
}

/// Alle Ordner unter `root_id`, auch tiefer verschachtelte, ohne ihn selbst.
pub fn folders_below(entries: &[FolderEntry], root_id: &str) -> HashSet<String> {
    let mut below = HashSet::new();
    let mut parents = vec![root_id];
    while let Some(parent) = parents.pop() {
        for entry in entries {
            let id = entry.folder.id.as_str();
            // Der Vergleich mit `below` schützt vor einem Kreis.
            if entry.folder.parent_id.as_deref() == Some(parent)
                && id != root_id
                && below.insert(id.to_owned())
            {
                parents.push(id);
            }
        }
    }
    below
}

/// Gelöschte Ordner, die noch unter „Gelöschte Elemente“ liegen.
pub fn trashed_folders(entries: &[FolderEntry]) -> HashSet<String> {
    entries
        .iter()
        .find(|e| e.well_known_name.as_deref() == Some("deleteditems"))
        .map(|trash| folders_below(entries, &trash.folder.id))
        .unwrap_or_default()
}

/// Ordner samt Unterordnern, deren Mails als weggeworfen gelten: „Gelöschte
/// Elemente“ und Junk. Erwartet das Konto als `?1`.
macro_rules! discarded_folders {
    () => {
        "(WITH RECURSIVE discarded (id) AS (
              SELECT f.id FROM mail_folder f
              WHERE f.account_id = ?1 AND f.well_known_name IN ('deleteditems', 'junkemail')
              UNION
              SELECT f.id FROM mail_folder f JOIN discarded d ON f.parent_id = d.id
              WHERE f.account_id = ?1)
          SELECT id FROM discarded)"
    };
}
pub(crate) use discarded_folders;

pub async fn folder_exists(db: &Db, account_id: &str, folder_id: &str) -> sqlx::Result<bool> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM mail_folder WHERE account_id = ? AND id = ?)")
        .bind(account_id)
        .bind(folder_id)
        .fetch_one(db)
        .await
}

pub async fn well_known_folder(
    db: &Db,
    account_id: &str,
    name: &str,
) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar("SELECT id FROM mail_folder WHERE account_id = ? AND well_known_name = ?")
        .bind(account_id)
        .bind(name)
        .fetch_optional(db)
        .await
}

// ---------- Mails ----------

/// Spalten, die `message_from_row` liest; als Makro, weil sqlx statische
/// SQL-Texte verlangt.
macro_rules! message_columns {
    () => {
        "id, folder_id, conversation_id, internet_message_id, subject, body_preview,
         from_name, from_address, to_recipients, cc_recipients, received_at, sent_at,
         is_read, is_draft, has_attachments, importance, flag_status, categories"
    };
}
use message_columns;

/// Legt eine Mail an oder aktualisiert sie. Nicht gelieferte Felder behalten
/// ihren bisherigen Wert; der Ordner wird immer übernommen.
pub async fn upsert_message(
    conn: &mut SqliteConnection,
    account_id: &str,
    message: &Message,
) -> sqlx::Result<()> {
    let from = message.from.as_ref();
    sqlx::query(
        "INSERT INTO message
             (account_id, id, folder_id, conversation_id, internet_message_id, subject, body_preview,
              from_name, from_address, to_recipients, cc_recipients, received_at, sent_at,
              is_read, is_draft, has_attachments, importance, flag_status, categories)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT (account_id, id) DO UPDATE SET
             folder_id           = excluded.folder_id,
             conversation_id     = COALESCE(excluded.conversation_id,     message.conversation_id),
             internet_message_id = COALESCE(excluded.internet_message_id, message.internet_message_id),
             subject             = COALESCE(excluded.subject,             message.subject),
             body_preview        = COALESCE(excluded.body_preview,        message.body_preview),
             from_name           = COALESCE(excluded.from_name,           message.from_name),
             from_address        = COALESCE(excluded.from_address,        message.from_address),
             to_recipients       = COALESCE(excluded.to_recipients,       message.to_recipients),
             cc_recipients       = COALESCE(excluded.cc_recipients,       message.cc_recipients),
             received_at         = COALESCE(excluded.received_at,         message.received_at),
             sent_at             = COALESCE(excluded.sent_at,             message.sent_at),
             is_read             = COALESCE(excluded.is_read,             message.is_read),
             is_draft            = COALESCE(excluded.is_draft,            message.is_draft),
             has_attachments     = COALESCE(excluded.has_attachments,     message.has_attachments),
             importance          = COALESCE(excluded.importance,          message.importance),
             flag_status         = COALESCE(excluded.flag_status,         message.flag_status),
             categories          = COALESCE(excluded.categories,          message.categories)",
    )
    .bind(account_id)
    .bind(&message.id)
    .bind(&message.folder_id)
    .bind(&message.conversation_id)
    .bind(&message.internet_message_id)
    .bind(&message.subject)
    .bind(&message.body_preview)
    .bind(from.and_then(|f| f.name.as_deref()))
    .bind(from.and_then(|f| f.address.as_deref()))
    .bind(to_json(&message.to_recipients))
    .bind(to_json(&message.cc_recipients))
    .bind(&message.received_at)
    .bind(&message.sent_at)
    .bind(message.is_read)
    .bind(message.is_draft)
    .bind(message.has_attachments)
    .bind(&message.importance)
    .bind(&message.flag_status)
    .bind(to_json(&message.categories))
    .execute(&mut *conn)
    .await?;
    if let Some(labels) = &message.labels {
        gmail::set_message_labels(conn, account_id, &message.id, labels).await?;
    }
    // Nur Entwürfe ändern ihren Text. Jede Änderungsmeldung zu einem Entwurf
    // verwirft daher den gespeicherten Text; er wird beim Öffnen neu geholt.
    sqlx::query(
        "DELETE FROM message_body WHERE account_id = ?1 AND message_id = ?2
           AND EXISTS (SELECT 1 FROM message WHERE account_id = ?1 AND id = ?2 AND is_draft = 1)",
    )
    .bind(account_id)
    .bind(&message.id)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Löscht eine Mail, aber nur, wenn sie noch im genannten Ordner liegt.
///
/// Wird eine Mail verschoben, meldet der Zielordner sie neu und der alte Ordner
/// als entfernt. Kommt die Meldung des alten Ordners zuletzt, darf sie die schon
/// verschobene Mail nicht löschen.
pub async fn delete_message_in_folder(
    conn: &mut SqliteConnection,
    account_id: &str,
    folder_id: &str,
    message_id: &str,
) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM message WHERE account_id = ? AND folder_id = ? AND id = ?")
        .bind(account_id)
        .bind(folder_id)
        .bind(message_id)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

pub async fn message_ids_in_folder(
    conn: &mut SqliteConnection,
    account_id: &str,
    folder_id: &str,
) -> sqlx::Result<HashSet<String>> {
    let ids: Vec<String> =
        sqlx::query_scalar("SELECT id FROM message WHERE account_id = ? AND folder_id = ?")
            .bind(account_id)
            .bind(folder_id)
            .fetch_all(&mut *conn)
            .await?;
    Ok(ids.into_iter().collect())
}

/// Gibt es die Mail lokal schon, gleich in welchem Ordner?
pub async fn message_exists(
    conn: &mut SqliteConnection,
    account_id: &str,
    message_id: &str,
) -> sqlx::Result<bool> {
    sqlx::query_scalar::<_, i64>("SELECT 1 FROM message WHERE account_id = ? AND id = ?")
        .bind(account_id)
        .bind(message_id)
        .fetch_optional(&mut *conn)
        .await
        .map(|found| found.is_some())
}

/// Die Mails unter `ids`, die noch ungelesen im Ordner liegen und keine
/// Entwürfe sind, neueste zuerst. Für Benachrichtigungen über neue Mails.
pub async fn unread_messages_in_folder(
    db: &Db,
    account_id: &str,
    folder_id: &str,
    ids: &[String],
) -> sqlx::Result<Vec<Message>> {
    let mut found = Vec::new();
    // SQLite kennt keine Listen als Parameter; die Mengen sind klein.
    for id in ids {
        let row = sqlx::query(concat!(
            "SELECT ",
            message_columns!(),
            " FROM message
             WHERE account_id = ? AND folder_id = ? AND id = ?
               AND is_read = 0 AND COALESCE(is_draft, 0) = 0"
        ))
        .bind(account_id)
        .bind(folder_id)
        .bind(id)
        .fetch_optional(db)
        .await?;
        if let Some(row) = row {
            found.push(message_from_row(&row)?);
        }
    }
    found.sort_by(|a, b| b.received_at.cmp(&a.received_at));
    Ok(found)
}

/// Mails eines Ordners, neueste zuerst.
pub async fn list_messages(
    db: &Db,
    account_id: &str,
    folder_id: &str,
    limit: i64,
) -> sqlx::Result<Vec<Message>> {
    let rows = sqlx::query(concat!(
        "SELECT ",
        message_columns!(),
        " FROM message WHERE account_id = ? AND folder_id = ?
         ORDER BY received_at DESC LIMIT ?"
    ))
    .bind(account_id)
    .bind(folder_id)
    .bind(limit)
    .fetch_all(db)
    .await?;
    rows.iter().map(message_from_row).collect()
}

/// Mails mit einem Label, neueste zuerst, gleich in welchem Ordner; ohne Gelöschte, Junk und
/// Entwürfe.
pub async fn list_label_messages(
    db: &Db,
    account_id: &str,
    label_id: &str,
    limit: i64,
) -> sqlx::Result<Vec<Message>> {
    let rows = sqlx::query(concat!(
        "SELECT ",
        message_columns!(),
        " FROM message WHERE account_id = ?1 AND ",
        listed_under_label!(),
        " AND folder_id NOT IN ",
        discarded_folders!(),
        " ORDER BY received_at DESC LIMIT ?3"
    ))
    .bind(account_id)
    .bind(label_id)
    .bind(limit)
    .fetch_all(db)
    .await?;
    rows.iter().map(message_from_row).collect()
}

/// Eine Mail, gleich in welchem Ordner.
pub async fn get_message(
    db: &Db,
    account_id: &str,
    message_id: &str,
) -> sqlx::Result<Option<Message>> {
    find_message(&mut *db.acquire().await?, account_id, message_id).await
}

/// Wie `get_message`, auf einer Verbindung (etwa in einer Transaktion).
pub async fn find_message(
    conn: &mut SqliteConnection,
    account_id: &str,
    message_id: &str,
) -> sqlx::Result<Option<Message>> {
    let row = sqlx::query(concat!(
        "SELECT ",
        message_columns!(),
        " FROM message WHERE account_id = ? AND id = ?"
    ))
    .bind(account_id)
    .bind(message_id)
    .fetch_optional(&mut *conn)
    .await?;
    row.as_ref().map(message_from_row).transpose()
}

/// Löscht eine Mail unabhängig vom Ordner, etwa wenn der Anbieter sie nicht mehr kennt.
pub async fn delete_message(db: &Db, account_id: &str, message_id: &str) -> sqlx::Result<()> {
    delete_message_anywhere(&mut *db.acquire().await?, account_id, message_id).await
}

/// Wie `delete_message`, auf einer Verbindung (etwa in einer Transaktion).
pub async fn delete_message_anywhere(
    conn: &mut SqliteConnection,
    account_id: &str,
    message_id: &str,
) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM message WHERE account_id = ? AND id = ?")
        .bind(account_id)
        .bind(message_id)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

// ---------- Eigene Änderungen an Mails ----------

/// Mails, die der Anbieter als ungelesen führt. Ohne Angabe gilt eine Mail als gelesen.
fn is_unread(message: &Message) -> bool {
    message.is_read == Some(false)
}

/// Passt die Zähler eines Ordners an, bis der nächste Ordnerabgleich die
/// Werte des Anbieters bringt. Nennt er keine, bleibt es dabei.
async fn adjust_folder_counts(
    conn: &mut SqliteConnection,
    account_id: &str,
    folder_id: &str,
    total: i64,
    unread: i64,
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE mail_folder SET
             total_count  = MAX(0, total_count + ?),
             unread_count = MAX(0, unread_count + ?)
         WHERE account_id = ? AND id = ?",
    )
    .bind(total)
    .bind(unread)
    .bind(account_id)
    .bind(folder_id)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Markiert eine Mail lokal als gelesen oder ungelesen.
pub async fn set_message_read(
    conn: &mut SqliteConnection,
    account_id: &str,
    message: &Message,
    is_read: bool,
) -> sqlx::Result<()> {
    sqlx::query("UPDATE message SET is_read = ? WHERE account_id = ? AND id = ?")
        .bind(is_read)
        .bind(account_id)
        .bind(&message.id)
        .execute(&mut *conn)
        .await?;
    let unread = i64::from(!is_read) - i64::from(is_unread(message));
    adjust_folder_counts(conn, account_id, &message.folder_id, 0, unread).await
}

/// Kennzeichnet eine Mail lokal oder nimmt die Kennzeichnung weg.
pub async fn set_message_flag(
    conn: &mut SqliteConnection,
    account_id: &str,
    message_id: &str,
    flagged: bool,
) -> sqlx::Result<()> {
    sqlx::query("UPDATE message SET flag_status = ? WHERE account_id = ? AND id = ?")
        .bind(if flagged { "flagged" } else { "notFlagged" })
        .bind(account_id)
        .bind(message_id)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

/// Ersetzt die Kategorien einer Mail lokal.
pub async fn set_message_categories(
    conn: &mut SqliteConnection,
    account_id: &str,
    message_id: &str,
    categories: &[String],
) -> sqlx::Result<()> {
    sqlx::query("UPDATE message SET categories = ? WHERE account_id = ? AND id = ?")
        .bind(serde_json::json!(categories).to_string())
        .bind(account_id)
        .bind(message_id)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

/// Kategorien, die im lokalen Stand der Mails und Kontakte vorkommen, häufigste zuerst.
pub async fn used_categories(db: &Db, account_id: &str, limit: i64) -> sqlx::Result<Vec<String>> {
    sqlx::query_scalar(
        "SELECT c.value FROM (
             SELECT categories FROM message
             WHERE account_id = ?1 AND categories IS NOT NULL AND categories NOT IN ('', '[]')
             UNION ALL
             SELECT categories FROM contact
             WHERE account_id = ?1 AND categories IS NOT NULL AND categories NOT IN ('', '[]')
         ) t, json_each(t.categories) c
         GROUP BY lower(c.value) ORDER BY COUNT(*) DESC, c.value LIMIT ?2",
    )
    .bind(account_id)
    .bind(limit)
    .fetch_all(db)
    .await
}

/// Legt eine Mail lokal in einen anderen Ordner.
pub async fn set_message_folder(
    conn: &mut SqliteConnection,
    account_id: &str,
    message: &Message,
    folder_id: &str,
) -> sqlx::Result<()> {
    sqlx::query("UPDATE message SET folder_id = ? WHERE account_id = ? AND id = ?")
        .bind(folder_id)
        .bind(account_id)
        .bind(&message.id)
        .execute(&mut *conn)
        .await?;
    let unread = i64::from(is_unread(message));
    adjust_folder_counts(conn, account_id, &message.folder_id, -1, -unread).await?;
    adjust_folder_counts(conn, account_id, folder_id, 1, unread).await
}

/// Entfernt eine Mail lokal, die endgültig gelöscht wird.
pub async fn remove_message_locally(
    conn: &mut SqliteConnection,
    account_id: &str,
    message: &Message,
) -> sqlx::Result<()> {
    delete_message_anywhere(conn, account_id, &message.id).await?;
    let unread = i64::from(is_unread(message));
    adjust_folder_counts(conn, account_id, &message.folder_id, -1, -unread).await
}

/// Speichert eine Mail vom Anbieter (Abgleich, Suche, Antwort auf eine
/// Änderung), ohne eigene Änderungen zu überschreiben, die noch ausstehen:
/// Wird sie verschoben oder gelöscht, bleibt sie unverändert; sonst behalten
/// „gelesen“, Kennzeichnung und Kategorien ihren lokalen Wert, wenn sich dort etwas ändert.
/// Mails von Gmail nennen ihre Labels; dort geht nichts verloren, siehe
/// [`upsert_labeled_message`].
pub async fn upsert_synced_message(
    conn: &mut SqliteConnection,
    account_id: &str,
    message: &Message,
) -> sqlx::Result<()> {
    if message.labels.is_some() {
        return gmail::upsert_labeled_message(conn, account_id, message).await;
    }
    let pending = pending_mail_kinds(conn, account_id, &message.id).await?;
    if pending.contains("move") || pending.contains("delete") {
        return Ok(());
    }
    let mut message = message.clone();
    if pending.contains("read") {
        message.is_read = None;
    }
    if pending.contains("flag") {
        message.flag_status = None;
    }
    if pending.contains("categories") {
        message.categories = None;
    }
    upsert_message(conn, account_id, &message).await
}

/// Speichert eine Mail, wie der Anbieter sie nach einer eigenen Änderung nennt. Gmail nennt nur
/// Labels; verschwand die Mail inzwischen lokal, entstünde daraus eine ohne Absender und Betreff.
pub async fn store_changed_message(
    conn: &mut SqliteConnection,
    account_id: &str,
    message: &Message,
) -> sqlx::Result<()> {
    if message.labels.is_some() {
        relabel_message(conn, account_id, message).await?;
        return Ok(());
    }
    upsert_synced_message(conn, account_id, message).await
}

/// Wie `delete_message_in_folder`, außer an der Mail steht eine eigene
/// Änderung aus. So entfernt ein Vollabgleich keine Mail, die gerade erst
/// lokal in den Ordner verschoben wurde; ist sie wirklich weg, merkt das die
/// Änderung selbst.
pub async fn delete_synced_message_in_folder(
    conn: &mut SqliteConnection,
    account_id: &str,
    folder_id: &str,
    message_id: &str,
) -> sqlx::Result<()> {
    if !pending_mail_kinds(conn, account_id, message_id)
        .await?
        .is_empty()
    {
        return Ok(());
    }
    delete_message_in_folder(conn, account_id, folder_id, message_id).await
}

// ---------- Konversationen ----------

/// Welche Mails einer Konversation aus Sicht des Ordners `?2` zählen: alle aus
/// diesem Ordner, aus anderen Ordnern aber keine gelöschten und keine Junk-Mails.
/// Erwartet die Mail als `m` und das Konto als `?1`.
macro_rules! visible_from_folder {
    () => {
        concat!(
            "(m.folder_id = ?2 OR m.folder_id NOT IN ",
            discarded_folders!(),
            ")"
        )
    };
}
use visible_from_folder;

/// Was eine Mail von anderen in der Konversation unterscheidet. Bei IMAP liegt dieselbe
/// oft in mehreren Ordnern, bei Gmail in einem je Label; dort ist es die Message-ID, und
/// die Kopien zählen zusammen einmal. Erwartet die Mail als `m` und das Konto als `?1`.
macro_rules! same_mail {
    () => {
        "CASE WHEN EXISTS (SELECT 1 FROM imap_folder WHERE account_id = ?1)
              THEN COALESCE(m.internet_message_id, m.id) ELSE m.id END"
    };
}

/// Eine Konversation, wie sie die Liste eines Ordners zeigt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConversationEntry {
    /// Neueste Mail der Konversation in diesem Ordner.
    pub latest: Message,
    /// Mails der Konversation über alle Ordner hinweg (ohne Gelöschte und Junk).
    pub message_count: i64,
    pub unread_count: i64,
    pub has_attachments: bool,
    pub is_flagged: bool,
    /// Ordner ihrer Mails, die auf der Liste stehen; in der Ansicht eines Labels können es
    /// mehrere sein.
    pub folder_ids: Vec<String>,
}

/// Die Abfrage zu einer Liste von Konversationen im Konto `?1`, höchstens `?3`. `$listed` sagt,
/// welche der Mails in `visible` auf der Liste `?2` stehen.
macro_rules! conversations {
    ($($listed:tt)+) => {
        concat!(
            "WITH visible AS (
                 SELECT m.id, m.folder_id, m.received_at, m.is_read, m.has_attachments,
                        m.flag_status, COALESCE(m.conversation_id, '#' || m.id) AS conv, ",
            same_mail!(),
            " AS mail
                 FROM message m
                 WHERE m.account_id = ?1 AND ",
            visible_from_folder!(),
            "),
             latest AS (
                 SELECT id, conv, received_at,
                        ROW_NUMBER() OVER (PARTITION BY conv
                                           ORDER BY received_at DESC, id DESC) AS rank
                 FROM visible WHERE ",
            $($listed)+,
            "),
             shown AS MATERIALIZED (
                 SELECT id, conv FROM latest WHERE rank = 1
                 ORDER BY received_at DESC, id DESC
                 LIMIT ?3
             ),
             stats AS (
                 SELECT conv,
                        COUNT(DISTINCT mail) AS message_count,
                        COUNT(DISTINCT CASE WHEN is_read = 0 THEN mail END) AS unread_count,
                        MAX(COALESCE(has_attachments, 0)) AS any_attachments,
                        MAX(COALESCE(flag_status = 'flagged', 0)) AS any_flagged,
                        json_group_array(DISTINCT folder_id) FILTER (WHERE ",
            $($listed)+,
            ") AS listed_in
                 FROM visible
                 WHERE conv IN (SELECT conv FROM shown)
                 GROUP BY conv
             )
             SELECT ",
            message_columns!(),
            ", message_count, unread_count, any_attachments, any_flagged, listed_in
             FROM (SELECT m.*, message_count, unread_count, any_attachments, any_flagged, listed_in
                   FROM shown
                   JOIN message m ON m.account_id = ?1 AND m.id = shown.id
                   JOIN stats USING (conv))
             ORDER BY received_at DESC, id DESC"
        )
    };
}

/// Konversationen mit mindestens einer Mail im Ordner, neueste zuerst. Mails
/// ohne Konversations-ID bilden je eine eigene Konversation.
pub async fn list_conversations(
    db: &Db,
    account_id: &str,
    folder_id: &str,
    limit: i64,
) -> sqlx::Result<Vec<ConversationEntry>> {
    let sql = conversations!("folder_id = ?2");
    conversation_entries(db, sql, account_id, folder_id, limit).await
}

/// Konversationen, in denen mindestens eine Mail das Label trägt, nach der neuesten davon
/// sortiert. Gelöschte, Junk-Mails und Entwürfe zählen dafür nicht.
pub async fn list_label_conversations(
    db: &Db,
    account_id: &str,
    label_id: &str,
    limit: i64,
) -> sqlx::Result<Vec<ConversationEntry>> {
    let sql = conversations!(listed_under_label!());
    conversation_entries(db, sql, account_id, label_id, limit).await
}

async fn conversation_entries(
    db: &Db,
    sql: &'static str,
    account_id: &str,
    list_id: &str,
    limit: i64,
) -> sqlx::Result<Vec<ConversationEntry>> {
    let rows = sqlx::query(sql)
        .bind(account_id)
        .bind(list_id)
        .bind(limit)
        .fetch_all(db)
        .await?;
    rows.iter()
        .map(|r| {
            Ok(ConversationEntry {
                latest: message_from_row(r)?,
                message_count: r.try_get("message_count")?,
                unread_count: r.try_get("unread_count")?,
                has_attachments: r.try_get::<i64, _>("any_attachments")? != 0,
                is_flagged: r.try_get::<i64, _>("any_flagged")? != 0,
                folder_ids: from_json(r.try_get("listed_in")?)?.unwrap_or_default(),
            })
        })
        .collect()
}

/// Alle Mails der Konversation, zu der `message_id` gehört, älteste zuerst und
/// aus Sicht des Ordners `folder_id` (siehe `visible_from_folder`). Die Mail
/// selbst ist immer dabei, auch ohne Konversations-ID. Leer, wenn es sie nicht gibt.
/// Von Kopien derselben Mail (siehe `same_mail`) nur eine, wenn möglich die aus `folder_id`.
pub async fn conversation_messages(
    db: &Db,
    account_id: &str,
    folder_id: &str,
    message_id: &str,
) -> sqlx::Result<Vec<Message>> {
    conversation(db, account_id, folder_id, message_id, false).await
}

/// Wie [`conversation_messages`], aber mit allen Kopien: Eine Aktion soll jede treffen.
pub async fn conversation_messages_with_copies(
    db: &Db,
    account_id: &str,
    folder_id: &str,
    message_id: &str,
) -> sqlx::Result<Vec<Message>> {
    conversation(db, account_id, folder_id, message_id, true).await
}

async fn conversation(
    db: &Db,
    account_id: &str,
    folder_id: &str,
    message_id: &str,
    with_copies: bool,
) -> sqlx::Result<Vec<Message>> {
    // `UNION ALL`: Mit `UNION` oder einem `OR` geht SQLite alle Mails des Kontos durch.
    let rows = sqlx::query(concat!(
        "SELECT ",
        message_columns!(),
        " FROM (SELECT m.*,
                       ROW_NUMBER() OVER (
                           PARTITION BY ",
        same_mail!(),
        "                  ORDER BY m.id = ?3 DESC, m.folder_id = ?2 DESC, m.received_at, m.id
                       ) AS copy
                FROM message m
                WHERE m.account_id = ?1
                  AND m.id IN (
                      SELECT ?3
                      UNION ALL
                      SELECT id FROM message WHERE account_id = ?1 AND conversation_id = (
                          SELECT conversation_id FROM message WHERE account_id = ?1 AND id = ?3))
                  AND (m.id = ?3 OR ",
        visible_from_folder!(),
        "))
         WHERE copy = 1 OR ?4
         ORDER BY received_at, id"
    ))
    .bind(account_id)
    .bind(folder_id)
    .bind(message_id)
    .bind(with_copies)
    .fetch_all(db)
    .await?;
    rows.iter().map(message_from_row).collect()
}

fn message_from_row(r: &sqlx::sqlite::SqliteRow) -> sqlx::Result<Message> {
    let from_name: Option<String> = r.try_get("from_name")?;
    let from_address: Option<String> = r.try_get("from_address")?;
    Ok(Message {
        id: r.try_get("id")?,
        folder_id: r.try_get("folder_id")?,
        conversation_id: r.try_get("conversation_id")?,
        internet_message_id: r.try_get("internet_message_id")?,
        subject: r.try_get("subject")?,
        body_preview: r.try_get("body_preview")?,
        from: (from_name.is_some() || from_address.is_some()).then_some(Recipient {
            name: from_name,
            address: from_address,
        }),
        to_recipients: from_json(r.try_get("to_recipients")?)?,
        cc_recipients: from_json(r.try_get("cc_recipients")?)?,
        received_at: r.try_get("received_at")?,
        sent_at: r.try_get("sent_at")?,
        is_read: r.try_get("is_read")?,
        is_draft: r.try_get("is_draft")?,
        has_attachments: r.try_get("has_attachments")?,
        importance: r.try_get("importance")?,
        flag_status: r.try_get("flag_status")?,
        categories: from_json(r.try_get("categories")?)?,
        labels: None,
    })
}

// ---------- Mailtexte ----------

pub async fn message_body(
    db: &Db,
    account_id: &str,
    message_id: &str,
) -> sqlx::Result<Option<MessageBody>> {
    let row = sqlx::query(
        "SELECT content_type, content FROM message_body WHERE account_id = ? AND message_id = ?",
    )
    .bind(account_id)
    .bind(message_id)
    .fetch_optional(db)
    .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let content_type: String = row.try_get("content_type")?;
    let content: String = row.try_get("content")?;
    // Ein unbekanntes Format gilt als nicht gespeichert und wird neu geholt.
    Ok(
        BodyType::parse(&content_type).map(|content_type| MessageBody {
            content_type,
            content,
        }),
    )
}

/// Reiner Text einer Mail, falls er lokal da ist, für die Mail-Regeln.
pub async fn plain_body(
    conn: &mut SqliteConnection,
    account_id: &str,
    message_id: &str,
) -> sqlx::Result<Option<String>> {
    let text: Option<Option<String>> = sqlx::query_scalar(
        "SELECT search_text FROM message_body WHERE account_id = ? AND message_id = ?",
    )
    .bind(account_id)
    .bind(message_id)
    .fetch_optional(&mut *conn)
    .await?;
    // Fehlt nur der Suchtext, ergänzt ihn `backfill_search_text` gleich nach dem Start.
    Ok(text.flatten())
}

/// Speichert den Text einer Mail. Gibt es die Mail lokal nicht (mehr), wird
/// nichts gespeichert und `false` zurückgegeben.
pub async fn store_message_body(
    db: impl SqliteExecutor<'_>,
    account_id: &str,
    message_id: &str,
    body: &MessageBody,
) -> sqlx::Result<bool> {
    let result = sqlx::query(
        "INSERT INTO message_body (account_id, message_id, content_type, content, search_text)
         SELECT ?1, ?2, ?3, ?4, ?5
         WHERE EXISTS (SELECT 1 FROM message WHERE account_id = ?1 AND id = ?2)
         ON CONFLICT (account_id, message_id) DO UPDATE SET
             content_type = excluded.content_type,
             content      = excluded.content,
             search_text  = excluded.search_text,
             fetched_at   = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')",
    )
    .bind(account_id)
    .bind(message_id)
    .bind(body.content_type.as_str())
    .bind(&body.content)
    .bind(search_text(body))
    .execute(db)
    .await?;
    Ok(result.rows_affected() > 0)
}

/// Merkt sich, ob eine Mail Anhänge hat.
pub async fn set_has_attachments(
    db: &Db,
    account_id: &str,
    message_id: &str,
    has_attachments: bool,
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE message SET has_attachments = ?3
         WHERE account_id = ?1 AND id = ?2 AND has_attachments IS NOT ?3",
    )
    .bind(account_id)
    .bind(message_id)
    .bind(has_attachments)
    .execute(db)
    .await?;
    Ok(())
}

/// Reiner Text eines Mailtexts für die Volltextsuche.
pub fn search_text(body: &MessageBody) -> String {
    match body.content_type {
        BodyType::Html => crate::text::html_to_text(&body.content),
        BodyType::Text => crate::text::collapse_whitespace(&body.content),
    }
}

/// Ergänzt den Suchtext für Texte, die vor der Volltextsuche gespeichert
/// wurden. Gibt die Zahl der ergänzten Texte zurück.
pub async fn backfill_search_text(db: &Db) -> sqlx::Result<usize> {
    let mut done = 0;
    loop {
        let rows = sqlx::query(
            "SELECT account_id, message_id, content_type, content FROM message_body
             WHERE search_text IS NULL LIMIT 100",
        )
        .fetch_all(db)
        .await?;
        if rows.is_empty() {
            return Ok(done);
        }
        let mut tx = begin_write(db).await?;
        for r in &rows {
            let content_type: String = r.try_get("content_type")?;
            let body = MessageBody {
                content_type: BodyType::parse(&content_type).unwrap_or(BodyType::Text),
                content: r.try_get("content")?,
            };
            sqlx::query(
                "UPDATE message_body SET search_text = ? WHERE account_id = ? AND message_id = ?",
            )
            .bind(search_text(&body))
            .bind(r.try_get::<String, _>("account_id")?)
            .bind(r.try_get::<String, _>("message_id")?)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        done += rows.len();
    }
}

// ---------- Suche ----------

/// Die Wörter einer Eingabe, nach denen sich suchen lässt.
pub fn search_words(input: &str) -> Vec<String> {
    input
        .split_whitespace()
        .map(|word| word.replace('"', ""))
        .filter(|word| word.chars().any(char::is_alphanumeric))
        .collect()
}

/// Abfrage für die Volltextsuche aus einer Eingabe: Jedes Wort muss
/// vorkommen, auch als Wortanfang. `None`, wenn nichts zu suchen bleibt.
pub fn fts_query(input: &str) -> Option<String> {
    let terms: Vec<String> = search_words(input)
        .iter()
        .map(|word| format!("\"{word}\"*"))
        .collect();
    (!terms.is_empty()).then(|| terms.join(" "))
}

/// Mails, die zur Abfrage `query` (siehe `fts_query`) passen, neueste zuerst.
pub async fn search_messages(
    db: &Db,
    account_id: &str,
    query: &str,
    limit: i64,
) -> sqlx::Result<Vec<Message>> {
    let rows = sqlx::query(concat!(
        "SELECT ",
        message_columns!(),
        " FROM message
         WHERE account_id = ?
           AND rowid IN (SELECT rowid FROM message_search WHERE message_search MATCH ?)
         ORDER BY received_at DESC, id DESC LIMIT ?"
    ))
    .bind(account_id)
    .bind(query)
    .bind(limit)
    .fetch_all(db)
    .await?;
    rows.iter().map(message_from_row).collect()
}

/// Mails von oder an eine der `addresses` (kleingeschrieben), neueste zuerst,
/// ohne Entwürfe, Gelöschtes und Junk. Der Volltextindex grenzt die Mails ein;
/// welche Adresse wirklich darin steht, prüft die Abfrage.
pub async fn person_messages(
    db: &Db,
    account_id: &str,
    addresses: &[String],
    limit: i64,
) -> sqlx::Result<Vec<Message>> {
    let phrases: Vec<String> = addresses
        .iter()
        .map(|a| format!("\"{}\"", a.replace('"', "")))
        .filter(|p| p.chars().any(char::is_alphanumeric))
        .collect();
    if phrases.is_empty() {
        return Ok(Vec::new());
    }
    let rows = sqlx::query(concat!(
        "SELECT ",
        message_columns!(),
        " FROM message m
         WHERE m.account_id = ?1 AND COALESCE(m.is_draft, 0) = 0
           AND m.rowid IN (SELECT rowid FROM message_search WHERE message_search MATCH ?2)
           AND m.folder_id NOT IN ",
        discarded_folders!(),
        "
           AND (lower(m.from_address) IN (SELECT value FROM json_each(?3))
                OR EXISTS (
                     SELECT 1
                     FROM json_each(json_array(
                              json(COALESCE(NULLIF(m.to_recipients, ''), '[]')),
                              json(COALESCE(NULLIF(m.cc_recipients, ''), '[]')))) l,
                          json_each(l.value) r
                     WHERE lower(json_extract(r.value, '$.address'))
                           IN (SELECT value FROM json_each(?3))))
         ORDER BY m.received_at DESC, m.id DESC LIMIT ?4"
    ))
    .bind(account_id)
    .bind(format!(
        "{{sender recipients}} : ({})",
        phrases.join(" OR ")
    ))
    .bind(serde_json::json!(addresses).to_string())
    .bind(limit)
    .fetch_all(db)
    .await?;
    rows.iter().map(message_from_row).collect()
}

/// Speichert von den Suchtreffern `found` die, die es lokal noch nicht gibt, und nennt
/// alle, wie sie jetzt lokal stehen. An den übrigen ändert sich nichts: Der Anbieter
/// hat sie vor einem Moment gelesen, und seither kann sie der Nutzer verschoben haben.
/// Kennt die Suche eine neue Mail vor dem Abgleich, warten die Regeln auch auf sie.
pub async fn store_found_messages(
    db: &Db,
    account_id: &str,
    found: &[Message],
) -> sqlx::Result<Vec<Message>> {
    let mut stored = Vec::with_capacity(found.len());
    let mut tx = begin_write(db).await?;
    for message in found {
        if !message_exists(&mut tx, account_id, &message.id).await? {
            upsert_synced_message(&mut tx, account_id, message).await?;
            mark_for_rules(&mut tx, account_id, &message.id).await?;
        }
        // Wird sie gerade endgültig gelöscht, gibt es sie lokal nicht mehr.
        stored.extend(find_message(&mut tx, account_id, &message.id).await?);
    }
    tx.commit().await?;
    Ok(stored)
}

/// Legt Mails für Tests ab, als kämen sie vom Abgleich.
#[cfg(test)]
pub async fn upsert_messages(db: &Db, account_id: &str, messages: &[Message]) -> sqlx::Result<()> {
    let mut tx = begin_write(db).await?;
    for message in messages {
        let known = message_exists(&mut tx, account_id, &message.id).await?;
        upsert_synced_message(&mut tx, account_id, message).await?;
        if !known {
            mark_for_rules(&mut tx, account_id, &message.id).await?;
        }
    }
    tx.commit().await
}

/// Die neuesten Mails eines Ordners, deren Text noch nicht gespeichert ist, höchstens `limit`
/// und ohne die in `skipped`. Mit `only_newest` nur die unter den neuesten `limit` Mails.
pub async fn messages_without_body(
    db: &Db,
    account_id: &str,
    folder_id: &str,
    limit: i64,
    only_newest: bool,
    skipped: &HashSet<String>,
) -> sqlx::Result<Vec<String>> {
    let skipped = serde_json::to_string(skipped).expect("IDs sind Text");
    sqlx::query_scalar(
        "SELECT m.id FROM message m
         WHERE m.account_id = ?1 AND m.folder_id = ?2
           AND NOT EXISTS (SELECT 1 FROM message_body b
                           WHERE b.account_id = ?1 AND b.message_id = m.id)
           AND m.id NOT IN (SELECT value FROM json_each(?4))
           AND (NOT ?5 OR m.id IN (SELECT id FROM message
                                   WHERE account_id = ?1 AND folder_id = ?2
                                   ORDER BY received_at DESC LIMIT ?3))
         ORDER BY m.received_at DESC LIMIT ?3",
    )
    .bind(account_id)
    .bind(folder_id)
    .bind(limit)
    .bind(skipped)
    .bind(only_newest)
    .fetch_all(db)
    .await
}

fn to_json<T: serde::Serialize>(value: &Option<T>) -> Option<String> {
    value.as_ref().map(|v| {
        serde_json::to_string(v).expect("Serialisierung einfacher Typen schlägt nicht fehl")
    })
}

fn from_json<T: serde::de::DeserializeOwned>(value: Option<String>) -> sqlx::Result<Option<T>> {
    value
        .map(|s| serde_json::from_str(&s).map_err(|e| sqlx::Error::Decode(Box::new(e))))
        .transpose()
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn with_folders() -> Db {
        let db = open_in_memory().await;
        upsert_account(&db, "acc-1", "alex@example.org", Some("Alex"))
            .await
            .unwrap();
        let mut conn = db.acquire().await.unwrap();
        for id in ["f-1", "f-2"] {
            let folder = MailFolder {
                id: id.into(),
                ..MailFolder::default()
            };
            upsert_folder(&mut conn, "acc-1", &folder).await.unwrap();
        }
        drop(conn);
        db
    }

    #[tokio::test]
    async fn well_known_role_moves_between_folders() {
        let db = with_folders().await;
        assert!(
            set_well_known_folder(&db, "acc-1", "inbox", "f-1")
                .await
                .unwrap()
        );
        assert!(
            set_well_known_folder(&db, "acc-1", "inbox", "f-2")
                .await
                .unwrap()
        );
        assert_eq!(
            well_known_folder(&db, "acc-1", "inbox")
                .await
                .unwrap()
                .as_deref(),
            Some("f-2")
        );
        assert!(
            !set_well_known_folder(&db, "acc-1", "inbox", "fehlt")
                .await
                .unwrap()
        );
    }

    #[tokio::test]
    async fn well_known_role_survives_delta_upsert() {
        let db = with_folders().await;
        set_well_known_folder(&db, "acc-1", "inbox", "f-1")
            .await
            .unwrap();
        let changed = MailFolder {
            id: "f-1".into(),
            unread_count: Some(3),
            ..MailFolder::default()
        };
        upsert_folder(&mut db.acquire().await.unwrap(), "acc-1", &changed)
            .await
            .unwrap();
        assert_eq!(
            well_known_folder(&db, "acc-1", "inbox")
                .await
                .unwrap()
                .as_deref(),
            Some("f-1")
        );
    }

    #[tokio::test]
    async fn folder_entries_carry_roles_and_role_can_be_cleared() {
        let db = with_folders().await;
        set_well_known_folder(&db, "acc-1", "archive", "f-2")
            .await
            .unwrap();
        let roles = |entries: Vec<FolderEntry>| {
            entries
                .into_iter()
                .map(|e| (e.folder.id, e.well_known_name))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            roles(list_folder_entries(&db, "acc-1").await.unwrap()),
            [("f-1".into(), None), ("f-2".into(), Some("archive".into()))]
        );
        clear_well_known_folder(&db, "acc-1", "archive")
            .await
            .unwrap();
        assert_eq!(
            roles(list_folder_entries(&db, "acc-1").await.unwrap()),
            [("f-1".into(), None), ("f-2".into(), None)]
        );
        assert!(folder_exists(&db, "acc-1", "f-1").await.unwrap());
        assert!(!folder_exists(&db, "acc-1", "fehlt").await.unwrap());
    }

    #[test]
    fn standard_folders_are_shown_in_the_language_of_the_app() {
        let shown = |role: Option<&str>, name: &str| {
            let entry = FolderEntry {
                folder: MailFolder {
                    display_name: Some(name.into()),
                    ..MailFolder::default()
                },
                well_known_name: role.map(str::to_owned),
            };
            entry.shown_name().unwrap().to_owned()
        };
        let folders = [
            (Some("inbox"), "Inbox"),
            (Some("drafts"), "Drafts"),
            (Some("sentitems"), "Sent"),
            (Some("outbox"), "Outbox"),
            (Some("archive"), "Archives"),
            (Some("junkemail"), "Spam"),
            (Some("deleteditems"), "Trash"),
            // Ein eigener Ordner heißt, wie ihn jemand genannt hat.
            (None, "Sent"),
        ];
        assert_eq!(
            folders.map(|(role, name)| shown(role, name)),
            [
                "Posteingang",
                "Entwürfe",
                "Gesendete Elemente",
                "Postausgang",
                "Archiv",
                "Junk-E-Mail",
                "Gelöschte Elemente",
                "Sent",
            ]
        );
        let _english = crate::texts::tests_support::in_english();
        assert_eq!(shown(Some("deleteditems"), "Papierkorb"), "Deleted Items");
    }

    /// Posteingang, Gesendete und Gelöschte mit drei Konversationen:
    /// - conv-a: Anfrage (Posteingang), Antwort (Gesendet), Rückfrage (Posteingang, ungelesen)
    /// - conv-b: eine Mail im Posteingang und eine gelöschte
    /// - ohne Konversations-ID: eine Mail im Posteingang
    async fn with_conversations() -> Db {
        let db = open_in_memory().await;
        upsert_account(&db, "acc-1", "alex@example.org", Some("Alex"))
            .await
            .unwrap();
        let mut conn = db.acquire().await.unwrap();
        for id in ["inbox", "sent", "trash"] {
            let folder = MailFolder {
                id: id.into(),
                ..MailFolder::default()
            };
            upsert_folder(&mut conn, "acc-1", &folder).await.unwrap();
        }
        drop(conn);
        set_well_known_folder(&db, "acc-1", "inbox", "inbox")
            .await
            .unwrap();
        set_well_known_folder(&db, "acc-1", "sentitems", "sent")
            .await
            .unwrap();
        set_well_known_folder(&db, "acc-1", "deleteditems", "trash")
            .await
            .unwrap();

        let mut conn = db.acquire().await.unwrap();
        let mail = |id: &str, folder: &str, conv: Option<&str>, at: &str, read: bool| Message {
            id: id.into(),
            folder_id: folder.into(),
            conversation_id: conv.map(Into::into),
            subject: Some(format!("Betreff {id}")),
            received_at: Some(at.into()),
            is_read: Some(read),
            has_attachments: Some(id == "a1"),
            flag_status: Some(
                if id == "b-trash" {
                    "flagged"
                } else {
                    "notFlagged"
                }
                .into(),
            ),
            ..Message::default()
        };
        for m in [
            mail("a1", "inbox", Some("conv-a"), "2026-12-01T08:00:00Z", true),
            mail("a2", "sent", Some("conv-a"), "2026-12-01T09:00:00Z", true),
            mail("a3", "inbox", Some("conv-a"), "2026-12-02T10:00:00Z", false),
            mail("b1", "inbox", Some("conv-b"), "2026-12-03T08:00:00Z", true),
            mail(
                "b-trash",
                "trash",
                Some("conv-b"),
                "2026-12-04T08:00:00Z",
                false,
            ),
            mail("solo", "inbox", None, "2026-11-30T08:00:00Z", false),
        ] {
            upsert_message(&mut conn, "acc-1", &m).await.unwrap();
        }
        drop(conn);
        db
    }

    fn summary(entries: &[ConversationEntry]) -> Vec<(&str, i64, i64, bool, bool)> {
        entries
            .iter()
            .map(|e| {
                (
                    e.latest.id.as_str(),
                    e.message_count,
                    e.unread_count,
                    e.has_attachments,
                    e.is_flagged,
                )
            })
            .collect()
    }

    fn ids(messages: &[Message]) -> Vec<&str> {
        messages.iter().map(|m| m.id.as_str()).collect()
    }

    #[tokio::test]
    async fn conversations_group_mails_across_folders() {
        let db = with_conversations().await;

        let inbox = list_conversations(&db, "acc-1", "inbox", 50).await.unwrap();

        // Neueste zuerst; conv-b ohne die gelöschte Mail, conv-a mit der Antwort aus Gesendet.
        assert_eq!(
            summary(&inbox),
            [
                ("b1", 1, 0, false, false),
                ("a3", 3, 1, true, false),
                ("solo", 1, 1, false, false),
            ]
        );
        assert_eq!(inbox[1].latest.subject.as_deref(), Some("Betreff a3"));
    }

    #[tokio::test]
    async fn conversations_show_the_newest_mail_of_the_folder() {
        let db = with_conversations().await;

        let sent = list_conversations(&db, "acc-1", "sent", 50).await.unwrap();

        assert_eq!(summary(&sent), [("a2", 3, 1, true, false)]);
    }

    #[tokio::test]
    async fn deleted_mails_count_only_in_the_deleted_folder() {
        let db = with_conversations().await;

        let trash = list_conversations(&db, "acc-1", "trash", 50).await.unwrap();

        assert_eq!(summary(&trash), [("b-trash", 2, 1, false, true)]);
    }

    #[tokio::test]
    async fn conversation_list_respects_limit() {
        let db = with_conversations().await;

        let inbox = list_conversations(&db, "acc-1", "inbox", 2).await.unwrap();

        assert_eq!(
            ids(&inbox.into_iter().map(|e| e.latest).collect::<Vec<_>>()),
            ["b1", "a3"]
        );
    }

    #[tokio::test]
    async fn conversation_messages_are_oldest_first() {
        let db = with_conversations().await;

        let thread = conversation_messages(&db, "acc-1", "inbox", "a3")
            .await
            .unwrap();
        assert_eq!(ids(&thread), ["a1", "a2", "a3"]);

        let from_sent = conversation_messages(&db, "acc-1", "sent", "a2")
            .await
            .unwrap();
        assert_eq!(ids(&from_sent), ["a1", "a2", "a3"]);
    }

    #[tokio::test]
    async fn conversation_messages_hide_deleted_mails_outside_the_trash() {
        let db = with_conversations().await;

        assert_eq!(
            ids(&conversation_messages(&db, "acc-1", "inbox", "b1")
                .await
                .unwrap()),
            ["b1"]
        );
        assert_eq!(
            ids(&conversation_messages(&db, "acc-1", "trash", "b-trash")
                .await
                .unwrap()),
            ["b1", "b-trash"]
        );
    }

    #[tokio::test]
    async fn mail_without_conversation_is_its_own_thread() {
        let db = with_conversations().await;

        assert_eq!(
            ids(&conversation_messages(&db, "acc-1", "inbox", "solo")
                .await
                .unwrap()),
            ["solo"]
        );
        assert!(
            conversation_messages(&db, "acc-1", "inbox", "fehlt")
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn fts_query_quotes_every_word_as_prefix() {
        assert_eq!(
            fts_query("  anna  Plan "),
            Some(r#""anna"* "Plan"*"#.into())
        );
        assert_eq!(
            fts_query(r#"a"b OR -x"#),
            Some(r#""ab"* "OR"* "-x"*"#.into())
        );
        assert_eq!(fts_query(" \" - "), None);
    }

    #[tokio::test]
    async fn search_finds_subject_sender_recipients_and_stored_text() {
        let db = with_conversations().await;
        let mut conn = db.acquire().await.unwrap();
        let mail = Message {
            id: "x1".into(),
            folder_id: "inbox".into(),
            subject: Some("Angebot Büromöbel".into()),
            from: Some(Recipient {
                name: Some("Jörg Krämer".into()),
                address: Some("joerg@moebel.example".into()),
            }),
            to_recipients: Some(vec![Recipient {
                name: Some("Alex".into()),
                address: Some("alex@example.org".into()),
            }]),
            received_at: Some("2026-12-05T08:00:00Z".into()),
            ..Message::default()
        };
        upsert_message(&mut conn, "acc-1", &mail).await.unwrap();
        drop(conn);
        let found = |q: &str| {
            let db = db.clone();
            let q = q.to_owned();
            async move {
                let query = fts_query(&q).unwrap();
                ids(&search_messages(&db, "acc-1", &query, 50).await.unwrap())
                    .into_iter()
                    .map(str::to_owned)
                    .collect::<Vec<_>>()
            }
        };

        assert_eq!(found("bueromoebel").await, Vec::<String>::new());
        assert_eq!(found("büro").await, ["x1"], "Wortanfang");
        assert_eq!(found("buromobel").await, ["x1"], "ohne Umlaute");
        assert_eq!(found("joerg").await, ["x1"], "Absenderadresse");
        assert_eq!(found("Kramer").await, ["x1"], "Absendername ohne Umlaut");
        assert_eq!(found("alex angebot").await, ["x1"], "Empfänger und Betreff");
        assert!(found("Tischplatte").await.is_empty());

        store_message_body(
            &db,
            "acc-1",
            "x1",
            &MessageBody {
                content_type: BodyType::Html,
                content: "<p>Die <b>Tischplatte</b> kommt im Januar.</p>".into(),
            },
        )
        .await
        .unwrap();
        assert_eq!(
            found("tischplatte januar").await,
            ["x1"],
            "gespeicherter Text"
        );

        // Eine Änderung aus dem Abgleich behält den Text im Suchindex.
        let mut conn = db.acquire().await.unwrap();
        let read = Message {
            id: "x1".into(),
            folder_id: "inbox".into(),
            is_read: Some(true),
            ..Message::default()
        };
        upsert_message(&mut conn, "acc-1", &read).await.unwrap();
        delete_message_in_folder(&mut conn, "acc-1", "inbox", "a1")
            .await
            .unwrap();
        drop(conn);
        assert_eq!(found("tischplatte").await, ["x1"]);
        assert_eq!(
            found("betreff").await,
            ["b-trash", "b1", "a3", "a2", "solo"],
            "gelöschte Mail nicht mehr im Index"
        );
    }

    #[tokio::test]
    async fn removing_account_also_empties_search_index_and_attachments() {
        let db = with_conversations().await;
        store_message_body(
            &db,
            "acc-1",
            "a1",
            &MessageBody {
                content_type: BodyType::Text,
                content: "vertraulich".into(),
            },
        )
        .await
        .unwrap();
        let draft = crate::model::DraftContent {
            subject: "Entwurf".into(),
            to: vec![],
            cc: vec![],
            bcc: vec![],
            body_html: String::new(),
        };
        save_draft(
            &db,
            "acc-1",
            "d-1",
            crate::model::ComposeKind::New,
            None,
            &draft,
        )
        .await
        .unwrap();
        add_attachment(
            &db,
            "acc-1",
            "d-1",
            "a-1",
            crate::model::FileInfo {
                name: "x.txt",
                content_type: "text/plain",
                content_id: None,
            },
            b"geheim",
        )
        .await
        .unwrap();
        let count = |sql: &'static str| {
            let db = db.clone();
            async move {
                sqlx::query_scalar::<_, i64>(sql)
                    .fetch_one(&db)
                    .await
                    .unwrap()
            }
        };
        assert!(count("SELECT count(*) FROM message_search").await > 0);

        remove_account(&db, "acc-1").await.unwrap();

        assert_eq!(count("SELECT count(*) FROM message_search").await, 0);
        assert_eq!(count("SELECT count(*) FROM outbox_attachment").await, 0);
        assert_eq!(count("SELECT count(*) FROM message_body").await, 0);
    }

    #[tokio::test]
    async fn removing_account_deletes_all_its_data() {
        let db = with_folders().await;
        assert_eq!(own_address(&db, "acc-1").await.unwrap(), "alex@example.org");
        remove_account(&db, "acc-1").await.unwrap();
        assert_eq!(get_account(&db, "acc-1").await.unwrap(), None);
        assert_eq!(own_address(&db, "acc-1").await.unwrap(), "");
        assert!(list_folders(&db, "acc-1").await.unwrap().is_empty());
    }

    /// Konten aus 0.4.0 (Datenbank Version 21) laufen nach dem Update weiter
    /// über Microsoft, geteilte Postfächer auch.
    #[tokio::test]
    async fn accounts_from_before_belong_to_microsoft() {
        let db = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        let all = sqlx::migrate!("./migrations");
        let mut before = sqlx::migrate!("./migrations");
        before.migrations.to_mut().retain(|m| m.version <= 21);
        before.run(&db).await.unwrap();
        sqlx::query(
            "INSERT INTO account (id, email, client_id, tenant)
             VALUES ('user-1', 'alex@example.org', '11111111-2222-3333-4444-555555555555', 'common')",
        )
        .execute(&db)
        .await
        .unwrap();
        insert_mailbox(&db, "shared-1", "user-1", "info@example.org")
            .await
            .unwrap();

        all.run(&db).await.unwrap();

        let accounts = list_accounts(&db).await.unwrap();
        let ids: Vec<_> = accounts.iter().map(|a| a.account.id.as_str()).collect();
        assert_eq!(ids, ["user-1", "shared-1"]);
        assert!(
            accounts
                .iter()
                .all(|a| a.provider == ProviderKind::Microsoft)
        );
        assert_eq!(accounts[0].registration.as_ref().unwrap().tenant, "common");
        assert_eq!(accounts[1].mailbox.as_ref().unwrap().owner_id, "user-1");
    }

    /// Konten jedes Anbieters aus der Zeit vor den Tabellen für Gmail (Datenbank Version 29)
    /// behalten Mails und Abgleichstand; niemandem fehlen dadurch ältere Mails.
    #[tokio::test]
    async fn accounts_of_every_provider_stay_when_gmail_arrives() {
        let db = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        let all = sqlx::migrate!("./migrations");
        let mut before = sqlx::migrate!("./migrations");
        before.migrations.to_mut().retain(|m| m.version <= 29);
        before.run(&db).await.unwrap();
        for (id, provider, state) in [
            (
                "user-1",
                "microsoft",
                "https://graph.example/delta?$deltatoken=1",
            ),
            ("imap-1", "imap", "7"),
            ("google-1", "google", ""),
        ] {
            for sql in [
                "INSERT INTO account (id, email, provider) VALUES (?1, ?1 || '@example.org', ?2)",
                "INSERT INTO mail_folder (account_id, id) SELECT ?1, 'inbox' WHERE ?2 <> 'google'",
                "INSERT INTO message (account_id, id, folder_id, subject)
                 SELECT ?1, 'm-1', 'inbox', 'Hallo' WHERE ?2 <> 'google'",
                "INSERT INTO sync_state (account_id, resource, delta_link)
                 SELECT ?1, 'messages:inbox', ?3 WHERE ?2 <> 'google'",
                "INSERT INTO sync_state (account_id, resource, delta_link)
                 VALUES (?1, 'mail_folders', ?3)",
            ] {
                sqlx::query(sql)
                    .bind(id)
                    .bind(provider)
                    .bind(state)
                    .execute(&db)
                    .await
                    .unwrap();
            }
        }
        let rows = async || {
            let states: Vec<(String, String, String)> = sqlx::query_as(
                "SELECT account_id, resource, delta_link FROM sync_state ORDER BY 1, 2",
            )
            .fetch_all(&db)
            .await
            .unwrap();
            let mails: Vec<(String, String, Option<String>)> =
                sqlx::query_as("SELECT account_id, id, subject FROM message ORDER BY 1, 2")
                    .fetch_all(&db)
                    .await
                    .unwrap();
            (states, mails)
        };
        let known = rows().await;
        assert_eq!((known.0.len(), known.1.len()), (5, 2));

        all.run(&db).await.unwrap();

        assert_eq!(rows().await, known);
        for id in ["user-1", "imap-1", "google-1"] {
            assert!(partly_synced_lists(&db, id).await.unwrap().is_empty());
            assert_eq!(gmail_history_id(&db, id).await.unwrap(), None);
            assert!(gmail_labels(&db, id).await.unwrap().is_empty());
        }
    }

    /// Konten aus 0.5.0 (Datenbank Version 28) bleiben bei ihrem Anbieter, und
    /// ein Google-Konto kommt dazu, ohne sie zu ändern.
    #[tokio::test]
    async fn known_accounts_stay_when_google_joins() {
        let db = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        let all = sqlx::migrate!("./migrations");
        let mut before = sqlx::migrate!("./migrations");
        before.migrations.to_mut().retain(|m| m.version <= 28);
        before.run(&db).await.unwrap();
        for sql in [
            "INSERT INTO account (id, email, client_id, tenant, signed_in_at)
             VALUES ('user-1', 'alex@example.org', '11111111-2222-3333-4444-555555555555',
                     'common', '2026-12-01T08:00:00.000Z')",
            "INSERT INTO account (id, email, provider, signed_in_at)
             VALUES ('imap-1', 'jana@example.org', 'imap', '2026-12-02T08:00:00.000Z')",
            "INSERT INTO imap_account (account_id, host, port, user_name, local_calendar)
             VALUES ('imap-1', 'imap.example.org', 993, 'jana', 1)",
        ] {
            sqlx::query(sql).execute(&db).await.unwrap();
        }

        all.run(&db).await.unwrap();

        let known = list_accounts(&db).await.unwrap();
        assert_eq!(known.len(), 2);
        assert_eq!(known[0].provider, ProviderKind::Microsoft);
        assert_eq!(known[0].registration.as_ref().unwrap().tenant, "common");
        assert_eq!(known[1].provider, ProviderKind::Imap);
        let server = known[1].mail_server.as_ref().unwrap();
        assert_eq!(server.host, "imap.example.org");
        assert!(known[1].local_calendar);
        assert!(known.iter().all(|a| a.google.is_none()));

        let account = Account {
            id: "google-42".into(),
            email: "kim@example.org".into(),
            display_name: None,
        };
        let mut grant = GoogleGrant {
            client_id: "1234567890-beispiel.apps.googleusercontent.com".into(),
            scopes: "openid email".into(),
        };
        upsert_google_account(&db, &account, &grant).await.unwrap();
        grant.scopes = "openid".into();
        upsert_google_account(&db, &account, &grant).await.unwrap();
        let accounts = list_accounts(&db).await.unwrap();
        assert_eq!(accounts[..2], known);
        assert_eq!(accounts[2].provider, ProviderKind::Google);
        assert_eq!(accounts[2].google, Some(grant));
        assert_eq!(accounts[2].registration, None);
        assert_eq!(accounts.len(), 3);
    }

    #[tokio::test]
    async fn accounts_keep_their_order_and_registration() {
        let db = open_in_memory().await;
        // Ein Konto von vor der Migration steht vorn, auch wenn seine ID hinten läge.
        sqlx::query("INSERT INTO account (id, email) VALUES ('z', 'z@example.org')")
            .execute(&db)
            .await
            .unwrap();
        upsert_account(&db, "b", "b@example.org", None)
            .await
            .unwrap();
        upsert_account(&db, "a", "a@example.org", None)
            .await
            .unwrap();
        // Eine erneute Anmeldung ändert die Adresse, nicht den Platz.
        upsert_account(&db, "b", "neu@example.org", Some("B"))
            .await
            .unwrap();
        let registration = Registration {
            client_id: "11111111-2222-3333-4444-555555555555".into(),
            tenant: "example.org".into(),
            own: true,
        };
        set_registration(&db, "b", &registration).await.unwrap();

        let accounts = list_accounts(&db).await.unwrap();
        let ids: Vec<_> = accounts.iter().map(|a| a.account.id.as_str()).collect();
        assert_eq!(ids, ["z", "b", "a"]);
        assert_eq!(accounts[1].account.email, "neu@example.org");
        assert_eq!(accounts[0].registration, None);
        assert_eq!(accounts[1].registration, Some(registration));

        remove_account(&db, "z").await.unwrap();
        let ids: Vec<_> = list_accounts(&db)
            .await
            .unwrap()
            .into_iter()
            .map(|a| a.account.id)
            .collect();
        assert_eq!(ids, ["b", "a"]);
    }
}
