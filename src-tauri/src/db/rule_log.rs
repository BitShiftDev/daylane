//! Protokoll der Mail-Regeln (`rule_log`) und ihre Läufe über vorhandene
//! Mails (`rule_run`).

use sqlx::{Row, SqliteConnection};

use super::gmail::waiting_labels;
use super::{Db, message_columns, message_from_row, shown_folder_name};
use crate::model::Message;
use crate::rules::{Effect, Step};

/// So lange bleibt nachvollziehbar, was eine Regel getan hat.
const KEPT: &str = "-90 days";

/// Was die Regeln an einer Mail geändert haben.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleLogEntry {
    pub id: i64,
    /// Die Mail, wie sie jetzt ist.
    pub message: Message,
    pub at: String,
    pub steps: Vec<Step>,
    /// Name des Ordners davor; `None`, wenn es ihn nicht mehr gibt.
    pub from_folder: Option<String>,
    /// Name des Zielordners; `None` auch, wenn die Mail liegen blieb.
    pub to_folder: Option<String>,
    pub undone: bool,
    /// Die Mail ist noch so, wie die Regeln sie hinterlassen haben.
    pub undoable: bool,
}

/// Ein Lauf über vorhandene Mails.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleRunSummary {
    pub id: String,
    pub at: String,
    /// `None`: alle aktiven Regeln.
    pub rule_name: Option<String>,
    pub folder: Option<String>,
    pub total: i64,
    pub undone: i64,
    pub undoable: i64,
}

/// Ein neuer Eintrag.
pub struct NewRuleLog<'a> {
    pub message_id: &'a str,
    pub run_id: Option<&'a str>,
    pub steps: &'a [Step],
    pub from_folder: &'a str,
    pub to_folder: Option<&'a str>,
    pub marked_read: bool,
    pub flagged: bool,
    pub added_categories: &'a [String],
    pub added_labels: &'a [String],
}

/// Was sich an einem Eintrag zurücknehmen lässt.
#[derive(Debug, PartialEq, Eq)]
pub struct RuleUndo {
    pub message_id: String,
    /// Ordner, in den die Mail zurückgehört, falls sie verschoben wurde.
    pub back_to: Option<String>,
    pub marked_read: bool,
    pub flagged: bool,
    pub added_categories: Vec<String>,
    pub added_labels: Vec<String>,
}

/// Einträge des Kontos `?1` mit ihrer Mail. Liegt eine verschobene Mail nicht
/// mehr im Zielordner, hat sie seitdem jemand angefasst; dann bleibt alles.
macro_rules! log_rows {
    () => {
        concat!(
            "SELECT m.*, l.id AS log_id, l.at AS log_at, l.run_id, l.steps,
                l.from_folder, l.to_folder, l.marked_read, l.flagged, l.added_categories,
                l.added_labels,
                ff.display_name AS from_folder_name, ff.well_known_name AS from_folder_role,
                tf.display_name AS to_folder_name, tf.well_known_name AS to_folder_role,
                l.undone_at IS NOT NULL AS undone,
                l.undone_at IS NULL AND CASE
                    WHEN l.to_folder IS NOT NULL
                        THEN m.folder_id = l.to_folder AND ff.id IS NOT NULL
                    ELSE (l.marked_read = 1 AND COALESCE(m.is_read, 1) = 1)
                        OR (l.flagged = 1 AND COALESCE(m.flag_status, '') = 'flagged')
                        OR EXISTS (SELECT 1 FROM json_each(l.added_categories) a
                                   JOIN json_each(COALESCE(m.categories, '[]')) c
                                     ON lower(c.value) = lower(a.value))
                        OR EXISTS (SELECT 1 FROM json_each(l.added_labels) a WHERE a.value IN (
                                       SELECT label_id FROM message_label
                                       WHERE account_id = ?1 AND message_id = m.id
                                       EXCEPT
                                       SELECT label_id FROM ",
            waiting_labels!(),
            " WHERE message_id = m.id AND NOT has
                                       UNION
                                       SELECT label_id FROM ",
            waiting_labels!(),
            " WHERE message_id = m.id AND has))
                END AS undoable
         FROM rule_log l
         JOIN message m ON m.account_id = l.account_id AND m.id = l.message_id
         LEFT JOIN mail_folder ff ON ff.account_id = l.account_id AND ff.id = l.from_folder
         LEFT JOIN mail_folder tf ON tf.account_id = l.account_id AND tf.id = l.to_folder
         WHERE l.account_id = ?1"
        )
    };
}

/// Trifft auf Zeilen zu, an denen die Regel `?2` beteiligt war; `NULL`: alle.
macro_rules! by_rule {
    () => {
        "(?2 IS NULL OR EXISTS (SELECT 1 FROM json_each(e.steps) s
                                WHERE json_extract(s.value, '$.ruleId') = ?2))"
    };
}

/// Wie die Oberfläche den Ordner nennt, dessen Name und Rolle in diesen Spalten stehen.
fn shown_name(r: &sqlx::sqlite::SqliteRow, name: &str, role: &str) -> sqlx::Result<Option<String>> {
    let (name, role) = (r.try_get(name)?, r.try_get(role)?);
    Ok(shown_folder_name(role, name).map(str::to_owned))
}

fn entry_from_row(r: &sqlx::sqlite::SqliteRow) -> sqlx::Result<RuleLogEntry> {
    Ok(RuleLogEntry {
        id: r.try_get("log_id")?,
        message: message_from_row(r)?,
        at: r.try_get("log_at")?,
        // Ein unlesbarer Eintrag soll nicht den ganzen Verlauf verdecken.
        steps: serde_json::from_str(r.try_get("steps")?).unwrap_or_default(),
        from_folder: shown_name(r, "from_folder_name", "from_folder_role")?,
        to_folder: shown_name(r, "to_folder_name", "to_folder_role")?,
        undone: r.try_get("undone")?,
        undoable: r.try_get("undoable")?,
    })
}

/// Beim Eintreffen sortierte Mails, neueste zuerst; mit `rule_id` nur die
/// dieser Regel.
pub async fn arrival_rule_log(
    db: &Db,
    account_id: &str,
    rule_id: Option<&str>,
    limit: i64,
) -> sqlx::Result<Vec<RuleLogEntry>> {
    let rows = sqlx::query(concat!(
        "SELECT ",
        message_columns!(),
        ", log_id, log_at, steps, from_folder_name, from_folder_role,
                to_folder_name, to_folder_role, undone, undoable
         FROM (",
        log_rows!(),
        ") e WHERE run_id IS NULL AND ",
        by_rule!(),
        " ORDER BY log_at DESC, log_id DESC LIMIT ?3"
    ))
    .bind(account_id)
    .bind(rule_id)
    .bind(limit)
    .fetch_all(db)
    .await?;
    rows.iter().map(entry_from_row).collect()
}

/// Die Mails eines Laufs, neueste zuerst.
pub async fn run_rule_log(
    db: &Db,
    account_id: &str,
    run_id: &str,
    limit: i64,
) -> sqlx::Result<Vec<RuleLogEntry>> {
    let rows = sqlx::query(concat!(
        "SELECT ",
        message_columns!(),
        ", log_id, log_at, steps, from_folder_name, from_folder_role,
                to_folder_name, to_folder_role, undone, undoable
         FROM (",
        log_rows!(),
        ") e WHERE run_id = ?2 ORDER BY received_at DESC, log_id DESC LIMIT ?3"
    ))
    .bind(account_id)
    .bind(run_id)
    .bind(limit)
    .fetch_all(db)
    .await?;
    rows.iter().map(entry_from_row).collect()
}

/// Läufe über vorhandene Mails, neueste zuerst. Ein Lauf, dessen Mails es alle
/// nicht mehr gibt, fehlt.
pub async fn rule_runs(
    db: &Db,
    account_id: &str,
    rule_id: Option<&str>,
    limit: i64,
) -> sqlx::Result<Vec<RuleRunSummary>> {
    let rows = sqlx::query(concat!(
        "SELECT r.id, r.at, r.rule_name, f.display_name AS folder, f.well_known_name AS folder_role,
                COUNT(*) AS total, SUM(e.undone) AS undone, SUM(e.undoable) AS undoable
         FROM rule_run r
         JOIN (",
        log_rows!(),
        ") e ON e.run_id = r.id
         LEFT JOIN mail_folder f ON f.account_id = r.account_id AND f.id = r.folder_id
         WHERE r.account_id = ?1
         GROUP BY r.id
         HAVING MAX(",
        by_rule!(),
        ") ORDER BY r.at DESC, r.id LIMIT ?3"
    ))
    .bind(account_id)
    .bind(rule_id)
    .bind(limit)
    .fetch_all(db)
    .await?;
    rows.iter()
        .map(|r| {
            Ok(RuleRunSummary {
                id: r.try_get("id")?,
                at: r.try_get("at")?,
                rule_name: r.try_get("rule_name")?,
                folder: shown_name(r, "folder", "folder_role")?,
                total: r.try_get("total")?,
                undone: r.try_get("undone")?,
                undoable: r.try_get("undoable")?,
            })
        })
        .collect()
}

/// Warum die Mail ist, wo und wie sie ist: der jüngste Eintrag, der noch gilt.
pub async fn rule_log_of_message(
    db: &Db,
    account_id: &str,
    message_id: &str,
) -> sqlx::Result<Option<RuleLogEntry>> {
    let row = sqlx::query(concat!(
        "SELECT ",
        message_columns!(),
        ", log_id, log_at, steps, from_folder_name, from_folder_role,
                to_folder_name, to_folder_role, undone, undoable
         FROM (",
        log_rows!(),
        " AND l.message_id = ?2) e WHERE undoable ORDER BY log_id DESC LIMIT 1"
    ))
    .bind(account_id)
    .bind(message_id)
    .fetch_optional(db)
    .await?;
    row.as_ref().map(entry_from_row).transpose()
}

/// Einträge eines Laufs, die sich zurücknehmen lassen.
pub async fn undoable_in_run(db: &Db, account_id: &str, run_id: &str) -> sqlx::Result<Vec<i64>> {
    sqlx::query_scalar(concat!(
        "SELECT log_id FROM (",
        log_rows!(),
        ") WHERE run_id = ?2 AND undoable ORDER BY log_id"
    ))
    .bind(account_id)
    .bind(run_id)
    .fetch_all(db)
    .await
}

pub async fn insert_rule_run(
    db: &Db,
    account_id: &str,
    id: &str,
    rule_name: Option<&str>,
    folder_id: &str,
) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO rule_run (account_id, id, rule_name, folder_id) VALUES (?, ?, ?, ?)")
        .bind(account_id)
        .bind(id)
        .bind(rule_name)
        .bind(folder_id)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn insert_rule_log(
    conn: &mut SqliteConnection,
    account_id: &str,
    entry: &NewRuleLog<'_>,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO rule_log
             (account_id, message_id, run_id, steps, from_folder, to_folder, marked_read, flagged,
              added_categories, added_labels)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(account_id)
    .bind(entry.message_id)
    .bind(entry.run_id)
    .bind(serde_json::to_string(entry.steps).map_err(|e| sqlx::Error::Encode(Box::new(e)))?)
    .bind(entry.from_folder)
    .bind(entry.to_folder)
    .bind(entry.marked_read)
    .bind(entry.flagged)
    .bind(serde_json::json!(entry.added_categories).to_string())
    .bind(serde_json::json!(entry.added_labels).to_string())
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Vermerkt einen Eintrag als zurückgenommen und sagt, was dafür zu tun ist;
/// `None`, wenn die Mail seitdem verändert wurde.
pub async fn take_rule_undo(
    conn: &mut SqliteConnection,
    account_id: &str,
    id: i64,
) -> sqlx::Result<Option<RuleUndo>> {
    let row = sqlx::query(concat!(
        "SELECT id, from_folder, to_folder, marked_read, flagged, added_categories,
                added_labels
         FROM (",
        log_rows!(),
        " AND l.id = ?2) WHERE undoable"
    ))
    .bind(account_id)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    sqlx::query(
        "UPDATE rule_log SET undone_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
         WHERE account_id = ? AND id = ?",
    )
    .bind(account_id)
    .bind(id)
    .execute(&mut *conn)
    .await?;
    let moved = row.try_get::<Option<String>, _>("to_folder")?.is_some();
    Ok(Some(RuleUndo {
        message_id: row.try_get("id")?,
        back_to: moved.then(|| row.try_get("from_folder")).transpose()?,
        marked_read: row.try_get("marked_read")?,
        flagged: row.try_get("flagged")?,
        added_categories: serde_json::from_str(row.try_get("added_categories")?)
            .unwrap_or_default(),
        added_labels: serde_json::from_str(row.try_get("added_labels")?).unwrap_or_default(),
    }))
}

/// Das Label `gone` gibt es nicht mehr, und die Änderung, die es dieser Mail geben sollte, wartete
/// noch. Dann hat es auch keine Regel vergeben; bleibt vom Eintrag nichts übrig, verschwindet er.
pub(super) async fn forget_ungiven_label(
    conn: &mut SqliteConnection,
    account_id: &str,
    message_id: &str,
    gone: &str,
) -> sqlx::Result<()> {
    let entry: Option<(i64, String, String)> = sqlx::query_as(
        "SELECT id, steps, added_labels FROM rule_log
         WHERE account_id = ? AND message_id = ? AND undone_at IS NULL
           AND ? IN (SELECT value FROM json_each(added_labels))
         ORDER BY id DESC LIMIT 1",
    )
    .bind(account_id)
    .bind(message_id)
    .bind(gone)
    .fetch_optional(&mut *conn)
    .await?;
    let Some((id, steps, labels)) = entry else {
        return Ok(());
    };
    let mut labels: Vec<String> = serde_json::from_str(&labels).unwrap_or_default();
    labels.retain(|label| label != gone);
    let mut steps: Vec<Step> = serde_json::from_str(&steps).unwrap_or_default();
    for step in &mut steps {
        step.labels.retain(|label| label != gone);
        if step.labels.is_empty() {
            step.effects.retain(|effect| *effect != Effect::Label);
        }
    }
    steps.retain(|step| !step.effects.is_empty());
    if steps.is_empty() {
        sqlx::query("DELETE FROM rule_log WHERE account_id = ? AND id = ?")
            .bind(account_id)
            .bind(id)
            .execute(&mut *conn)
            .await?;
        return Ok(());
    }
    sqlx::query("UPDATE rule_log SET steps = ?, added_labels = ? WHERE account_id = ? AND id = ?")
        .bind(serde_json::json!(steps).to_string())
        .bind(serde_json::json!(labels).to_string())
        .bind(account_id)
        .bind(id)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

/// Die Mail hat beim Verschieben eine neue ID bekommen; ihr Protokoll folgt ihr.
pub async fn retarget_rule_log(
    conn: &mut SqliteConnection,
    account_id: &str,
    old_id: &str,
    new_id: &str,
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE rule_log SET message_id = ?3 WHERE account_id = ?1 AND message_id = ?2
           AND EXISTS (SELECT 1 FROM message WHERE account_id = ?1 AND id = ?3)",
    )
    .bind(account_id)
    .bind(old_id)
    .bind(new_id)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Löscht, was älter ist als die Aufbewahrungsfrist.
pub async fn prune_rule_log(db: &Db, account_id: &str) -> sqlx::Result<()> {
    for table in [
        "DELETE FROM rule_log WHERE account_id = ? AND at < strftime('%Y-%m-%dT%H:%M:%fZ', 'now', ?)",
        "DELETE FROM rule_run WHERE account_id = ? AND at < strftime('%Y-%m-%dT%H:%M:%fZ', 'now', ?)",
    ] {
        sqlx::query(table)
            .bind(account_id)
            .bind(KEPT)
            .execute(db)
            .await?;
    }
    Ok(())
}
