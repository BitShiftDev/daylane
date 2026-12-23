//! Geteilte Postfächer: Zeilen in `account`, die über die Anmeldung eines
//! anderen Kontos laufen (`shared_via`).

use serde::{Deserialize, Serialize};
use sqlx::Row;
use sqlx::sqlite::SqliteRow;

use super::{Db, begin_write};

/// Was Daylane mit einem geteilten Postfach von selbst tut. Am Anfang nichts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MailboxOptions {
    /// Neue Mails melden.
    pub notify: bool,
    /// Mails beim Öffnen als gelesen markieren.
    pub mark_read: bool,
    /// Regeln anwenden und vorschlagen.
    pub rules: bool,
    /// Unter „Alle Konten“ mitzeigen.
    #[serde(default)]
    pub joint: bool,
}

/// Wie ein geteiltes Postfach in der Datenbank steht.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredMailbox {
    /// Konto, über das es läuft.
    pub owner_id: String,
    pub options: MailboxOptions,
}

/// `None` beim eigenen Postfach eines Kontos.
pub(super) fn stored_mailbox(row: &SqliteRow) -> sqlx::Result<Option<StoredMailbox>> {
    let owner_id: Option<String> = row.try_get("shared_via")?;
    let Some(owner_id) = owner_id else {
        return Ok(None);
    };
    Ok(Some(StoredMailbox {
        owner_id,
        options: MailboxOptions {
            notify: row.try_get("mailbox_notify")?,
            mark_read: row.try_get("mailbox_mark_read")?,
            rules: row.try_get("mailbox_rules")?,
            joint: row.try_get("mailbox_joint")?,
        },
    }))
}

pub async fn insert_mailbox(db: &Db, id: &str, owner_id: &str, address: &str) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO account (id, email, shared_via, signed_in_at)
         VALUES (?, ?, ?, strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))",
    )
    .bind(id)
    .bind(address)
    .bind(owner_id)
    .execute(db)
    .await?;
    Ok(())
}

/// Speichert, was Daylane im Postfach von selbst tun darf. Schaltet jemand die
/// Regeln um, beginnen sie von vorn: Sie gelten dann für Mails, die nach dem
/// nächsten Abgleich kommen, nicht für die aus der Zeit, als sie aus waren.
pub async fn set_mailbox_options(db: &Db, id: &str, options: MailboxOptions) -> sqlx::Result<()> {
    let mut tx = begin_write(db).await?;
    let restarted = sqlx::query(
        "UPDATE account SET rules_since = NULL
         WHERE id = ? AND shared_via IS NOT NULL AND mailbox_rules <> ?",
    )
    .bind(id)
    .bind(options.rules)
    .execute(&mut *tx)
    .await?
    .rows_affected()
        > 0;
    if restarted {
        for sql in [
            "DELETE FROM rule_pending WHERE account_id = ?",
            "DELETE FROM rule_wait WHERE account_id = ?",
            "DELETE FROM rule_filing WHERE account_id = ?",
        ] {
            sqlx::query(sql).bind(id).execute(&mut *tx).await?;
        }
    }
    sqlx::query(
        "UPDATE account SET mailbox_notify = ?, mailbox_mark_read = ?, mailbox_rules = ?,
                            mailbox_joint = ?
         WHERE id = ? AND shared_via IS NOT NULL",
    )
    .bind(options.notify)
    .bind(options.mark_read)
    .bind(options.rules)
    .bind(options.joint)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await
}
