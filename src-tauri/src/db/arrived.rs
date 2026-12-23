//! Was sich „Angekommen“ je Konto merkt: seit wann Mails dort erscheinen,
//! wohin Erledigtes ohne Archivordner geht und von Hand sortierte Absender.

use sqlx::Row;

use super::{Db, discarded_folders};

/// So weit reicht „Angekommen“ beim ersten Öffnen zurück.
const FIRST_DAYS: &str = "-7 days";

/// Ein von Hand sortierter Absender.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SenderGroup {
    /// Klein geschrieben.
    pub address: String,
    pub is_person: bool,
}

/// Ab wann empfangene Mails in „Angekommen“ stehen, UTC. Der erste Aufruf
/// legt den Zeitpunkt fest; danach bleibt er, damit nichts Unerledigtes
/// nach ein paar Tagen von selbst verschwindet.
pub async fn arrived_since(db: &Db, account_id: &str) -> sqlx::Result<String> {
    sqlx::query_scalar(
        "UPDATE account
         SET arrived_since = COALESCE(arrived_since, strftime('%Y-%m-%dT%H:%M:%SZ', 'now', ?))
         WHERE id = ? RETURNING arrived_since",
    )
    .bind(FIRST_DAYS)
    .bind(account_id)
    .fetch_one(db)
    .await
}

/// Gewählter Ordner für Erledigtes; `None`, wenn keiner gewählt ist oder es
/// ihn nicht mehr gibt, auch wenn er noch unter „Gelöschte Elemente“ liegt.
pub async fn done_folder(db: &Db, account_id: &str) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar(concat!(
        "SELECT f.id FROM account a
         JOIN mail_folder f ON f.account_id = a.id AND f.id = a.done_folder_id
         WHERE a.id = ?1 AND f.id NOT IN ",
        discarded_folders!()
    ))
    .bind(account_id)
    .fetch_optional(db)
    .await
}

pub async fn set_done_folder(db: &Db, account_id: &str, folder_id: &str) -> sqlx::Result<()> {
    sqlx::query("UPDATE account SET done_folder_id = ? WHERE id = ?")
        .bind(folder_id)
        .bind(account_id)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn sender_groups(db: &Db, account_id: &str) -> sqlx::Result<Vec<SenderGroup>> {
    let rows = sqlx::query(
        "SELECT address, is_person FROM sender_group WHERE account_id = ? ORDER BY address",
    )
    .bind(account_id)
    .fetch_all(db)
    .await?;
    rows.iter()
        .map(|r| {
            Ok(SenderGroup {
                address: r.try_get("address")?,
                is_person: r.try_get("is_person")?,
            })
        })
        .collect()
}

pub async fn set_sender_group(
    db: &Db,
    account_id: &str,
    address: &str,
    is_person: bool,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO sender_group (account_id, address, is_person) VALUES (?, ?, ?)
         ON CONFLICT (account_id, address) DO UPDATE SET is_person = excluded.is_person",
    )
    .bind(account_id)
    .bind(address.trim().to_lowercase())
    .bind(is_person)
    .execute(db)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::{open_in_memory, remove_account, upsert_account, upsert_folder};
    use super::*;
    use crate::model::MailFolder;

    const ACCOUNT: &str = "acc-1";

    async fn db() -> Db {
        let db = open_in_memory().await;
        upsert_account(&db, ACCOUNT, "alex@example.org", None)
            .await
            .unwrap();
        db
    }

    #[tokio::test]
    async fn start_is_a_week_ago_and_then_stays() {
        let db = db().await;
        let since = arrived_since(&db, ACCOUNT).await.unwrap();
        let days: f64 = sqlx::query_scalar("SELECT julianday('now') - julianday(?)")
            .bind(&since)
            .fetch_one(&db)
            .await
            .unwrap();
        assert!((days - 7.0).abs() < 0.01, "{since}");

        sqlx::query("UPDATE account SET arrived_since = '2026-01-02T03:04:05Z'")
            .execute(&db)
            .await
            .unwrap();
        // Eine neue Anmeldung am selben Konto ändert daran nichts.
        upsert_account(&db, ACCOUNT, "alex@example.org", Some("Alex"))
            .await
            .unwrap();
        assert_eq!(
            arrived_since(&db, ACCOUNT).await.unwrap(),
            "2026-01-02T03:04:05Z"
        );
    }

    #[tokio::test]
    async fn done_folder_must_still_exist() {
        let db = db().await;
        assert_eq!(done_folder(&db, ACCOUNT).await.unwrap(), None);
        set_done_folder(&db, ACCOUNT, "done").await.unwrap();
        assert_eq!(done_folder(&db, ACCOUNT).await.unwrap(), None);

        let folder = MailFolder {
            id: "done".into(),
            ..MailFolder::default()
        };
        let mut conn = db.acquire().await.unwrap();
        upsert_folder(&mut conn, ACCOUNT, &folder).await.unwrap();
        drop(conn);
        assert_eq!(
            done_folder(&db, ACCOUNT).await.unwrap().as_deref(),
            Some("done")
        );
    }

    #[tokio::test]
    async fn senders_are_kept_once_and_go_with_the_account() {
        let db = db().await;
        set_sender_group(&db, ACCOUNT, " Info@Example.org ", true)
            .await
            .unwrap();
        set_sender_group(&db, ACCOUNT, "info@example.org", false)
            .await
            .unwrap();
        assert_eq!(
            sender_groups(&db, ACCOUNT).await.unwrap(),
            [SenderGroup {
                address: "info@example.org".into(),
                is_person: false
            }]
        );
        remove_account(&db, ACCOUNT).await.unwrap();
        assert!(sender_groups(&db, ACCOUNT).await.unwrap().is_empty());
    }
}
