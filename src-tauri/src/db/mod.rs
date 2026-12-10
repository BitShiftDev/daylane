//! Lokale SQLite-Datenbank (sqlx): Verbindung, Migrationen, Lesen und Upserts.
//!
//! Schreibende Funktionen nehmen eine Verbindung, damit der Aufrufer sie in eine
//! Transaktion legen kann. Alle Schreibvorgänge sind wiederholbar: Dieselbe
//! Änderung zweimal anzuwenden ergibt denselben Stand.

use std::collections::HashSet;
use std::path::Path;

use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePool, SqlitePoolOptions};
use sqlx::{Row, SqliteConnection};

use crate::model::{Account, BodyType, MailFolder, Message, MessageBody, Recipient};

pub type Db = SqlitePool;

#[derive(Debug, thiserror::Error)]
pub enum DbError {
    #[error(transparent)]
    Sqlx(#[from] sqlx::Error),
    #[error(transparent)]
    Migrate(#[from] sqlx::migrate::MigrateError),
}

/// Öffnet die Datenbankdatei, legt sie bei Bedarf an und führt Migrationen aus.
pub async fn open(path: &Path) -> Result<Db, DbError> {
    let options = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .foreign_keys(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(4)
        .connect_with(options)
        .await?;
    sqlx::migrate!("./migrations").run(&pool).await?;
    Ok(pool)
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

pub async fn upsert_account(
    db: &Db,
    id: &str,
    email: &str,
    display_name: Option<&str>,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO account (id, email, display_name) VALUES (?, ?, ?)
         ON CONFLICT (id) DO UPDATE SET email = excluded.email, display_name = excluded.display_name",
    )
    .bind(id)
    .bind(email)
    .bind(display_name)
    .execute(db)
    .await?;
    Ok(())
}

/// Das angemeldete Konto. Version 1.0 kennt genau eins.
pub async fn current_account(db: &Db) -> sqlx::Result<Option<Account>> {
    let row = sqlx::query("SELECT id, email, display_name FROM account ORDER BY rowid LIMIT 1")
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

/// Entfernt ein Konto samt aller Daten (über `ON DELETE CASCADE`) und
/// überschreibt die frei gewordenen Seiten, damit nichts in der Datei zurückbleibt.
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

pub async fn set_delta_link(
    conn: &mut SqliteConnection,
    account_id: &str,
    resource: &str,
    delta_link: &str,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO sync_state (account_id, resource, delta_link) VALUES (?, ?, ?)
         ON CONFLICT (account_id, resource) DO UPDATE SET
             delta_link = excluded.delta_link,
             updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')",
    )
    .bind(account_id)
    .bind(resource)
    .bind(delta_link)
    .execute(&mut *conn)
    .await?;
    Ok(())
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

/// Weist einem Ordner eine Standardrolle wie `inbox` zu; ein bisheriger
/// Träger dieser Rolle verliert sie. Der Ordner muss schon abgeglichen sein.
pub async fn set_well_known_folder(
    db: &Db,
    account_id: &str,
    name: &str,
    folder_id: &str,
) -> sqlx::Result<bool> {
    let mut tx = db.begin().await?;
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

/// Eine Mail, gleich in welchem Ordner.
pub async fn get_message(
    db: &Db,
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
    .fetch_optional(db)
    .await?;
    row.as_ref().map(message_from_row).transpose()
}

/// Löscht eine Mail unabhängig vom Ordner, etwa wenn der Anbieter sie nicht mehr kennt.
pub async fn delete_message(db: &Db, account_id: &str, message_id: &str) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM message WHERE account_id = ? AND id = ?")
        .bind(account_id)
        .bind(message_id)
        .execute(db)
        .await?;
    Ok(())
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

/// Speichert den Text einer Mail. Gibt es die Mail lokal nicht (mehr), wird
/// nichts gespeichert und `false` zurückgegeben.
pub async fn store_message_body(
    db: &Db,
    account_id: &str,
    message_id: &str,
    body: &MessageBody,
) -> sqlx::Result<bool> {
    let result = sqlx::query(
        "INSERT INTO message_body (account_id, message_id, content_type, content)
         SELECT ?1, ?2, ?3, ?4
         WHERE EXISTS (SELECT 1 FROM message WHERE account_id = ?1 AND id = ?2)
         ON CONFLICT (account_id, message_id) DO UPDATE SET
             content_type = excluded.content_type,
             content      = excluded.content,
             fetched_at   = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')",
    )
    .bind(account_id)
    .bind(message_id)
    .bind(body.content_type.as_str())
    .bind(&body.content)
    .execute(db)
    .await?;
    Ok(result.rows_affected() > 0)
}

/// Die neuesten Mails eines Ordners, deren Text noch nicht gespeichert ist.
pub async fn messages_without_body(
    db: &Db,
    account_id: &str,
    folder_id: &str,
    limit: i64,
) -> sqlx::Result<Vec<String>> {
    sqlx::query_scalar(
        "SELECT m.id FROM message m
         WHERE m.account_id = ?1 AND m.folder_id = ?2
           AND NOT EXISTS (SELECT 1 FROM message_body b
                           WHERE b.account_id = m.account_id AND b.message_id = m.id)
         ORDER BY m.received_at DESC LIMIT ?3",
    )
    .bind(account_id)
    .bind(folder_id)
    .bind(limit)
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

    #[tokio::test]
    async fn removing_account_deletes_all_its_data() {
        let db = with_folders().await;
        assert_eq!(
            current_account(&db).await.unwrap().unwrap().email,
            "alex@example.org"
        );
        remove_account(&db, "acc-1").await.unwrap();
        assert_eq!(current_account(&db).await.unwrap(), None);
        assert!(list_folders(&db, "acc-1").await.unwrap().is_empty());
    }
}
