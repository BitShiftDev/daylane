//! Allgemeine Outbox `pending_op`: eigene Änderungen an Terminen, Mails
//! (außer dem Senden) und Kontakten, die lokal schon gelten und auf den
//! Anbieter warten. Die Spalte `entity` sagt, ob `payload` ein `EventOp`,
//! ein `MailOp` oder ein `ContactOp` ist.

use std::collections::HashSet;

use sqlx::{Row, SqliteConnection};

use super::Db;
use crate::model::{MailOp, PendingChange};

/// Präfix der IDs von Terminen und Kontakten, die es beim Anbieter noch nicht gibt.
pub const LOCAL_PREFIX: &str = "local:";

/// Lokale ID eines neuen Termins oder Kontakts zur Änderung `op_id`.
pub fn local_event_id(op_id: &str) -> String {
    format!("{LOCAL_PREFIX}{op_id}")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PendingStatus {
    /// Wartet auf den nächsten Versuch.
    Queued,
    /// Vom Anbieter abgelehnt; wartet auf „Erneut versuchen“ oder „Verwerfen“.
    Failed,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PendingOp {
    pub id: String,
    pub target_id: String,
    pub calendar_id: Option<String>,
    pub label: String,
    pub op: PendingChange,
    pub started: bool,
    pub status: PendingStatus,
    pub attempts: i64,
    pub next_attempt_at: String,
    pub last_error: Option<String>,
    pub created_at: String,
}

/// Neue Änderung an einem Termin oder einer Mail.
pub struct NewPendingOp<'a> {
    pub id: &'a str,
    pub target_id: &'a str,
    /// Bei Terminen der Kalender, der danach abgeglichen wird.
    pub calendar_id: Option<&'a str>,
    pub label: &'a str,
    pub op: &'a PendingChange,
}

fn to_payload<T: serde::Serialize>(op: &T) -> String {
    serde_json::to_string(op).expect("Serialisierung einfacher Typen schlägt nicht fehl")
}

fn payload(op: &PendingChange) -> String {
    match op {
        PendingChange::Event(op) => to_payload(op),
        PendingChange::Mail(op) => to_payload(op),
        PendingChange::Contact(op) => to_payload(op),
    }
}

/// Hängt eine Änderung hinten an.
pub async fn insert_pending_op(
    conn: &mut SqliteConnection,
    account_id: &str,
    new: &NewPendingOp<'_>,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO pending_op
             (account_id, id, seq, entity, kind, target_id, calendar_id, label, payload)
         VALUES (?1, ?2, (SELECT COALESCE(MAX(seq), 0) + 1 FROM pending_op WHERE account_id = ?1),
                 ?3, ?4, ?5, ?6, ?7, ?8)",
    )
    .bind(account_id)
    .bind(new.id)
    .bind(new.op.entity())
    .bind(new.op.kind())
    .bind(new.target_id)
    .bind(new.calendar_id)
    .bind(new.label)
    .bind(payload(new.op))
    .execute(&mut *conn)
    .await?;
    Ok(())
}

macro_rules! pending_columns {
    () => {
        "id, entity, target_id, calendar_id, label, payload, started, status, attempts,
         next_attempt_at, last_error, created_at"
    };
}

fn op_from_row(r: &sqlx::sqlite::SqliteRow) -> sqlx::Result<PendingOp> {
    let payload: String = r.try_get("payload")?;
    let entity: String = r.try_get("entity")?;
    let decode = |e: serde_json::Error| sqlx::Error::Decode(Box::new(e));
    let op = match entity.as_str() {
        "mail" => PendingChange::Mail(serde_json::from_str(&payload).map_err(decode)?),
        "contact" => PendingChange::Contact(serde_json::from_str(&payload).map_err(decode)?),
        _ => PendingChange::Event(serde_json::from_str(&payload).map_err(decode)?),
    };
    let status: String = r.try_get("status")?;
    Ok(PendingOp {
        id: r.try_get("id")?,
        target_id: r.try_get("target_id")?,
        calendar_id: r.try_get("calendar_id")?,
        label: r.try_get("label")?,
        op,
        started: r.try_get("started")?,
        status: if status == "failed" {
            PendingStatus::Failed
        } else {
            PendingStatus::Queued
        },
        attempts: r.try_get("attempts")?,
        next_attempt_at: r.try_get("next_attempt_at")?,
        last_error: r.try_get("last_error")?,
        created_at: r.try_get("created_at")?,
    })
}

/// Alle Änderungen in Reihenfolge, auch abgelehnte.
pub async fn list_pending_ops(db: &Db, account_id: &str) -> sqlx::Result<Vec<PendingOp>> {
    let rows = sqlx::query(concat!(
        "SELECT ",
        pending_columns!(),
        " FROM pending_op WHERE account_id = ? ORDER BY seq"
    ))
    .bind(account_id)
    .fetch_all(db)
    .await?;
    rows.iter().map(op_from_row).collect()
}

pub async fn get_pending_op(
    db: &Db,
    account_id: &str,
    id: &str,
) -> sqlx::Result<Option<PendingOp>> {
    let row = sqlx::query(concat!(
        "SELECT ",
        pending_columns!(),
        " FROM pending_op WHERE account_id = ? AND id = ?"
    ))
    .bind(account_id)
    .bind(id)
    .fetch_optional(db)
    .await?;
    row.as_ref().map(op_from_row).transpose()
}

/// Ziele aller wartenden und abgelehnten Änderungen. Solange eine Änderung
/// aussteht, überschreibt der Abgleich ihr Ziel nicht.
pub async fn pending_targets(
    conn: &mut SqliteConnection,
    account_id: &str,
) -> sqlx::Result<HashSet<String>> {
    let ids: Vec<String> =
        sqlx::query_scalar("SELECT DISTINCT target_id FROM pending_op WHERE account_id = ?")
            .bind(account_id)
            .fetch_all(&mut *conn)
            .await?;
    Ok(ids.into_iter().collect())
}

/// Steht für den Termin `event_id` oder seine Serie eine Änderung aus?
pub async fn event_has_pending_op(
    conn: &mut SqliteConnection,
    account_id: &str,
    event_id: &str,
    series_master_id: Option<&str>,
) -> sqlx::Result<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM pending_op
                        WHERE account_id = ? AND target_id IN (?, ?))",
    )
    .bind(account_id)
    .bind(event_id)
    .bind(series_master_id.unwrap_or(event_id))
    .fetch_one(&mut *conn)
    .await
}

/// Steht für `target_id` (Termin, Mail oder Kontakt) eine Änderung aus,
/// auch eine abgelehnte?
pub async fn has_pending_op(
    conn: &mut SqliteConnection,
    account_id: &str,
    target_id: &str,
) -> sqlx::Result<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM pending_op WHERE account_id = ? AND target_id = ?)",
    )
    .bind(account_id)
    .bind(target_id)
    .fetch_one(&mut *conn)
    .await
}

/// Ersetzt den Inhalt des noch nicht gesendeten Anlegens von `target_id`.
/// `false`, wenn es keins gibt oder es schon unterwegs war; dann muss die
/// Änderung als eigene folgen.
pub async fn merge_into_unstarted_create(
    conn: &mut SqliteConnection,
    account_id: &str,
    target_id: &str,
    op: &PendingChange,
    label: &str,
) -> sqlx::Result<bool> {
    let result = sqlx::query(
        "UPDATE pending_op SET payload = ?, label = ?
         WHERE account_id = ? AND target_id = ? AND kind = 'create' AND started = 0",
    )
    .bind(payload(op))
    .bind(label)
    .bind(account_id)
    .bind(target_id)
    .execute(&mut *conn)
    .await?;
    Ok(result.rows_affected() > 0)
}

/// Arten (`read`, `flag`, `categories`, `move`, `label`, `delete`) der Änderungen, die an der Mail
/// `message_id` ausstehen, auch abgelehnter.
pub async fn pending_mail_kinds(
    conn: &mut SqliteConnection,
    account_id: &str,
    message_id: &str,
) -> sqlx::Result<HashSet<String>> {
    let kinds: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT kind FROM pending_op
         WHERE account_id = ? AND entity = 'mail' AND target_id = ?",
    )
    .bind(account_id)
    .bind(message_id)
    .fetch_all(&mut *conn)
    .await?;
    Ok(kinds.into_iter().collect())
}

/// Alles, was an der Mail `message_id` aussteht, auch Abgelehntes, das älteste zuerst.
pub async fn pending_mail_ops(
    conn: &mut SqliteConnection,
    account_id: &str,
    message_id: &str,
) -> sqlx::Result<Vec<MailOp>> {
    let payloads: Vec<String> = sqlx::query_scalar(
        "SELECT payload FROM pending_op
         WHERE account_id = ? AND entity = 'mail' AND target_id = ? ORDER BY seq",
    )
    .bind(account_id)
    .bind(message_id)
    .fetch_all(&mut *conn)
    .await?;
    let ops = payloads.iter().map(|payload| serde_json::from_str(payload));
    ops.collect::<Result<_, _>>()
        .map_err(|e| sqlx::Error::Decode(Box::new(e)))
}

/// Ersetzt eine wartende, noch nicht gesendete Änderung derselben Art an
/// der Mail `target_id`, etwa „gelesen“ durch „ungelesen“ oder das Ziel
/// einer Verschiebung. `false`, wenn es keine gibt; dann folgt die Änderung
/// als eigene.
pub async fn replace_unstarted_mail_op(
    conn: &mut SqliteConnection,
    account_id: &str,
    target_id: &str,
    op: &MailOp,
    label: &str,
) -> sqlx::Result<bool> {
    let result = sqlx::query(
        "UPDATE pending_op SET payload = ?, label = ?
         WHERE account_id = ? AND entity = 'mail' AND target_id = ? AND kind = ?
           AND started = 0 AND status = 'queued'",
    )
    .bind(to_payload(op))
    .bind(label)
    .bind(account_id)
    .bind(target_id)
    .bind(op.kind())
    .execute(&mut *conn)
    .await?;
    Ok(result.rows_affected() > 0)
}

/// Die wartende, noch nicht gesendete Änderung `kind` an einer Mail samt ihrer ID.
pub async fn unstarted_mail_op(
    conn: &mut SqliteConnection,
    account_id: &str,
    message_id: &str,
    kind: &str,
) -> sqlx::Result<Option<(String, MailOp)>> {
    let row: Option<(String, String)> = sqlx::query_as(
        "SELECT id, payload FROM pending_op
         WHERE account_id = ? AND entity = 'mail' AND target_id = ? AND kind = ?
           AND started = 0 AND status = 'queued'",
    )
    .bind(account_id)
    .bind(message_id)
    .bind(kind)
    .fetch_optional(&mut *conn)
    .await?;
    row.map(|(id, payload)| Ok((id, serde_json::from_str(&payload)?)))
        .transpose()
        .map_err(|e: serde_json::Error| sqlx::Error::Decode(Box::new(e)))
}

/// Ersetzt den Inhalt einer Änderung an einer Mail durch einen derselben Art, auch wenn sie
/// schon unterwegs oder abgelehnt ist.
pub async fn set_op_content(
    conn: &mut SqliteConnection,
    account_id: &str,
    id: &str,
    op: &MailOp,
) -> sqlx::Result<()> {
    sqlx::query("UPDATE pending_op SET payload = ? WHERE account_id = ? AND id = ?")
        .bind(to_payload(op))
        .bind(account_id)
        .bind(id)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

/// Entfernt die wartenden, noch nicht gesendeten Änderungen an einer Mail,
/// etwa bevor sie endgültig gelöscht wird.
pub async fn drop_unstarted_mail_ops(
    conn: &mut SqliteConnection,
    account_id: &str,
    target_id: &str,
) -> sqlx::Result<()> {
    sqlx::query(
        "DELETE FROM pending_op
         WHERE account_id = ? AND entity = 'mail' AND target_id = ?
           AND started = 0 AND status = 'queued'",
    )
    .bind(account_id)
    .bind(target_id)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Die letzte wartende, noch nicht gesendete Änderung `kind` an
/// `target_id`, in die sich eine weitere Änderung derselben Art einfügen
/// lässt. Nur, wenn danach keine andere Änderung an `target_id` folgt.
pub async fn last_unstarted_op(
    conn: &mut SqliteConnection,
    account_id: &str,
    target_id: &str,
    kind: &str,
) -> sqlx::Result<Option<PendingOp>> {
    let row = sqlx::query(concat!(
        "SELECT ",
        pending_columns!(),
        " FROM pending_op
         WHERE account_id = ?1 AND target_id = ?2 AND kind = ?3
           AND started = 0 AND status = 'queued'
           AND seq = (SELECT MAX(seq) FROM pending_op WHERE account_id = ?1 AND target_id = ?2)"
    ))
    .bind(account_id)
    .bind(target_id)
    .bind(kind)
    .fetch_optional(&mut *conn)
    .await?;
    row.as_ref().map(op_from_row).transpose()
}

/// Ersetzt Inhalt und Beschriftung einer Änderung, die noch nicht unterwegs
/// ist. `false`, wenn sie inzwischen gesendet wurde.
pub async fn replace_unstarted_op(
    conn: &mut SqliteConnection,
    account_id: &str,
    id: &str,
    op: &PendingChange,
    label: &str,
) -> sqlx::Result<bool> {
    let result = sqlx::query(
        "UPDATE pending_op SET payload = ?, label = ?
         WHERE account_id = ? AND id = ? AND started = 0 AND status = 'queued'",
    )
    .bind(payload(op))
    .bind(label)
    .bind(account_id)
    .bind(id)
    .execute(&mut *conn)
    .await?;
    Ok(result.rows_affected() > 0)
}

/// Entfernt die wartenden, noch nicht gesendeten Änderungen `kind` an
/// `target_id`, etwa Änderungen an einem Kontakt, der gelöscht wird.
pub async fn drop_unstarted_ops_of_kind(
    conn: &mut SqliteConnection,
    account_id: &str,
    target_id: &str,
    kind: &str,
) -> sqlx::Result<()> {
    sqlx::query(
        "DELETE FROM pending_op
         WHERE account_id = ? AND target_id = ? AND kind = ?
           AND started = 0 AND status = 'queued'",
    )
    .bind(account_id)
    .bind(target_id)
    .bind(kind)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Entfernt alle Änderungen an `target_id`, wenn das Anlegen noch nicht
/// unterwegs war. So verschwindet ein neuer Termin, den es beim Anbieter nie
/// gab, ohne Aufruf. `false`, wenn das Anlegen schon geschickt wurde.
pub async fn drop_unstarted_target(
    conn: &mut SqliteConnection,
    account_id: &str,
    target_id: &str,
) -> sqlx::Result<bool> {
    let started: Option<bool> = sqlx::query_scalar(
        "SELECT started FROM pending_op
         WHERE account_id = ? AND target_id = ? AND kind = 'create'",
    )
    .bind(account_id)
    .bind(target_id)
    .fetch_optional(&mut *conn)
    .await?;
    if started != Some(false) {
        return Ok(false);
    }
    delete_ops_for_target(conn, account_id, target_id).await?;
    Ok(true)
}

/// Das Anlegen des neuen Termins `target_id`, falls es noch aussteht.
pub async fn create_op_for_target(
    conn: &mut SqliteConnection,
    account_id: &str,
    target_id: &str,
) -> sqlx::Result<Option<PendingOp>> {
    let row = sqlx::query(concat!(
        "SELECT ",
        pending_columns!(),
        " FROM pending_op WHERE account_id = ? AND target_id = ? AND kind = 'create'"
    ))
    .bind(account_id)
    .bind(target_id)
    .fetch_optional(&mut *conn)
    .await?;
    row.as_ref().map(op_from_row).transpose()
}

/// Fällige Änderungen in Reihenfolge.
pub async fn due_pending_ops(db: &Db, account_id: &str) -> sqlx::Result<Vec<PendingOp>> {
    let rows = sqlx::query(concat!(
        "SELECT ",
        pending_columns!(),
        " FROM pending_op
         WHERE account_id = ? AND status = 'queued'
           AND next_attempt_at <= strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
         ORDER BY seq"
    ))
    .bind(account_id)
    .fetch_all(db)
    .await?;
    rows.iter().map(op_from_row).collect()
}

/// Merkt vor dem ersten Aufruf, dass die Änderung unterwegs ist; danach
/// lässt sie sich nicht mehr zusammenfassen oder stillschweigend verwerfen.
pub async fn mark_op_started(db: &Db, account_id: &str, id: &str) -> sqlx::Result<()> {
    sqlx::query("UPDATE pending_op SET started = 1 WHERE account_id = ? AND id = ?")
        .bind(account_id)
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn retry_op_later(
    db: &Db,
    account_id: &str,
    id: &str,
    delay_secs: u64,
    error: &str,
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE pending_op SET attempts = attempts + 1, last_error = ?,
             next_attempt_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now', ?)
         WHERE account_id = ? AND id = ?",
    )
    .bind(error)
    .bind(format!("+{delay_secs} seconds"))
    .bind(account_id)
    .bind(id)
    .execute(db)
    .await?;
    Ok(())
}

/// Sekunden, bis die nächste verschobene Änderung wieder an der Reihe ist;
/// `None`, wenn keine wartet.
pub async fn seconds_to_next_attempt(db: &Db, account_id: &str) -> sqlx::Result<Option<i64>> {
    sqlx::query_scalar(
        "SELECT CAST(ROUND((julianday(MIN(next_attempt_at)) - julianday('now')) * 86400) AS INTEGER)
         FROM pending_op
         WHERE account_id = ? AND status = 'queued'
           AND next_attempt_at > strftime('%Y-%m-%dT%H:%M:%fZ', 'now')",
    )
    .bind(account_id)
    .fetch_one(db)
    .await
}

pub async fn fail_op(db: &Db, account_id: &str, id: &str, error: &str) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE pending_op SET status = 'failed', attempts = attempts + 1, last_error = ?
         WHERE account_id = ? AND id = ?",
    )
    .bind(error)
    .bind(account_id)
    .bind(id)
    .execute(db)
    .await?;
    Ok(())
}

/// Versucht eine Änderung sofort wieder; `false`, wenn es sie nicht mehr gibt.
pub async fn requeue_op(db: &Db, account_id: &str, id: &str) -> sqlx::Result<bool> {
    let result = sqlx::query(
        "UPDATE pending_op SET status = 'queued',
             next_attempt_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
         WHERE account_id = ? AND id = ?",
    )
    .bind(account_id)
    .bind(id)
    .execute(db)
    .await?;
    Ok(result.rows_affected() > 0)
}

pub async fn delete_op(
    conn: &mut SqliteConnection,
    account_id: &str,
    id: &str,
) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM pending_op WHERE account_id = ? AND id = ?")
        .bind(account_id)
        .bind(id)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

pub async fn delete_ops_for_target(
    conn: &mut SqliteConnection,
    account_id: &str,
    target_id: &str,
) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM pending_op WHERE account_id = ? AND target_id = ?")
        .bind(account_id)
        .bind(target_id)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

/// Nach dem Anlegen beim Anbieter: spätere Änderungen gelten dem neuen Termin.
pub async fn retarget_ops(
    conn: &mut SqliteConnection,
    account_id: &str,
    from: &str,
    to: &str,
) -> sqlx::Result<()> {
    sqlx::query("UPDATE pending_op SET target_id = ? WHERE account_id = ? AND target_id = ?")
        .bind(to)
        .bind(account_id)
        .bind(from)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{open_in_memory, upsert_account};
    use crate::model::{EventFields, EventOp, EventResponse};

    const ACCOUNT: &str = "acc-1";

    async fn setup() -> Db {
        let db = open_in_memory().await;
        upsert_account(&db, ACCOUNT, "alex@example.org", None)
            .await
            .unwrap();
        db
    }

    fn create() -> EventOp {
        EventOp::Create {
            calendar_id: "cal-1".into(),
            fields: EventFields {
                subject: Some("Neu".into()),
                ..EventFields::default()
            },
            recurrence: None,
        }
    }

    async fn insert(db: &Db, id: &str, target: &str, op: &EventOp) {
        let mut conn = db.acquire().await.unwrap();
        insert_pending_op(
            &mut conn,
            ACCOUNT,
            &NewPendingOp {
                id,
                target_id: target,
                calendar_id: Some("cal-1"),
                label: "Termin",
                op: &PendingChange::Event(op.clone()),
            },
        )
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn keeps_order_and_round_trips_payload() {
        let db = setup().await;
        insert(&db, "op-b", "local:op-b", &create()).await;
        let respond = EventOp::Respond {
            response: EventResponse::Decline,
            comment: Some("Bin im Urlaub".into()),
            send_response: true,
        };
        insert(&db, "op-a", "evt-1", &respond).await;
        let ops = due_pending_ops(&db, ACCOUNT).await.unwrap();
        let ids: Vec<_> = ops.iter().map(|o| o.id.as_str()).collect();
        assert_eq!(ids, ["op-b", "op-a"]);
        assert_eq!(ops[1].op, PendingChange::Event(respond));
        assert_eq!(ops[0].status, PendingStatus::Queued);
    }

    #[tokio::test]
    async fn merges_only_until_create_is_sent() {
        let db = setup().await;
        insert(&db, "op-1", "local:op-1", &create()).await;
        let mut conn = db.acquire().await.unwrap();
        let changed = EventOp::Create {
            calendar_id: "cal-1".into(),
            fields: EventFields {
                subject: Some("Geändert".into()),
                ..EventFields::default()
            },
            recurrence: None,
        };
        assert!(
            merge_into_unstarted_create(
                &mut conn,
                ACCOUNT,
                "local:op-1",
                &PendingChange::Event(changed.clone()),
                "Geändert"
            )
            .await
            .unwrap()
        );
        drop(conn);
        mark_op_started(&db, ACCOUNT, "op-1").await.unwrap();
        let mut conn = db.acquire().await.unwrap();
        assert!(
            !merge_into_unstarted_create(
                &mut conn,
                ACCOUNT,
                "local:op-1",
                &PendingChange::Event(create()),
                "x"
            )
            .await
            .unwrap()
        );
        assert!(
            !drop_unstarted_target(&mut conn, ACCOUNT, "local:op-1")
                .await
                .unwrap()
        );
        drop(conn);
        let op = get_pending_op(&db, ACCOUNT, "op-1").await.unwrap().unwrap();
        assert_eq!(op.op, PendingChange::Event(changed));
        assert_eq!(op.label, "Geändert");
    }

    #[tokio::test]
    async fn dropping_an_unsent_event_removes_all_its_changes() {
        let db = setup().await;
        insert(&db, "op-1", "local:op-1", &create()).await;
        insert(&db, "op-2", "local:op-1", &EventOp::Delete).await;
        insert(&db, "op-3", "evt-9", &EventOp::Delete).await;
        let mut conn = db.acquire().await.unwrap();
        assert!(
            drop_unstarted_target(&mut conn, ACCOUNT, "local:op-1")
                .await
                .unwrap()
        );
        // Ohne Anlegen gibt es nichts zu verwerfen.
        assert!(
            !drop_unstarted_target(&mut conn, ACCOUNT, "evt-9")
                .await
                .unwrap()
        );
        let targets = pending_targets(&mut conn, ACCOUNT).await.unwrap();
        drop(conn);
        assert_eq!(targets, HashSet::from(["evt-9".to_owned()]));
    }

    #[tokio::test]
    async fn failed_and_postponed_ops_are_not_due() {
        let db = setup().await;
        insert(&db, "op-1", "evt-1", &EventOp::Delete).await;
        insert(&db, "op-2", "evt-2", &EventOp::Delete).await;
        fail_op(&db, ACCOUNT, "op-1", "abgelehnt").await.unwrap();
        retry_op_later(&db, ACCOUNT, "op-2", 600, "offline")
            .await
            .unwrap();
        assert!(due_pending_ops(&db, ACCOUNT).await.unwrap().is_empty());
        let all = list_pending_ops(&db, ACCOUNT).await.unwrap();
        assert_eq!(all[0].status, PendingStatus::Failed);
        assert_eq!(all[1].attempts, 1);
        assert!(requeue_op(&db, ACCOUNT, "op-1").await.unwrap());
        assert!(requeue_op(&db, ACCOUNT, "op-2").await.unwrap());
        assert_eq!(due_pending_ops(&db, ACCOUNT).await.unwrap().len(), 2);
        assert!(!requeue_op(&db, ACCOUNT, "op-x").await.unwrap());
    }

    #[tokio::test]
    async fn pending_marks_series_and_retargets_after_create() {
        let db = setup().await;
        insert(&db, "op-1", "series-1", &EventOp::Delete).await;
        insert(&db, "op-2", "local:op-0", &EventOp::Delete).await;
        let mut conn = db.acquire().await.unwrap();
        assert!(
            event_has_pending_op(&mut conn, ACCOUNT, "occ-1", Some("series-1"))
                .await
                .unwrap()
        );
        assert!(
            !event_has_pending_op(&mut conn, ACCOUNT, "occ-1", None)
                .await
                .unwrap()
        );
        retarget_ops(&mut conn, ACCOUNT, "local:op-0", "evt-new")
            .await
            .unwrap();
        assert!(
            event_has_pending_op(&mut conn, ACCOUNT, "evt-new", None)
                .await
                .unwrap()
        );
    }
}
