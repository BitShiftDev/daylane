//! Von Hand weggeräumte Mails (`rule_filing`) und abgelehnte Vorschläge
//! (`rule_declined`), die Grundlage für vorgeschlagene Regeln.

use sqlx::Row;

use super::{Db, begin_write, discarded_folders};

/// So lange zählt, was jemand von Hand weggeräumt hat.
const KEEP: &str = "-90 days";

/// Einmal von Hand aus dem Posteingang weggeräumt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Filing {
    /// Klein geschrieben.
    pub address: String,
    pub name: Option<String>,
    pub folder_id: String,
    pub unread: bool,
}

pub async fn insert_filings(db: &Db, account_id: &str, filings: &[Filing]) -> sqlx::Result<()> {
    let mut tx = begin_write(db).await?;
    for filing in filings {
        sqlx::query(
            "INSERT INTO rule_filing (account_id, address, name, folder_id, unread)
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(account_id)
        .bind(&filing.address)
        .bind(&filing.name)
        .bind(&filing.folder_id)
        .bind(filing.unread)
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query("DELETE FROM rule_filing WHERE at < strftime('%Y-%m-%dT%H:%M:%fZ', 'now', ?)")
        .bind(KEEP)
        .execute(&mut *tx)
        .await?;
    tx.commit().await
}

/// Vergisst den jüngsten Eintrag eines Absenders, etwa nach „Rückgängig“.
pub async fn forget_last_filing(db: &Db, account_id: &str, address: &str) -> sqlx::Result<()> {
    sqlx::query(
        "DELETE FROM rule_filing WHERE id =
             (SELECT MAX(id) FROM rule_filing WHERE account_id = ? AND address = ?)",
    )
    .bind(account_id)
    .bind(address)
    .execute(db)
    .await?;
    Ok(())
}

/// Vergisst alles über diese Absender.
pub async fn forget_filings(db: &Db, account_id: &str, addresses: &[&str]) -> sqlx::Result<()> {
    sqlx::query(
        "DELETE FROM rule_filing
         WHERE account_id = ? AND address IN (SELECT value FROM json_each(?))",
    )
    .bind(account_id)
    .bind(serde_json::json!(addresses).to_string())
    .execute(db)
    .await?;
    Ok(())
}

/// Vergisst alles Weggeräumte, wenn jemand die Vorschläge abschaltet.
pub async fn clear_filings(db: &Db) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM rule_filing").execute(db).await?;
    Ok(())
}

/// Was in der Frist weggeräumt wurde, neuestes zuerst, ohne Absender, für die
/// Vorschläge abgelehnt sind.
pub async fn filings(db: &Db, account_id: &str) -> sqlx::Result<Vec<Filing>> {
    let rows = sqlx::query(
        "SELECT address, name, folder_id, unread FROM rule_filing f
         WHERE account_id = ?1 AND at >= strftime('%Y-%m-%dT%H:%M:%fZ', 'now', ?2)
           AND NOT EXISTS (SELECT 1 FROM rule_declined d
                           WHERE d.account_id = ?1 AND d.address = f.address)
         ORDER BY id DESC",
    )
    .bind(account_id)
    .bind(KEEP)
    .fetch_all(db)
    .await?;
    rows.iter()
        .map(|r| {
            Ok(Filing {
                address: r.try_get("address")?,
                name: r.try_get("name")?,
                folder_id: r.try_get("folder_id")?,
                unread: r.try_get("unread")?,
            })
        })
        .collect()
}

/// Merkt sich, dass jemand für diesen Absender keine Regel will.
pub async fn decline_suggestion(db: &Db, account_id: &str, address: &str) -> sqlx::Result<()> {
    let address = address.trim().to_lowercase();
    sqlx::query(
        "INSERT INTO rule_declined (account_id, address) VALUES (?, ?) ON CONFLICT DO NOTHING",
    )
    .bind(account_id)
    .bind(&address)
    .execute(db)
    .await?;
    forget_filings(db, account_id, &[&address]).await
}

/// Eigener Ordner, in dem die meisten lokalen Mails dieses Absenders liegen;
/// `None`, wenn es keinen gibt. Posteingang, Archiv und andere Standardordner
/// zählen nicht.
pub async fn usual_folder(
    db: &Db,
    account_id: &str,
    address: &str,
) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar(concat!(
        "SELECT f.id FROM message m
         JOIN mail_folder f ON f.account_id = m.account_id AND f.id = m.folder_id
         WHERE m.account_id = ?1 AND lower(m.from_address) = lower(?2)
           AND f.well_known_name IS NULL AND f.id NOT IN ",
        discarded_folders!(),
        " GROUP BY f.id ORDER BY COUNT(*) DESC, MAX(m.received_at) DESC LIMIT 1"
    ))
    .bind(account_id)
    .bind(address.trim())
    .fetch_optional(db)
    .await
}
