//! Outbox: ausgehende Mails, bis der Anbieter sie angenommen hat, und
//! Entwürfe, die noch bearbeitet werden. Dazu ihre Anhänge.

use sqlx::Row;

use super::{
    Db, begin_write, from_json, gmail_drafts::set_adopted_gmail_draft, to_json,
    upsert_synced_message,
};
use crate::model::{
    Answers, ComposeKind, DraftContent, DraftRest, FileInfo, GmailThread, GmailTrace, Message,
    Recipient,
};
use crate::texts;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutboxStatus {
    /// Wartet auf den nächsten Versuch.
    Queued,
    /// Der Anbieter hat die Mail abgelehnt; erst ein erneuter Versuch von Hand schickt sie wieder.
    Failed,
    /// Ob die Mail hinausging, ließ sich nicht klären; von selbst geht sie nicht noch einmal.
    Unclear,
    /// Entwurf: wird beim Anbieter gespeichert, aber erst nach „Senden“ verschickt.
    Draft,
}

impl OutboxStatus {
    fn parse(value: &str) -> Self {
        match value {
            "failed" => OutboxStatus::Failed,
            "unclear" => OutboxStatus::Unclear,
            "draft" => OutboxStatus::Draft,
            _ => OutboxStatus::Queued,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutboxEntry {
    pub id: String,
    pub kind: ComposeKind,
    pub source_message_id: Option<String>,
    /// Eigener Inhalt; `body_html` ohne Zitat.
    pub content: DraftContent,
    pub quoted_html: Option<String>,
    pub remote_draft_id: Option<String>,
    pub send_attempted: bool,
    /// Der Anbieter hat die Mail angenommen; nur ihre Kopie in „Gesendet“ fehlt noch.
    pub accepted: bool,
    pub status: OutboxStatus,
    pub attempts: i64,
    pub last_error: Option<String>,
    /// Sie wartet, weil das Konto sein Sendelimit erreicht hat, siehe [`Waits`].
    pub at_send_limit: bool,
    pub created_at: String,
    pub next_attempt_at: String,
    /// Zählt jede lokale Änderung eines Entwurfs, auch an Anhängen.
    pub revision: i64,
    /// Stand, den der Entwurf beim Anbieter zuletzt bekommen hat.
    pub uploaded_revision: i64,
    /// Stand, bei dem offen ist, ob er schon beim Anbieter liegt; nur bei IMAP und Gmail.
    pub draft_attempt: Option<i64>,
    /// Woran Gmail den Stand `draft_attempt` zeigt, siehe [`crate::mail_header::draft_key`].
    pub draft_key: Option<i64>,
    /// ID des Entwurfs bei Gmail; `remote_draft_id` ist dort die der Mail darin. `None`, solange
    /// Daylane sie nicht kennt.
    pub gmail_draft_id: Option<String>,
    /// Unterhaltung bei Gmail, in die der Entwurf gehört.
    pub gmail_thread: Option<GmailThread>,
    /// Die Mail lag schon als Entwurf bei Gmail oder ist dorthin unterwegs. Bleibt, auch wenn es den
    /// Entwurf nicht mehr gibt: Vielleicht hat ihn jemand im Browser gesendet.
    pub gmail_trace: Option<GmailTrace>,
    /// Nur bei einem übernommenen Entwurf, dessen Verweise nicht beim Anbieter bleiben.
    pub answers: Option<Answers>,
    pub updated_at: String,
}

macro_rules! outbox_columns {
    () => {
        "id, kind, source_message_id, subject, to_recipients, cc_recipients, bcc_recipients, \
         body_html, quoted_html, remote_draft_id, send_attempted, accepted, status, attempts, \
         last_error, at_send_limit, created_at, next_attempt_at, revision, uploaded_revision, \
         draft_attempt, draft_key, gmail_draft_id, gmail_thread_id, gmail_thread_subject, \
         gmail_trace, answers, updated_at"
    };
}

/// Legt eine Mail in die Outbox. Mit `send_at` (UTC wie `next_attempt_at`)
/// geht sie erst dann hinaus, sonst mit dem nächsten Lauf.
pub async fn insert_outbox(
    db: &Db,
    account_id: &str,
    id: &str,
    kind: ComposeKind,
    source_message_id: Option<&str>,
    content: &DraftContent,
    send_at: Option<&str>,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO outbox (account_id, id, kind, source_message_id, subject,
             to_recipients, cc_recipients, bcc_recipients, body_html, next_attempt_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?,
                 coalesce(?, strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
                 strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))",
    )
    .bind(account_id)
    .bind(id)
    .bind(kind.as_str())
    .bind(source_message_id)
    .bind(&content.subject)
    .bind(to_json(&Some(&content.to)))
    .bind(to_json(&Some(&content.cc)))
    .bind(to_json(&Some(&content.bcc)))
    .bind(&content.body_html)
    .bind(send_at)
    .execute(db)
    .await?;
    Ok(())
}

/// Alle ausgehenden Mails ohne Entwürfe, älteste zuerst.
pub async fn list_outbox(db: &Db, account_id: &str) -> sqlx::Result<Vec<OutboxEntry>> {
    let rows = sqlx::query(concat!(
        "SELECT ",
        outbox_columns!(),
        " FROM outbox WHERE account_id = ? AND status <> 'draft' ORDER BY created_at, id"
    ))
    .bind(account_id)
    .fetch_all(db)
    .await?;
    rows.iter().map(entry_from_row).collect()
}

/// Wartende Mails, deren nächster Versuch fällig ist, älteste zuerst.
pub async fn due_outbox(db: &Db, account_id: &str) -> sqlx::Result<Vec<OutboxEntry>> {
    let rows = sqlx::query(concat!(
        "SELECT ",
        outbox_columns!(),
        " FROM outbox
         WHERE account_id = ? AND status = 'queued'
           AND next_attempt_at <= strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
         ORDER BY created_at, id"
    ))
    .bind(account_id)
    .fetch_all(db)
    .await?;
    rows.iter().map(entry_from_row).collect()
}

pub async fn get_outbox(db: &Db, account_id: &str, id: &str) -> sqlx::Result<Option<OutboxEntry>> {
    let row = sqlx::query(concat!(
        "SELECT ",
        outbox_columns!(),
        " FROM outbox WHERE account_id = ? AND id = ?"
    ))
    .bind(account_id)
    .bind(id)
    .fetch_optional(db)
    .await?;
    row.as_ref().map(entry_from_row).transpose()
}

/// Merkt sich den Entwurf beim Anbieter. Ohne Entwurf gilt auch das Zitat
/// nicht mehr, es wurde nichts gesendet, und ein lokaler Entwurf muss neu
/// hochgeladen werden. Die Anhänge vergisst `forget_remote_attachments`.
pub async fn set_outbox_draft(
    db: &Db,
    account_id: &str,
    id: &str,
    remote_draft_id: Option<&str>,
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE outbox SET remote_draft_id = ?3,
             quoted_html    = CASE WHEN ?3 IS NULL THEN NULL ELSE quoted_html END,
             send_attempted = CASE WHEN ?3 IS NULL THEN 0 ELSE send_attempted END,
             uploaded_revision = CASE WHEN ?3 IS NULL THEN -1 ELSE uploaded_revision END
         WHERE account_id = ?1 AND id = ?2",
    )
    .bind(account_id)
    .bind(id)
    .bind(remote_draft_id)
    .execute(db)
    .await?;
    Ok(())
}

pub async fn set_outbox_quoted(
    db: &Db,
    account_id: &str,
    id: &str,
    quoted_html: &str,
) -> sqlx::Result<()> {
    sqlx::query("UPDATE outbox SET quoted_html = ? WHERE account_id = ? AND id = ?")
        .bind(quoted_html)
        .bind(account_id)
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn set_outbox_send_attempted(
    db: &Db,
    account_id: &str,
    id: &str,
    attempted: bool,
) -> sqlx::Result<()> {
    sqlx::query("UPDATE outbox SET send_attempted = ? WHERE account_id = ? AND id = ?")
        .bind(attempted)
        .bind(account_id)
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

/// Eine Mail, wie sie in „Gesendet“ liegen soll.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SentCopy {
    /// Sekunden seit 1970
    pub sent_at: i64,
    pub content: Vec<u8>,
}

/// Gleich entscheidet der Mailserver über die Mail: Ab jetzt ist offen, ob sie hinausging.
/// `copy` fehlt, wenn der Server sie selbst in „Gesendet“ legt.
pub async fn begin_delivery(
    db: &Db,
    account_id: &str,
    id: &str,
    copy: Option<&SentCopy>,
) -> sqlx::Result<()> {
    let mut tx = begin_write(db).await?;
    sqlx::query("DELETE FROM outbox_copy WHERE account_id = ? AND outbox_id = ?")
        .bind(account_id)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    if let Some(copy) = copy {
        sqlx::query(
            "INSERT INTO outbox_copy (account_id, outbox_id, sent_at, content)
             VALUES (?, ?, ?, ?)",
        )
        .bind(account_id)
        .bind(id)
        .bind(copy.sent_at)
        .bind(&copy.content)
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query("UPDATE outbox SET send_attempted = 1 WHERE account_id = ? AND id = ?")
        .bind(account_id)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await
}

/// Der Mailserver hat die Mail angenommen; sie geht nie wieder hinaus.
pub async fn accept_outbox(db: &Db, account_id: &str, id: &str) -> sqlx::Result<()> {
    sqlx::query("UPDATE outbox SET accepted = 1 WHERE account_id = ? AND id = ?")
        .bind(account_id)
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

/// Die Kopie, die noch in „Gesendet“ gehört.
pub async fn sent_copy(db: &Db, account_id: &str, id: &str) -> sqlx::Result<Option<SentCopy>> {
    let row = sqlx::query(
        "SELECT sent_at, content FROM outbox_copy WHERE account_id = ? AND outbox_id = ?",
    )
    .bind(account_id)
    .bind(id)
    .fetch_optional(db)
    .await?;
    row.map(|r| {
        Ok(SentCopy {
            sent_at: r.try_get("sent_at")?,
            content: r.try_get("content")?,
        })
    })
    .transpose()
}

/// Die Kopie liegt in „Gesendet“.
pub async fn forget_sent_copy(db: &Db, account_id: &str, id: &str) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM outbox_copy WHERE account_id = ? AND outbox_id = ?")
        .bind(account_id)
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

/// Warum eine Mail auf den nächsten Versuch wartet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Waits {
    ForNextTry,
    /// Bis der Anbieter wieder Mails annimmt. Die Oberfläche sagt dann, ab wann.
    AtSendLimit,
}

/// Plant den nächsten Versuch in `delay_secs` Sekunden.
pub async fn retry_outbox_later(
    db: &Db,
    account_id: &str,
    id: &str,
    delay_secs: u64,
    waits: Waits,
    error: &str,
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE outbox SET attempts = attempts + 1, last_error = ?, at_send_limit = ?,
             next_attempt_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now', ?)
         WHERE account_id = ? AND id = ?",
    )
    .bind(error)
    .bind(waits == Waits::AtSendLimit)
    .bind(format!("+{delay_secs} seconds"))
    .bind(account_id)
    .bind(id)
    .execute(db)
    .await?;
    Ok(())
}

/// Hält die Mail an, bis jemand sie erneut versucht oder verwirft.
pub async fn fail_outbox(db: &Db, account_id: &str, id: &str, error: &str) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE outbox SET status = 'failed', attempts = attempts + 1, last_error = ?
         WHERE account_id = ? AND id = ?",
    )
    .bind(error)
    .bind(account_id)
    .bind(id)
    .execute(db)
    .await?;
    Ok(())
}

/// Hält eine Mail an, bei der offen ist, ob sie hinausging.
pub async fn doubt_outbox(db: &Db, account_id: &str, id: &str) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE outbox SET status = 'unclear', last_error = NULL
         WHERE account_id = ? AND id = ?",
    )
    .bind(account_id)
    .bind(id)
    .execute(db)
    .await?;
    Ok(())
}

/// Macht eine Mail sofort wieder fällig. Eine mit offenem Ausgang geht damit noch einmal
/// hinaus. Gibt `false` zurück, wenn es sie nicht gibt oder sie ein Entwurf ist.
pub async fn requeue_outbox(db: &Db, account_id: &str, id: &str) -> sqlx::Result<bool> {
    let result = sqlx::query(
        "UPDATE outbox SET status = 'queued',
             send_attempted = CASE WHEN status = 'unclear' THEN 0 ELSE send_attempted END,
             gmail_trace = CASE WHEN status = 'unclear' THEN NULL ELSE gmail_trace END,
             next_attempt_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
         WHERE account_id = ? AND id = ? AND status <> 'draft'",
    )
    .bind(account_id)
    .bind(id)
    .execute(db)
    .await?;
    Ok(result.rows_affected() > 0)
}

/// Eine Mail mit offenem Ausgang gilt als gesendet; es fehlt nur noch ihre Kopie. `false`,
/// wenn ihr Ausgang nicht (mehr) offen ist.
pub async fn confirm_outbox(db: &Db, account_id: &str, id: &str) -> sqlx::Result<bool> {
    let result = sqlx::query(
        "UPDATE outbox SET status = 'queued', accepted = 1,
             next_attempt_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
         WHERE account_id = ? AND id = ? AND status = 'unclear'",
    )
    .bind(account_id)
    .bind(id)
    .execute(db)
    .await?;
    Ok(result.rows_affected() > 0)
}

/// Sekunden, bis die nächste Mail, die noch nie versucht wurde, an der Reihe
/// ist; negativ, wenn ihr Zeitpunkt schon vorbei ist.
pub async fn next_first_attempt_in(db: &Db, account_id: &str) -> sqlx::Result<Option<f64>> {
    sqlx::query_scalar(
        "SELECT (julianday(min(next_attempt_at)) - julianday('now')) * 86400.0
         FROM outbox WHERE account_id = ? AND status = 'queued' AND attempts = 0",
    )
    .bind(account_id)
    .fetch_one(db)
    .await
}

/// Macht aus einer Mail, die noch auf ihren Zeitpunkt wartet, wieder einen
/// Entwurf. `false`, wenn sie schon an der Reihe war: Die Outbox nimmt nur
/// fällige Mails, eine zurückgeholte sendet sie also nie.
pub async fn recall_outbox(db: &Db, account_id: &str, id: &str) -> sqlx::Result<bool> {
    let result = sqlx::query(
        "UPDATE outbox SET status = 'draft', attempts = 0, last_error = NULL,
             updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
         WHERE account_id = ? AND id = ? AND status = 'queued' AND send_attempted = 0
           AND accepted = 0
           AND next_attempt_at > strftime('%Y-%m-%dT%H:%M:%fZ', 'now')",
    )
    .bind(account_id)
    .bind(id)
    .execute(db)
    .await?;
    Ok(result.rows_affected() > 0)
}

/// Macht Mails sofort fällig, die in höchstens `within_secs` Sekunden an der
/// Reihe wären. Gibt zurück, wie viele das sind.
pub async fn hurry_outbox(db: &Db, account_id: &str, within_secs: u32) -> sqlx::Result<u64> {
    let result = sqlx::query(
        "UPDATE outbox SET next_attempt_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
         WHERE account_id = ? AND status = 'queued' AND attempts = 0
           AND next_attempt_at <= strftime('%Y-%m-%dT%H:%M:%fZ', 'now', ?)",
    )
    .bind(account_id)
    .bind(format!("+{within_secs} seconds"))
    .execute(db)
    .await?;
    Ok(result.rows_affected())
}

/// Der Entwurf beim Anbieter gehört zu einer Mail, die gesendet werden soll.
pub async fn is_queued_draft(
    db: &Db,
    account_id: &str,
    remote_draft_id: &str,
) -> sqlx::Result<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM outbox
         WHERE account_id = ? AND remote_draft_id = ? AND status <> 'draft')",
    )
    .bind(account_id)
    .bind(remote_draft_id)
    .fetch_one(db)
    .await
}

pub async fn delete_outbox(db: &Db, account_id: &str, id: &str) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM outbox WHERE account_id = ? AND id = ?")
        .bind(account_id)
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

// ---------- Entwürfe ----------

/// Was `save_draft` getan hat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DraftSaved {
    Created,
    Updated,
    /// Unter der ID liegt eine Mail, die schon gesendet wird.
    NotADraft,
}

/// Legt einen Entwurf an oder ändert ihn. Jede Änderung erhöht die Revision,
/// damit der Hintergrund ihn erneut beim Anbieter speichert.
pub async fn save_draft(
    db: &Db,
    account_id: &str,
    id: &str,
    kind: ComposeKind,
    source_message_id: Option<&str>,
    content: &DraftContent,
) -> sqlx::Result<DraftSaved> {
    let mut tx = begin_write(db).await?;
    let status: Option<String> =
        sqlx::query_scalar("SELECT status FROM outbox WHERE account_id = ? AND id = ?")
            .bind(account_id)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
    let saved = match status.as_deref() {
        None => {
            sqlx::query(
                "INSERT INTO outbox (account_id, id, kind, source_message_id, subject,
                     to_recipients, cc_recipients, bcc_recipients, body_html, status,
                     revision, updated_at)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, 'draft', 1,
                         strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))",
            )
            .bind(account_id)
            .bind(id)
            .bind(kind.as_str())
            .bind(source_message_id)
            .bind(&content.subject)
            .bind(to_json(&Some(&content.to)))
            .bind(to_json(&Some(&content.cc)))
            .bind(to_json(&Some(&content.bcc)))
            .bind(&content.body_html)
            .execute(&mut *tx)
            .await?;
            DraftSaved::Created
        }
        Some("draft") => {
            update_content(&mut tx, account_id, id, content).await?;
            DraftSaved::Updated
        }
        Some(_) => DraftSaved::NotADraft,
    };
    tx.commit().await?;
    Ok(saved)
}

/// Legt einen Entwurf samt Anhängen zu einem anderen Konto; der Anbieter kennt
/// ihn dort noch nicht. `false`, wenn es keinen Entwurf mit dieser ID gibt.
pub async fn move_draft(db: &Db, account_id: &str, id: &str, to: &str) -> sqlx::Result<bool> {
    let mut tx = begin_write(db).await?;
    let moved = sqlx::query(
        "INSERT INTO outbox (account_id, id, kind, subject, to_recipients, cc_recipients,
             bcc_recipients, body_html, answers, status, revision, created_at, updated_at)
         SELECT ?3, id, kind, subject, to_recipients, cc_recipients,
             bcc_recipients, body_html, answers, status, revision + 1, created_at,
             strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
         FROM outbox WHERE account_id = ?1 AND id = ?2 AND status = 'draft'",
    )
    .bind(account_id)
    .bind(id)
    .bind(to)
    .execute(&mut *tx)
    .await?
    .rows_affected()
        > 0;
    if !moved {
        return Ok(false);
    }
    sqlx::query(
        "INSERT INTO outbox_attachment (account_id, outbox_id, id, name, content_type,
             content_id, size, content, created_at)
         SELECT ?3, outbox_id, id, name, content_type, content_id, size, content, created_at
         FROM outbox_attachment WHERE account_id = ?1 AND outbox_id = ?2 AND removed = 0
         ORDER BY created_at, rowid",
    )
    .bind(account_id)
    .bind(id)
    .bind(to)
    .execute(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM outbox WHERE account_id = ? AND id = ?")
        .bind(account_id)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(true)
}

async fn update_content(
    conn: &mut sqlx::SqliteConnection,
    account_id: &str,
    id: &str,
    content: &DraftContent,
) -> sqlx::Result<()> {
    sqlx::query(concat!(
        "UPDATE outbox SET subject = ?, to_recipients = ?, cc_recipients = ?,
             bcc_recipients = ?, body_html = ?, revision = revision + 1, updated_at = ",
        "strftime('%Y-%m-%dT%H:%M:%fZ', 'now')",
        " WHERE account_id = ? AND id = ?"
    ))
    .bind(&content.subject)
    .bind(to_json(&Some(&content.to)))
    .bind(to_json(&Some(&content.cc)))
    .bind(to_json(&Some(&content.bcc)))
    .bind(&content.body_html)
    .bind(account_id)
    .bind(id)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Macht aus einem Entwurf eine Mail zum Senden, mit dem zuletzt bearbeiteten
/// Inhalt; `send_at` wie bei `insert_outbox`. `false`, wenn es keinen Entwurf
/// mit dieser ID gibt.
pub async fn queue_draft(
    db: &Db,
    account_id: &str,
    id: &str,
    content: &DraftContent,
    send_at: Option<&str>,
) -> sqlx::Result<bool> {
    let mut tx = begin_write(db).await?;
    let is_draft: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM outbox WHERE account_id = ? AND id = ? AND status = 'draft')",
    )
    .bind(account_id)
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    if !is_draft {
        return Ok(false);
    }
    update_content(&mut tx, account_id, id, content).await?;
    sqlx::query(
        "UPDATE outbox SET status = 'queued', attempts = 0, last_error = NULL,
             next_attempt_at = coalesce(?, strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
         WHERE account_id = ? AND id = ?",
    )
    .bind(send_at)
    .bind(account_id)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(true)
}

/// Übernimmt einen Entwurf, der beim Anbieter schon existiert (etwa in
/// Outlook angefangen), als lokalen Entwurf. Er gilt als hochgeladen.
pub async fn adopt_draft(
    db: &Db,
    account_id: &str,
    id: &str,
    remote_draft_id: &str,
    content: &DraftContent,
) -> sqlx::Result<()> {
    let conn = &mut *db.acquire().await?;
    insert_adopted(conn, account_id, id, remote_draft_id, content, None).await
}

/// Wie [`adopt_draft`], samt Anhängen und Verweisen. Der Anbieter behält davon nichts: Schon
/// der nächste Stand ersetzt dort die ganze Mail.
pub async fn adopt_whole_draft(
    db: &Db,
    account_id: &str,
    id: &str,
    remote_draft_id: &str,
    content: &DraftContent,
    rest: &DraftRest,
) -> sqlx::Result<()> {
    let mut tx = begin_write(db).await?;
    let answers = Some(&rest.answers).filter(|answers| **answers != Answers::default());
    insert_adopted(&mut tx, account_id, id, remote_draft_id, content, answers).await?;
    if let Some(draft) = &rest.gmail {
        set_adopted_gmail_draft(&mut tx, account_id, id, remote_draft_id, draft).await?;
    }
    for (n, file) in rest.files.iter().enumerate() {
        sqlx::query(
            "INSERT INTO outbox_attachment (account_id, outbox_id, id, name, content_type,
                 content_id, size, content)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(account_id)
        .bind(id)
        .bind(format!("{id}-{n}"))
        .bind(&file.name)
        .bind(&file.media_type)
        .bind(&file.content_id)
        .bind(file.content.len() as i64)
        .bind(&file.content)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await
}

async fn insert_adopted(
    conn: &mut sqlx::SqliteConnection,
    account_id: &str,
    id: &str,
    remote_draft_id: &str,
    content: &DraftContent,
    answers: Option<&Answers>,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO outbox (account_id, id, kind, subject, to_recipients, cc_recipients,
             bcc_recipients, body_html, remote_draft_id, answers, status, revision,
             uploaded_revision, updated_at)
         VALUES (?, ?, 'new', ?, ?, ?, ?, ?, ?, ?, 'draft', 0, 0,
                 strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))",
    )
    .bind(account_id)
    .bind(id)
    .bind(&content.subject)
    .bind(to_json(&Some(&content.to)))
    .bind(to_json(&Some(&content.cc)))
    .bind(to_json(&Some(&content.bcc)))
    .bind(&content.body_html)
    .bind(remote_draft_id)
    .bind(to_json(&answers))
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Der lokale Entwurf zu einem Entwurf beim Anbieter, falls es einen gibt.
pub async fn draft_by_remote_id(
    db: &Db,
    account_id: &str,
    remote_draft_id: &str,
) -> sqlx::Result<Option<OutboxEntry>> {
    let row = sqlx::query(concat!(
        "SELECT ",
        outbox_columns!(),
        " FROM outbox WHERE account_id = ? AND remote_draft_id = ? AND status = 'draft'"
    ))
    .bind(account_id)
    .bind(remote_draft_id)
    .fetch_optional(db)
    .await?;
    row.as_ref().map(entry_from_row).transpose()
}

/// Ob ein Entwurf nur noch lokal liegt, obwohl der Mailserver ihn unverändert hatte: Ein
/// anderes Programm hat ihn gesendet, gelöscht oder geändert, und das Geänderte ist bei IMAP und
/// Gmail eine neue Mail. Der lokale Stand ist dann überholt. Bei Microsoft behält der Entwurf
/// seine ID.
macro_rules! overtaken_draft {
    () => {
        "(status = 'draft' AND revision = uploaded_revision AND last_error IS NULL
          AND remote_draft_id IS NOT NULL
          AND EXISTS (SELECT 1 FROM account a
                      WHERE a.id = outbox.account_id AND a.provider IN ('imap', 'google'))
          AND NOT EXISTS (SELECT 1 FROM message m
                          WHERE m.account_id = outbox.account_id AND m.id = remote_draft_id))"
    };
}

/// Löscht überholte Entwürfe. Nur beim Start, denn bis dahin kann einer noch offen sein; wer
/// ihn dort ändert, behält ihn.
pub async fn delete_overtaken_drafts(db: &Db) -> sqlx::Result<()> {
    sqlx::query(concat!("DELETE FROM outbox WHERE ", overtaken_draft!()))
        .execute(db)
        .await?;
    Ok(())
}

/// Alle Entwürfe außer überholten, zuletzt bearbeitete zuerst.
pub async fn list_drafts(db: &Db, account_id: &str) -> sqlx::Result<Vec<OutboxEntry>> {
    let rows = sqlx::query(concat!(
        "SELECT ",
        outbox_columns!(),
        " FROM outbox WHERE account_id = ? AND status = 'draft' AND NOT ",
        overtaken_draft!(),
        " ORDER BY updated_at DESC, id"
    ))
    .bind(account_id)
    .fetch_all(db)
    .await?;
    rows.iter().map(entry_from_row).collect()
}

/// Entwürfe mit Änderungen, die der Anbieter noch nicht hat.
pub async fn dirty_drafts(db: &Db, account_id: &str) -> sqlx::Result<Vec<OutboxEntry>> {
    let rows = sqlx::query(concat!(
        "SELECT ",
        outbox_columns!(),
        " FROM outbox WHERE account_id = ? AND status = 'draft' AND revision > uploaded_revision
         ORDER BY updated_at, id"
    ))
    .bind(account_id)
    .fetch_all(db)
    .await?;
    rows.iter().map(entry_from_row).collect()
}

/// Merkt sich, dass der Anbieter den Stand `revision` hat. Eine inzwischen
/// neuere lokale Änderung bleibt offen. `error` hält einen Fehler fest, der
/// erst mit der nächsten Änderung erneut versucht wird.
pub async fn set_draft_uploaded(
    db: &Db,
    account_id: &str,
    id: &str,
    revision: i64,
    error: Option<&str>,
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE outbox SET uploaded_revision = MAX(uploaded_revision, ?), last_error = ?
         WHERE account_id = ? AND id = ?",
    )
    .bind(revision)
    .bind(error)
    .bind(account_id)
    .bind(id)
    .execute(db)
    .await?;
    Ok(())
}

/// Gleich legt Daylane den Stand `revision` auf den Mailserver.
pub async fn begin_draft(db: &Db, account_id: &str, id: &str, revision: i64) -> sqlx::Result<()> {
    sqlx::query("UPDATE outbox SET draft_attempt = ? WHERE account_id = ? AND id = ?")
        .bind(revision)
        .bind(account_id)
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

/// Der begonnene Stand liegt auf dem Mailserver, als `message`; `None`, wenn er dort nicht
/// wiederzufinden ist.
pub async fn finish_draft(
    db: &Db,
    account_id: &str,
    id: &str,
    message: Option<&Message>,
) -> sqlx::Result<()> {
    let mut tx = begin_write(db).await?;
    if let Some(message) = message {
        upsert_synced_message(&mut tx, account_id, message).await?;
        // Der gespeicherte Text ist der vom Stand davor.
        sqlx::query("DELETE FROM message_body WHERE account_id = ? AND message_id = ?")
            .bind(account_id)
            .bind(&message.id)
            .execute(&mut *tx)
            .await?;
    }
    sqlx::query(
        "UPDATE outbox SET remote_draft_id = ?, draft_attempt = NULL
         WHERE account_id = ? AND id = ?",
    )
    .bind(message.map(|m| &m.id))
    .bind(account_id)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await
}

/// Zählt eine Änderung an den Anhängen als Änderung des Entwurfs.
async fn touch(
    conn: &mut sqlx::SqliteConnection,
    account_id: &str,
    outbox_id: &str,
) -> sqlx::Result<()> {
    sqlx::query(concat!(
        "UPDATE outbox SET revision = revision + 1, updated_at = ",
        "strftime('%Y-%m-%dT%H:%M:%fZ', 'now')",
        " WHERE account_id = ? AND id = ?"
    ))
    .bind(account_id)
    .bind(outbox_id)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

// ---------- Anhänge ----------

/// Ein Anhang einer ausgehenden Mail, ohne Inhalt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutboxAttachment {
    pub id: String,
    pub name: String,
    pub content_type: String,
    pub size: i64,
    /// Bild im Mailtext, der mit `cid:` darauf verweist; `None` bei gewöhnlichen Anhängen.
    pub content_id: Option<String>,
    pub remote_id: Option<String>,
    pub upload_attempted: bool,
    /// Wartet darauf, beim Anbieter gelöscht zu werden.
    pub removed: bool,
}

impl OutboxAttachment {
    pub fn info(&self) -> FileInfo<'_> {
        FileInfo {
            name: &self.name,
            content_type: &self.content_type,
            content_id: self.content_id.as_deref(),
        }
    }
}

/// Hängt eine Datei an einen Entwurf. `false`, wenn es keinen Entwurf mit
/// dieser ID gibt.
pub async fn add_attachment(
    db: &Db,
    account_id: &str,
    outbox_id: &str,
    id: &str,
    file: FileInfo<'_>,
    content: &[u8],
) -> sqlx::Result<bool> {
    let mut tx = begin_write(db).await?;
    let inserted = sqlx::query(
        "INSERT INTO outbox_attachment (account_id, outbox_id, id, name, content_type, content_id,
             size, content)
         SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8
         WHERE EXISTS (SELECT 1 FROM outbox WHERE account_id = ?1 AND id = ?2 AND status = 'draft')",
    )
    .bind(account_id)
    .bind(outbox_id)
    .bind(id)
    .bind(file.name)
    .bind(file.content_type)
    .bind(file.content_id)
    .bind(content.len() as i64)
    .bind(content)
    .execute(&mut *tx)
    .await?
    .rows_affected()
        > 0;
    if inserted {
        touch(&mut tx, account_id, outbox_id).await?;
    }
    tx.commit().await?;
    Ok(inserted)
}

/// Entfernt einen Anhang von einem Entwurf. Ist er schon beim Anbieter, wird
/// er nur markiert und dort im Hintergrund gelöscht.
pub async fn remove_attachment(
    db: &Db,
    account_id: &str,
    outbox_id: &str,
    id: &str,
) -> sqlx::Result<()> {
    let mut tx = begin_write(db).await?;
    sqlx::query(
        "DELETE FROM outbox_attachment
         WHERE account_id = ? AND outbox_id = ? AND id = ?
           AND remote_id IS NULL AND upload_attempted = 0",
    )
    .bind(account_id)
    .bind(outbox_id)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE outbox_attachment SET removed = 1 WHERE account_id = ? AND outbox_id = ? AND id = ?",
    )
    .bind(account_id)
    .bind(outbox_id)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    touch(&mut tx, account_id, outbox_id).await?;
    tx.commit().await?;
    Ok(())
}

/// Anhänge einer Mail samt entfernten, in der Reihenfolge des Anhängens.
pub async fn outbox_attachments(
    db: &Db,
    account_id: &str,
    outbox_id: &str,
) -> sqlx::Result<Vec<OutboxAttachment>> {
    let rows = sqlx::query(
        "SELECT id, name, content_type, content_id, size, remote_id, upload_attempted, removed
         FROM outbox_attachment WHERE account_id = ? AND outbox_id = ?
         ORDER BY created_at, rowid",
    )
    .bind(account_id)
    .bind(outbox_id)
    .fetch_all(db)
    .await?;
    rows.iter()
        .map(|r| {
            Ok(OutboxAttachment {
                id: r.try_get("id")?,
                name: r.try_get("name")?,
                content_type: r.try_get("content_type")?,
                content_id: r.try_get("content_id")?,
                size: r.try_get("size")?,
                remote_id: r.try_get("remote_id")?,
                upload_attempted: r.try_get("upload_attempted")?,
                removed: r.try_get("removed")?,
            })
        })
        .collect()
}

/// `len` Bytes des Inhalts ab `offset`; weniger am Ende der Datei.
pub async fn attachment_chunk(
    db: &Db,
    account_id: &str,
    outbox_id: &str,
    id: &str,
    offset: u64,
    len: u64,
) -> sqlx::Result<Vec<u8>> {
    // substr zählt ab 1 und schneidet BLOBs bytegenau.
    sqlx::query_scalar(
        "SELECT substr(content, ?, ?) FROM outbox_attachment
         WHERE account_id = ? AND outbox_id = ? AND id = ?",
    )
    .bind(offset as i64 + 1)
    .bind(len as i64)
    .bind(account_id)
    .bind(outbox_id)
    .bind(id)
    .fetch_optional(db)
    .await
    .map(Option::unwrap_or_default)
}

pub async fn set_attachment_upload_attempted(
    db: &Db,
    account_id: &str,
    outbox_id: &str,
    id: &str,
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE outbox_attachment SET upload_attempted = 1
         WHERE account_id = ? AND outbox_id = ? AND id = ?",
    )
    .bind(account_id)
    .bind(outbox_id)
    .bind(id)
    .execute(db)
    .await?;
    Ok(())
}

/// Merkt sich den Anhang beim Anbieter; `None` heißt: neu hochladen.
pub async fn set_attachment_remote_id(
    db: &Db,
    account_id: &str,
    outbox_id: &str,
    id: &str,
    remote_id: Option<&str>,
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE outbox_attachment SET remote_id = ?4,
             upload_attempted = CASE WHEN ?4 IS NULL THEN 0 ELSE upload_attempted END
         WHERE account_id = ?1 AND outbox_id = ?2 AND id = ?3",
    )
    .bind(account_id)
    .bind(outbox_id)
    .bind(id)
    .bind(remote_id)
    .execute(db)
    .await?;
    Ok(())
}

/// Ohne Entwurf beim Anbieter gibt es dort auch keine Anhänge mehr.
pub async fn forget_remote_attachments(
    db: &Db,
    account_id: &str,
    outbox_id: &str,
) -> sqlx::Result<()> {
    sqlx::query(
        "DELETE FROM outbox_attachment WHERE account_id = ? AND outbox_id = ? AND removed = 1",
    )
    .bind(account_id)
    .bind(outbox_id)
    .execute(db)
    .await?;
    sqlx::query(
        "UPDATE outbox_attachment SET remote_id = NULL, upload_attempted = 0
         WHERE account_id = ? AND outbox_id = ?",
    )
    .bind(account_id)
    .bind(outbox_id)
    .execute(db)
    .await?;
    Ok(())
}

pub async fn delete_attachment_row(
    db: &Db,
    account_id: &str,
    outbox_id: &str,
    id: &str,
) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM outbox_attachment WHERE account_id = ? AND outbox_id = ? AND id = ?")
        .bind(account_id)
        .bind(outbox_id)
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

fn entry_from_row(r: &sqlx::sqlite::SqliteRow) -> sqlx::Result<OutboxEntry> {
    let kind: String = r.try_get("kind")?;
    let status: String = r.try_get("status")?;
    let recipients = |column: &str| -> sqlx::Result<Vec<Recipient>> {
        Ok(from_json(r.try_get(column)?)?.unwrap_or_default())
    };
    Ok(OutboxEntry {
        id: r.try_get("id")?,
        kind: ComposeKind::parse(&kind)
            .ok_or_else(|| sqlx::Error::Decode(texts::mail::unknown_outbox_kind(&kind).into()))?,
        source_message_id: r.try_get("source_message_id")?,
        content: DraftContent {
            subject: r.try_get("subject")?,
            to: recipients("to_recipients")?,
            cc: recipients("cc_recipients")?,
            bcc: recipients("bcc_recipients")?,
            body_html: r.try_get("body_html")?,
        },
        quoted_html: r.try_get("quoted_html")?,
        remote_draft_id: r.try_get("remote_draft_id")?,
        send_attempted: r.try_get("send_attempted")?,
        accepted: r.try_get("accepted")?,
        status: OutboxStatus::parse(&status),
        attempts: r.try_get("attempts")?,
        last_error: r.try_get("last_error")?,
        at_send_limit: r.try_get("at_send_limit")?,
        created_at: r.try_get("created_at")?,
        next_attempt_at: r.try_get("next_attempt_at")?,
        revision: r.try_get("revision")?,
        uploaded_revision: r.try_get("uploaded_revision")?,
        draft_attempt: r.try_get("draft_attempt")?,
        draft_key: r.try_get("draft_key")?,
        gmail_draft_id: r.try_get("gmail_draft_id")?,
        gmail_thread: match r.try_get("gmail_thread_id")? {
            Some(id) => Some(GmailThread {
                id,
                subject: r
                    .try_get::<Option<String>, _>("gmail_thread_subject")?
                    .unwrap_or_default(),
            }),
            None => None,
        },
        gmail_trace: from_json(r.try_get("gmail_trace")?)?,
        answers: from_json(r.try_get("answers")?)?,
        updated_at: r.try_get("updated_at")?,
    })
}
