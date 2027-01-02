//! Mail-Regeln (`mail_rule`), die neuen Mails, die sie noch nicht gesehen haben
//! (`rule_pending`), und die, auf die eine Regel mit Wartezeit noch wartet
//! (`rule_wait`).

use sqlx::{Row, SqliteConnection};

use super::gmail::MISSED_MAIL;
use super::{CHANGED_MAIL, Db, begin_write, is_gmail, messages_resource};
use crate::civil;
use crate::rules::{Definition, Rule, Wait};

/// So viel älter als die neueste bekannte Mail darf eine unbekannte sein, um
/// noch als neu zu gelten; Mails treffen nicht genau in ihrer Reihenfolge ein.
const LATE_ARRIVAL: &str = "-1 hour";

/// Alle Regeln in ihrer Reihenfolge.
pub async fn mail_rules(db: &Db, account_id: &str) -> sqlx::Result<Vec<Rule>> {
    let rows = sqlx::query(
        "SELECT id, name, enabled, definition FROM mail_rule
         WHERE account_id = ? ORDER BY position, id",
    )
    .bind(account_id)
    .fetch_all(db)
    .await?;
    rows.iter()
        .map(|r| {
            Ok(Rule {
                id: r.try_get("id")?,
                name: r.try_get("name")?,
                enabled: r.try_get("enabled")?,
                definition: Definition::parse(r.try_get("definition")?),
            })
        })
        .collect()
}

/// Legt eine Regel am Ende der Reihenfolge an.
pub async fn insert_mail_rule(
    db: &Db,
    account_id: &str,
    id: &str,
    name: &str,
    definition: &Definition,
) -> sqlx::Result<()> {
    let rule = NewRule {
        id: id.to_owned(),
        name: name.to_owned(),
        enabled: true,
        definition: definition.clone(),
    };
    insert_mail_rules(db, account_id, &[rule]).await
}

/// Eine Regel, die es noch nicht gibt.
#[derive(Debug, Clone)]
pub struct NewRule {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub definition: Definition,
}

/// Legt Regeln in dieser Folge am Ende der Reihenfolge an, alle oder keine.
pub async fn insert_mail_rules(db: &Db, account_id: &str, rules: &[NewRule]) -> sqlx::Result<()> {
    let mut tx = begin_write(db).await?;
    for rule in rules {
        sqlx::query(
            "INSERT INTO mail_rule (account_id, id, position, name, enabled, definition)
             SELECT ?1, ?2, COALESCE(MAX(position), 0) + 1, ?3, ?4, ?5
             FROM mail_rule WHERE account_id = ?1",
        )
        .bind(account_id)
        .bind(&rule.id)
        .bind(&rule.name)
        .bind(rule.enabled)
        .bind(to_json(&rule.definition)?)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await
}

/// Ändert Name und Inhalt; Platz und Pause bleiben. `false`, wenn es die Regel nicht gibt.
pub async fn update_mail_rule(
    db: &Db,
    account_id: &str,
    id: &str,
    name: &str,
    definition: &Definition,
) -> sqlx::Result<bool> {
    let result = sqlx::query(
        "UPDATE mail_rule SET name = ?, definition = ? WHERE account_id = ? AND id = ?",
    )
    .bind(name)
    .bind(to_json(definition)?)
    .bind(account_id)
    .bind(id)
    .execute(db)
    .await?;
    if definition.wait.is_none() {
        // Sonst griffe sie nach diesen Mails, falls sie später wieder wartet.
        sqlx::query("DELETE FROM rule_wait WHERE account_id = ? AND rule_id = ?")
            .bind(account_id)
            .bind(id)
            .execute(db)
            .await?;
    }
    Ok(result.rows_affected() > 0)
}

pub async fn enable_mail_rule(
    db: &Db,
    account_id: &str,
    id: &str,
    enabled: bool,
) -> sqlx::Result<bool> {
    let result = sqlx::query("UPDATE mail_rule SET enabled = ? WHERE account_id = ? AND id = ?")
        .bind(enabled)
        .bind(account_id)
        .bind(id)
        .execute(db)
        .await?;
    Ok(result.rows_affected() > 0)
}

pub async fn delete_mail_rule(db: &Db, account_id: &str, id: &str) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM mail_rule WHERE account_id = ? AND id = ?")
        .bind(account_id)
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

/// Bringt die Regeln in die Reihenfolge von `ids`. Regeln, die darin fehlen,
/// behalten ihren Platz untereinander und folgen am Ende.
pub async fn order_mail_rules(db: &Db, account_id: &str, ids: &[String]) -> sqlx::Result<()> {
    sqlx::query(
        "WITH wanted AS (SELECT value AS id, key AS n FROM json_each(?2)),
         ranked AS (
             SELECT r.id, ROW_NUMBER() OVER (ORDER BY w.n IS NULL, w.n, r.position, r.id) AS n
             FROM mail_rule r LEFT JOIN wanted w ON w.id = r.id
             WHERE r.account_id = ?1
         )
         UPDATE mail_rule SET position = (SELECT n FROM ranked WHERE ranked.id = mail_rule.id)
         WHERE account_id = ?1",
    )
    .bind(account_id)
    .bind(serde_json::json!(ids).to_string())
    .execute(db)
    .await?;
    Ok(())
}

/// Merkt eine gerade angelegte Mail für die Regeln vor, wenn sie im
/// Posteingang liegt und wirklich neu ist (siehe `advance_rules_since`).
pub async fn mark_for_rules(
    conn: &mut SqliteConnection,
    account_id: &str,
    message_id: &str,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO rule_pending (account_id, message_id)
         SELECT m.account_id, m.id
         FROM message m
         JOIN account a ON a.id = m.account_id
         JOIN mail_folder f ON f.account_id = m.account_id AND f.id = m.folder_id
         WHERE m.account_id = ? AND m.id = ?
           AND f.well_known_name = 'inbox'
           AND COALESCE(m.is_draft, 0) = 0
           AND (a.rules_since = ''
                OR julianday(m.received_at) >= julianday(a.rules_since, ?))
         ON CONFLICT DO NOTHING",
    )
    .bind(account_id)
    .bind(message_id)
    .bind(LATE_ARRIVAL)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Merkt eine Mail von Gmail vor, die über eine Liste oder die Suche kam statt über die
/// Änderungen am Postfach, wenn diese gerade nicht weit genug zurückreichen
/// (`MISSED_MAIL`): Dann zeigt nur ihr Alter, ob sie neu ist. Gibt zurück, ob es so war.
pub async fn mark_missed_for_rules(
    conn: &mut SqliteConnection,
    account_id: &str,
    message_id: &str,
) -> sqlx::Result<bool> {
    let misses_mail: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM sync_state WHERE account_id = ? AND resource = ?)",
    )
    .bind(account_id)
    .bind(MISSED_MAIL)
    .fetch_one(&mut *conn)
    .await?;
    if misses_mail {
        mark_for_rules(conn, account_id, message_id).await?;
    }
    Ok(misses_mail)
}

/// Ob eine Mail, die gerade ankam, auch ihrem Alter nach neu ist. Nachträglich importierte
/// behalten ihr altes Datum. Solange keine Regel lief, gibt es nichts zum Vergleichen.
pub async fn is_recent(
    conn: &mut SqliteConnection,
    account_id: &str,
    received_at: Option<&str>,
) -> sqlx::Result<bool> {
    sqlx::query_scalar(
        "SELECT COALESCE(julianday(?) >= julianday(rules_since, ?), 1)
         FROM account WHERE id = ?",
    )
    .bind(received_at)
    .bind(LATE_ARRIVAL)
    .bind(account_id)
    .fetch_one(&mut *conn)
    .await
}

/// Nach einem vollständigen Abgleich des Posteingangs: Was von nun an kommt
/// und jünger ist als seine neueste Mail, ist neu. So räumen weder der erste
/// Abgleich noch ein Neuabgleich den Bestand um. Es gilt die Zeit des
/// Anbieters; die eigene Uhr deckelt nur Mails aus der Zukunft.
///
/// Gmail bringt neue Mails in Abschnitten, die neuesten zuerst. Solange welche fehlen, bleibt die
/// Grenze stehen, sonst wären die übrigen zu alt. Beim ersten Mal gilt das nicht: Was dann
/// noch fehlt, gehört zum Bestand.
pub async fn advance_rules_since(db: &Db, account_id: &str, inbox_id: &str) -> sqlx::Result<()> {
    let mut tx = begin_write(db).await?;
    if is_gmail(&mut tx, account_id).await? {
        if has_every_inbox_mail(&mut tx, account_id, inbox_id).await? {
            sqlx::query("DELETE FROM sync_state WHERE account_id = ? AND resource = ?")
                .bind(account_id)
                .bind(MISSED_MAIL)
                .execute(&mut *tx)
                .await?;
        }
        if begin_gmail_rules(&mut tx, account_id).await?
            || lacks_new_mail(&mut tx, account_id).await?
        {
            return tx.commit().await;
        }
    }
    sqlx::query(
        "UPDATE account SET rules_since = MAX(
             COALESCE(rules_since, ''),
             COALESCE((SELECT MAX(received_at) FROM message
                       WHERE account_id = ?1 AND folder_id = ?2
                         AND received_at <= strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '+1 day')), ''))
         WHERE id = ?1",
    )
    .bind(account_id)
    .bind(inbox_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await
}

/// Die erste Grenze bei Gmail. Was schon da ist oder vom Bestand noch fehlt, zählt nicht, auch
/// nicht das aus der letzten Stunde; deshalb liegt sie um den Spielraum für späte Mails höher. Es
/// gilt die neueste Mail des ganzen Kontos, denn ein Import kann auch in einen aufgeräumten
/// Posteingang alte Mails legen. In einem leeren Konto hilft nur die eigene Uhr. Gibt es die
/// Grenze schon, geschieht nichts und die Antwort ist `false`.
async fn begin_gmail_rules(conn: &mut SqliteConnection, account_id: &str) -> sqlx::Result<bool> {
    let begun = sqlx::query(
        "UPDATE account SET rules_since = COALESCE(
             (SELECT strftime('%Y-%m-%dT%H:%M:%SZ', MAX(received_at), '+1 hour') FROM message
              WHERE account_id = ?1
                AND received_at <= strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '+1 day')),
             strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-1 day'))
         WHERE id = ?1 AND rules_since IS NULL",
    )
    .bind(account_id)
    .execute(&mut *conn)
    .await?;
    Ok(begun.rows_affected() > 0)
}

/// Ob die Liste des Posteingangs bei Gmail ganz gelesen und jede Mail darauf geholt ist.
async fn has_every_inbox_mail(
    conn: &mut SqliteConnection,
    account_id: &str,
    inbox_id: &str,
) -> sqlx::Result<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM sync_state
                        WHERE account_id = ?1 AND resource = ?2 AND is_partial = 0)
            AND NOT EXISTS (SELECT 1 FROM gmail_missing
                            WHERE account_id = ?1 AND folder_id = ?3 AND is_unreadable = 0)",
    )
    .bind(account_id)
    .bind(messages_resource(inbox_id))
    .bind(CHANGED_MAIL)
    .fetch_one(&mut *conn)
    .await
}

/// Ob bei Gmail noch Mails zu holen sind, die jünger sein können als die Grenze.
async fn lacks_new_mail(conn: &mut SqliteConnection, account_id: &str) -> sqlx::Result<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM gmail_missing
                        WHERE account_id = ?1 AND folder_id = ?2
                          AND is_new = 1 AND is_unreadable = 0)
             OR EXISTS (SELECT 1 FROM sync_state WHERE account_id = ?1 AND resource = ?3)",
    )
    .bind(account_id)
    .bind(CHANGED_MAIL)
    .bind(MISSED_MAIL)
    .fetch_one(&mut *conn)
    .await
}

/// Mails, die auf die Regeln warten, älteste zuerst.
pub async fn messages_for_rules(db: &Db, account_id: &str) -> sqlx::Result<Vec<String>> {
    sqlx::query_scalar(
        "SELECT p.message_id FROM rule_pending p
         JOIN message m ON m.account_id = p.account_id AND m.id = p.message_id
         WHERE p.account_id = ? ORDER BY m.received_at, m.id",
    )
    .bind(account_id)
    .fetch_all(db)
    .await
}

/// Nimmt die Vormerkung weg.
pub async fn unmark_for_rules(
    conn: &mut SqliteConnection,
    account_id: &str,
    message_id: &str,
) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM rule_pending WHERE account_id = ? AND message_id = ?")
        .bind(account_id)
        .bind(message_id)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

/// Merkt vor, dass die Regel sich die Mail nach ihrer Wartezeit ansieht.
pub async fn insert_rule_wait(
    conn: &mut SqliteConnection,
    account_id: &str,
    message_id: &str,
    rule_id: &str,
) -> sqlx::Result<()> {
    // Die Regel kann seit dem Laden gelöscht worden sein.
    sqlx::query(
        "INSERT INTO rule_wait (account_id, message_id, rule_id)
         SELECT ?1, ?2, ?3
         WHERE EXISTS (SELECT 1 FROM mail_rule WHERE account_id = ?1 AND id = ?3)
         ON CONFLICT DO NOTHING",
    )
    .bind(account_id)
    .bind(message_id)
    .bind(rule_id)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

pub async fn delete_rule_wait(
    conn: &mut SqliteConnection,
    account_id: &str,
    message_id: &str,
    rule_id: &str,
) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM rule_wait WHERE account_id = ? AND message_id = ? AND rule_id = ?")
        .bind(account_id)
        .bind(message_id)
        .bind(rule_id)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

/// Vergisst Mails, die nicht mehr im Posteingang liegen, und sagt, ob noch
/// eine Regel auf Mails wartet. Wer eine Mail zurücklegt, behält sie so.
pub async fn tidy_rule_waits(db: &Db, account_id: &str) -> sqlx::Result<bool> {
    sqlx::query(
        "DELETE FROM rule_wait WHERE account_id = ?1 AND NOT EXISTS (
             SELECT 1 FROM message m
             JOIN mail_folder f ON f.account_id = m.account_id AND f.id = m.folder_id
             WHERE m.account_id = ?1 AND m.id = rule_wait.message_id
               AND f.well_known_name = 'inbox')",
    )
    .bind(account_id)
    .execute(db)
    .await?;
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM rule_wait WHERE account_id = ?)")
        .bind(account_id)
        .fetch_one(db)
        .await
}

/// Mails, bei denen die Wartezeit der Regel zu `now` vorbei ist, älteste
/// zuerst. Gekennzeichnete, eingeplante und je nach Regel ungelesene warten weiter.
pub async fn overdue_for_rule(
    db: &Db,
    account_id: &str,
    rule_id: &str,
    wait: Wait,
    now: i64,
) -> sqlx::Result<Vec<String>> {
    sqlx::query_scalar(
        "SELECT m.id FROM rule_wait w
         JOIN message m ON m.account_id = w.account_id AND m.id = w.message_id
         WHERE w.account_id = ?1 AND w.rule_id = ?2
           AND julianday(m.received_at) <= julianday(?3)
           AND (?4 = 0 OR COALESCE(m.is_read, 1) = 1)
           AND COALESCE(m.flag_status, '') <> 'flagged'
           AND NOT EXISTS (SELECT 1 FROM mail_plan p
                           WHERE p.account_id = m.account_id AND p.message_id = m.id)
         ORDER BY m.received_at, m.id",
    )
    .bind(account_id)
    .bind(rule_id)
    .bind(civil::format_utc(wait.cutoff(now)))
    .bind(wait.only_read)
    .fetch_all(db)
    .await
}

fn to_json(definition: &Definition) -> sqlx::Result<String> {
    serde_json::to_string(definition).map_err(|e| sqlx::Error::Encode(Box::new(e)))
}
