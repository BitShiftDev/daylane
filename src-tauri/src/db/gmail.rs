//! Was Daylane sich zu einem Gmail-Postfach merkt: die Labels, welche Mail welche
//! trägt, und die Mails, die beim ersten Abgleich noch fehlen.

use std::collections::HashSet;

use serde_json::json;
use sqlx::SqliteConnection;

use super::{Db, begin_write};

/// Ein Label, wie Gmail es liefert.
#[derive(Debug, Clone, Default, PartialEq, Eq, sqlx::FromRow)]
pub struct GmailLabel {
    pub id: String,
    pub name: String,
    pub kind: Option<String>,
    pub list_visibility: Option<String>,
    pub message_visibility: Option<String>,
    pub text_color: Option<String>,
    pub background_color: Option<String>,
}

/// Alle Labels eines Kontos, nach ID.
pub async fn gmail_labels(db: &Db, account_id: &str) -> sqlx::Result<Vec<GmailLabel>> {
    sqlx::query_as(
        "SELECT id, name, kind, list_visibility, message_visibility, text_color, background_color
         FROM gmail_label WHERE account_id = ? ORDER BY id",
    )
    .bind(account_id)
    .fetch_all(db)
    .await
}

/// Übernimmt die vollständige Liste der Labels. Was darin fehlt, gibt es bei Gmail
/// nicht mehr; es verschwindet auch an den Mails.
pub async fn set_gmail_labels(
    db: &Db,
    account_id: &str,
    labels: &[GmailLabel],
) -> sqlx::Result<()> {
    let known = gmail_labels(db, account_id).await?;
    let gone = known
        .iter()
        .filter(|old| labels.iter().all(|l| l.id != old.id));
    let changed: Vec<_> = labels.iter().filter(|l| !known.contains(l)).collect();
    let gone: Vec<_> = gone.collect();
    if gone.is_empty() && changed.is_empty() {
        return Ok(());
    }
    let mut tx = begin_write(db).await?;
    for label in gone {
        for sql in [
            "DELETE FROM message_label WHERE account_id = ? AND label_id = ?",
            "DELETE FROM gmail_label WHERE account_id = ? AND id = ?",
        ] {
            sqlx::query(sql)
                .bind(account_id)
                .bind(&label.id)
                .execute(&mut *tx)
                .await?;
        }
    }
    for label in changed {
        sqlx::query(
            "INSERT INTO gmail_label
                 (account_id, id, name, kind, list_visibility, message_visibility,
                  text_color, background_color)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT (account_id, id) DO UPDATE SET
                 name = excluded.name, kind = excluded.kind,
                 list_visibility = excluded.list_visibility,
                 message_visibility = excluded.message_visibility,
                 text_color = excluded.text_color, background_color = excluded.background_color",
        )
        .bind(account_id)
        .bind(&label.id)
        .bind(&label.name)
        .bind(&label.kind)
        .bind(&label.list_visibility)
        .bind(&label.message_visibility)
        .bind(&label.text_color)
        .bind(&label.background_color)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await
}

/// Gibt einer Mail genau diese Labels.
pub(super) async fn set_message_labels(
    conn: &mut SqliteConnection,
    account_id: &str,
    message_id: &str,
    labels: &[String],
) -> sqlx::Result<()> {
    let labels = json!(labels).to_string();
    for sql in [
        "DELETE FROM message_label WHERE account_id = ?1 AND message_id = ?2
           AND label_id NOT IN (SELECT value FROM json_each(?3))",
        "INSERT OR IGNORE INTO message_label (account_id, message_id, label_id)
         SELECT ?1, ?2, value FROM json_each(?3)",
    ] {
        sqlx::query(sql)
            .bind(account_id)
            .bind(message_id)
            .bind(&labels)
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

#[cfg(test)]
pub async fn message_labels(db: &Db, account_id: &str, id: &str) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT label_id FROM message_label WHERE account_id = ? AND message_id = ? ORDER BY 1",
    )
    .bind(account_id)
    .bind(id)
    .fetch_all(db)
    .await
    .unwrap()
}

pub async fn gmail_history_id(db: &Db, account_id: &str) -> sqlx::Result<Option<String>> {
    let id = sqlx::query_scalar("SELECT gmail_history_id FROM account WHERE id = ?")
        .bind(account_id)
        .fetch_optional(db)
        .await?;
    Ok(id.flatten())
}

/// Merkt sich den Stand des Postfachs, aber nur den ersten.
pub async fn set_first_gmail_history_id(
    db: &Db,
    account_id: &str,
    history_id: &str,
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE account SET gmail_history_id = ? WHERE id = ? AND gmail_history_id IS NULL",
    )
    .bind(history_id)
    .bind(account_id)
    .execute(db)
    .await?;
    Ok(())
}

// ---------- Fehlende Mails ----------

/// Eine Mail, die in der Liste eines Ordners stand und noch zu holen ist.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct MissingMail {
    #[sqlx(rename = "message_id")]
    pub id: String,
    pub has_attachments: bool,
    /// Sie kam nach dem ersten Abgleich an.
    pub is_new: bool,
}

/// Welche von `ids` schon gespeichert sind, gleich an welchem Platz, oder im Ordner
/// `folder_id` als fehlend vermerkt.
pub async fn known_gmail_messages(
    db: &Db,
    account_id: &str,
    folder_id: &str,
    ids: &[String],
) -> sqlx::Result<HashSet<String>> {
    let known: Vec<String> = sqlx::query_scalar(
        "SELECT j.value FROM json_each(?3) j
         WHERE EXISTS (SELECT 1 FROM message WHERE account_id = ?1 AND id = j.value)
            OR EXISTS (SELECT 1 FROM gmail_missing
                       WHERE account_id = ?1 AND folder_id = ?2 AND message_id = j.value)",
    )
    .bind(account_id)
    .bind(folder_id)
    .bind(json!(ids).to_string())
    .fetch_all(db)
    .await?;
    Ok(known.into_iter().collect())
}

/// Vermerkt fehlende Mails in dieser Reihenfolge, alle oder keine.
pub async fn add_missing_mail(
    db: &Db,
    account_id: &str,
    folder_id: &str,
    mails: &[MissingMail],
) -> sqlx::Result<()> {
    if mails.is_empty() {
        return Ok(());
    }
    let mut tx = begin_write(db).await?;
    for mail in mails {
        sqlx::query(
            "INSERT OR IGNORE INTO gmail_missing
                 (account_id, folder_id, message_id, has_attachments, is_new)
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(account_id)
        .bind(folder_id)
        .bind(&mail.id)
        .bind(mail.has_attachments)
        .bind(mail.is_new)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await
}

/// Vergisst die Vermerke zu Mails, die es inzwischen lokal gibt.
pub async fn tidy_missing_mail(db: &Db, account_id: &str, folder_id: &str) -> sqlx::Result<()> {
    sqlx::query(
        "DELETE FROM gmail_missing WHERE account_id = ?1 AND folder_id = ?2
           AND EXISTS (SELECT 1 FROM message
                       WHERE account_id = ?1 AND id = gmail_missing.message_id)",
    )
    .bind(account_id)
    .bind(folder_id)
    .execute(db)
    .await?;
    Ok(())
}

/// Die nächsten fehlenden Mails: neue oder, wenn es keine gibt, ältere.
pub async fn next_missing_mail(
    db: &Db,
    account_id: &str,
    folder_id: &str,
    limit: u32,
) -> sqlx::Result<Vec<MissingMail>> {
    sqlx::query_as(
        "SELECT message_id, has_attachments, is_new FROM gmail_missing
         WHERE account_id = ?1 AND folder_id = ?2 AND is_unreadable = 0
           AND is_new = (SELECT MAX(is_new) FROM gmail_missing
                         WHERE account_id = ?1 AND folder_id = ?2 AND is_unreadable = 0)
         ORDER BY position LIMIT ?3",
    )
    .bind(account_id)
    .bind(folder_id)
    .bind(limit)
    .fetch_all(db)
    .await
}

pub async fn count_missing_mail(db: &Db, account_id: &str, folder_id: &str) -> sqlx::Result<usize> {
    let count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM gmail_missing
         WHERE account_id = ? AND folder_id = ? AND is_unreadable = 0",
    )
    .bind(account_id)
    .bind(folder_id)
    .fetch_one(db)
    .await?;
    Ok(usize::try_from(count).unwrap_or_default())
}

/// Die Mail gibt es bei Gmail nicht mehr.
pub async fn forget_missing_mail(db: &Db, account_id: &str, id: &str) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM gmail_missing WHERE account_id = ? AND message_id = ?")
        .bind(account_id)
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

/// Mit der Antwort zu dieser Mail lässt sich nichts anfangen; sie bleibt weg.
pub async fn skip_missing_mail(db: &Db, account_id: &str, id: &str) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE gmail_missing SET is_unreadable = 1 WHERE account_id = ? AND message_id = ?",
    )
    .bind(account_id)
    .bind(id)
    .execute(db)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::{
        delete_message, open_in_memory, remove_account, upsert_account, upsert_messages,
    };
    use super::*;
    use crate::model::Message;

    const ACCOUNT: &str = "google-1";

    async fn db() -> Db {
        let db = open_in_memory().await;
        for id in [ACCOUNT, "google-2"] {
            let email = format!("{id}@example.org");
            upsert_account(&db, id, &email, None).await.unwrap();
        }
        db
    }

    fn label(id: &str, name: &str) -> GmailLabel {
        GmailLabel {
            id: id.into(),
            name: name.into(),
            ..GmailLabel::default()
        }
    }

    fn mail(id: &str, labels: &[&str]) -> Message {
        Message {
            id: id.into(),
            folder_id: "INBOX".into(),
            labels: Some(labels.iter().map(|l| (*l).to_owned()).collect()),
            ..Message::default()
        }
    }

    async fn count(db: &Db, table: &'static str) -> i64 {
        let sql = format!("SELECT COUNT(*) FROM {table}");
        let query = sqlx::query_scalar(sqlx::AssertSqlSafe(sql));
        query.fetch_one(db).await.unwrap()
    }

    #[tokio::test]
    async fn labels_follow_gmail_and_leave_with_mail_and_account() {
        let db = db().await;
        let first = [label("INBOX", "INBOX"), label("Label_1", "Verein")];
        set_gmail_labels(&db, ACCOUNT, &first).await.unwrap();
        set_gmail_labels(&db, "google-2", &first).await.unwrap();
        // `Label_9` kennt der Abgleich noch nicht.
        let mails = [
            mail("m-1", &["INBOX", "Label_1", "Label_9"]),
            mail("m-2", &["Label_1"]),
        ];
        for account in [ACCOUNT, "google-2"] {
            upsert_messages(&db, account, &mails).await.unwrap();
        }
        assert_eq!(
            message_labels(&db, ACCOUNT, "m-1").await,
            ["INBOX", "Label_1", "Label_9"]
        );

        let renamed = [label("INBOX", "INBOX"), label("Label_1", "Chor")];
        set_gmail_labels(&db, ACCOUNT, &renamed).await.unwrap();
        assert_eq!(gmail_labels(&db, ACCOUNT).await.unwrap(), renamed);
        assert_eq!(message_labels(&db, ACCOUNT, "m-2").await, ["Label_1"]);

        set_gmail_labels(&db, ACCOUNT, &renamed[..1]).await.unwrap();
        assert_eq!(
            message_labels(&db, ACCOUNT, "m-1").await,
            ["INBOX", "Label_9"]
        );
        assert_eq!(gmail_labels(&db, "google-2").await.unwrap(), first);
        assert_eq!(message_labels(&db, "google-2", "m-2").await, ["Label_1"]);

        let changed = [mail("m-1", &["UNREAD"])];
        upsert_messages(&db, ACCOUNT, &changed).await.unwrap();
        assert_eq!(message_labels(&db, ACCOUNT, "m-1").await, ["UNREAD"]);
        // Ohne Angabe bleiben sie.
        let unknown = Message {
            labels: None,
            ..mail("m-1", &[])
        };
        upsert_messages(&db, ACCOUNT, &[unknown]).await.unwrap();
        assert_eq!(message_labels(&db, ACCOUNT, "m-1").await, ["UNREAD"]);

        delete_message(&db, ACCOUNT, "m-1").await.unwrap();
        assert!(message_labels(&db, ACCOUNT, "m-1").await.is_empty());
        remove_account(&db, "google-2").await.unwrap();
        assert_eq!(count(&db, "message_label").await, 0);
        assert_eq!(count(&db, "gmail_label").await, 1);
    }

    #[tokio::test]
    async fn new_mail_goes_before_older() {
        let db = db().await;
        let missing = |id: &str, is_new| MissingMail {
            id: id.into(),
            has_attachments: false,
            is_new,
        };
        let older = [
            missing("a-3", false),
            missing("a-2", false),
            missing("a-1", false),
        ];
        add_missing_mail(&db, ACCOUNT, "INBOX", &older)
            .await
            .unwrap();
        add_missing_mail(&db, ACCOUNT, "SENT", &older[..1])
            .await
            .unwrap();
        let next = async || {
            let next = next_missing_mail(&db, ACCOUNT, "INBOX", 2).await.unwrap();
            next.into_iter().map(|m| m.id).collect::<Vec<_>>()
        };
        assert_eq!(next().await, ["a-3", "a-2"]);
        add_missing_mail(
            &db,
            ACCOUNT,
            "INBOX",
            &[missing("b-1", true), older[0].clone()],
        )
        .await
        .unwrap();
        assert_eq!(next().await, ["b-1"]);
        skip_missing_mail(&db, ACCOUNT, "b-1").await.unwrap();
        assert_eq!(next().await, ["a-3", "a-2"]);

        upsert_messages(&db, ACCOUNT, &[mail("a-3", &[])])
            .await
            .unwrap();
        tidy_missing_mail(&db, ACCOUNT, "INBOX").await.unwrap();
        forget_missing_mail(&db, ACCOUNT, "a-2").await.unwrap();
        assert_eq!(next().await, ["a-1"]);
        assert_eq!(count_missing_mail(&db, ACCOUNT, "INBOX").await.unwrap(), 1);

        let ids: Vec<String> = ["a-3", "b-1", "a-1", "c-1"].map(str::to_owned).into();
        let known = known_gmail_messages(&db, ACCOUNT, "INBOX", &ids)
            .await
            .unwrap();
        assert_eq!(known.len(), 3, "{known:?}");
        assert!(!known.contains("c-1"));
    }

    #[tokio::test]
    async fn only_the_first_state_of_the_mailbox_counts() {
        let db = db().await;
        assert_eq!(gmail_history_id(&db, ACCOUNT).await.unwrap(), None);
        for id in ["100", "200"] {
            set_first_gmail_history_id(&db, ACCOUNT, id).await.unwrap();
        }
        let stored = gmail_history_id(&db, ACCOUNT).await.unwrap();
        assert_eq!(stored.as_deref(), Some("100"));
        assert_eq!(gmail_history_id(&db, "google-2").await.unwrap(), None);
    }
}
