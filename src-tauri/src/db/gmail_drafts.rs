//! Entwürfe bei Gmail. `remote_draft_id` ist dort die ID der Mail im Entwurf: Sie wechselt mit
//! jedem Speichern, und Listen und Oberfläche kennen nur sie. Die ID des Entwurfs bleibt und
//! steht daneben (`gmail_draft_id`).
//!
//! Solange offen ist, ob ein Stand ankam, steht er in `draft_attempt`, und `draft_key` sagt,
//! woran er zu erkennen ist. Wer ihm zuerst begegnet, der Abgleich oder der nächste Lauf der
//! Outbox, ordnet ihn zu.

use sqlx::SqliteConnection;

use super::gmail::store_labeled;
use super::{
    Db, begin_write, delete_message_anywhere, forget_missing_mail, message_exists, to_json,
};
use crate::mail_header::draft_key;
use crate::model::{GmailDraft, GmailThread, GmailTrace, Message};

/// Ein Stand, der gleich hinausgeht.
pub struct DraftAttempt<'a> {
    pub revision: i64,
    /// Siehe [`draft_key`].
    pub key: i64,
    /// Der Entwurf, den er ersetzt; `None`, wenn er ein neuer wird.
    pub draft_id: Option<&'a str>,
    pub thread: Option<&'a GmailThread>,
    pub trace: &'a GmailTrace,
}

/// Ob schon ein Stand, von dem offen ist, ob er ankam, an `key` zu erkennen wäre.
pub async fn is_gmail_draft_awaited(db: &Db, account_id: &str, key: i64) -> sqlx::Result<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM outbox
         WHERE account_id = ? AND draft_key = ? AND draft_attempt IS NOT NULL)",
    )
    .bind(account_id)
    .bind(key)
    .fetch_one(db)
    .await
}

pub async fn begin_gmail_draft(
    db: &Db,
    account_id: &str,
    outbox_id: &str,
    attempt: &DraftAttempt<'_>,
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE outbox SET draft_attempt = ?, draft_key = ?, gmail_draft_id = ?,
             gmail_thread_id = ?, gmail_thread_subject = ?, gmail_trace = ?
         WHERE account_id = ? AND id = ?",
    )
    .bind(attempt.revision)
    .bind(attempt.key)
    .bind(attempt.draft_id)
    .bind(attempt.thread.map(|thread| &thread.id))
    .bind(attempt.thread.map(|thread| &thread.subject))
    .bind(to_json(&Some(attempt.trace)))
    .bind(account_id)
    .bind(outbox_id)
    .execute(db)
    .await?;
    Ok(())
}

/// Der Stand kam sicher nicht an; zu suchen ist er nicht, und der Entwurf lag bis zuletzt in der
/// bisherigen Unterhaltung.
pub async fn drop_draft_attempt(db: &Db, account_id: &str, outbox_id: &str) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE outbox SET draft_attempt = NULL, draft_key = NULL,
             gmail_trace = json_set(gmail_trace, '$.isOpen', json('false'))
         WHERE account_id = ? AND id = ?",
    )
    .bind(account_id)
    .bind(outbox_id)
    .execute(db)
    .await?;
    Ok(())
}

/// Ein Stand, den Gmail hat.
pub struct StoredDraft<'a> {
    pub revision: i64,
    pub draft_id: &'a str,
    /// Die Mail darin.
    pub message: &'a Message,
    /// Sonst hat jemand den Entwurf bei Gmail schon wieder geändert oder gelöscht.
    pub is_current: bool,
    /// Die neue Unterhaltung, wenn es die bisherige nicht mehr gibt.
    pub thread: Option<&'a GmailThread>,
}

/// Setzt die Mail dieses Stands an die Stelle der vorigen.
pub async fn store_gmail_draft(
    db: &Db,
    account_id: &str,
    outbox_id: &str,
    stored: &StoredDraft<'_>,
) -> sqlx::Result<()> {
    let id = stored.message.id.as_str();
    let mut tx = begin_write(db).await?;
    if !stored.is_current {
        delete_message_anywhere(&mut tx, account_id, id).await?;
    } else if !message_exists(&mut tx, account_id, id).await? {
        store_labeled(&mut tx, account_id, stored.message).await?;
    }
    replace(
        &mut tx,
        account_id,
        outbox_id,
        stored.message,
        stored.revision,
    )
    .await?;
    sqlx::query(
        "UPDATE outbox SET gmail_draft_id = ?,
             gmail_thread_id = COALESCE(?, gmail_thread_id),
             gmail_thread_subject = COALESCE(?, gmail_thread_subject)
         WHERE account_id = ? AND id = ?",
    )
    .bind(stored.draft_id)
    .bind(stored.thread.map(|thread| &thread.id))
    .bind(stored.thread.map(|thread| &thread.subject))
    .bind(account_id)
    .bind(outbox_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await
}

/// Den Entwurf gibt es bei Gmail nicht mehr so, wie Daylane ihn kennt. Der lokale wird beim
/// nächsten Speichern ein neuer, in derselben Unterhaltung. `gmail_trace` bleibt: Vor dem Senden
/// zeigt sich daran, ob der Entwurf gelöscht oder im Browser gesendet wurde. Auch `is_open` gilt
/// weiter, obwohl `draft_attempt` geht, denn das Nachsehen gelingt vielleicht erst später.
pub async fn lose_gmail_draft(db: &Db, account_id: &str, outbox_id: &str) -> sqlx::Result<()> {
    let mut tx = begin_write(db).await?;
    lose(&mut tx, account_id, outbox_id).await?;
    tx.commit().await
}

async fn lose(conn: &mut SqliteConnection, account_id: &str, outbox_id: &str) -> sqlx::Result<()> {
    forget_previous(conn, account_id, outbox_id, None).await?;
    sqlx::query(
        "UPDATE outbox SET remote_draft_id = NULL, gmail_draft_id = NULL, draft_attempt = NULL,
             draft_key = NULL, uploaded_revision = -1
         WHERE account_id = ? AND id = ?",
    )
    .bind(account_id)
    .bind(outbox_id)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Die Mail ging als `sent_id` hinaus; sie geht nie wieder hinaus, und ihren Entwurf gibt es nicht
/// mehr. Die übrigen Einträge halten sie nicht für die eigene.
pub async fn finish_gmail_send(
    db: &Db,
    account_id: &str,
    outbox_id: &str,
    sent_id: &str,
) -> sqlx::Result<()> {
    let mut tx = begin_write(db).await?;
    forget_previous(&mut tx, account_id, outbox_id, None).await?;
    sqlx::query(
        "UPDATE outbox SET accepted = 1, remote_draft_id = NULL, gmail_draft_id = NULL
         WHERE account_id = ? AND id = ?",
    )
    .bind(account_id)
    .bind(outbox_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE outbox SET gmail_trace = json_insert(gmail_trace, '$.others[#]', ?)
         WHERE account_id = ? AND id <> ? AND gmail_trace IS NOT NULL",
    )
    .bind(sent_id)
    .bind(account_id)
    .bind(outbox_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await
}

/// Ein gelöschter Entwurf verschwindet, auch wenn er noch zu holen war.
pub async fn forget_gmail_draft(db: &Db, account_id: &str, message_id: &str) -> sqlx::Result<()> {
    let mut tx = begin_write(db).await?;
    delete_message_anywhere(&mut tx, account_id, message_id).await?;
    forget_missing_mail(&mut tx, account_id, message_id).await?;
    tx.commit().await
}

/// Ordnet eine Mail dem Eintrag zu, der auf sie wartet. Nur wenn es genau einen gibt: Lieber
/// liegt ein Entwurf doppelt bei Gmail, als dass ein fremder verschwindet.
pub(super) async fn claim_gmail_draft(
    conn: &mut SqliteConnection,
    account_id: &str,
    message: &Message,
) -> sqlx::Result<()> {
    let waiting: Vec<(String, i64)> = sqlx::query_as(
        "SELECT id, draft_attempt FROM outbox
         WHERE account_id = ? AND draft_key = ? AND draft_attempt IS NOT NULL
           AND remote_draft_id IS NOT ?",
    )
    .bind(account_id)
    .bind(draft_key(message))
    .bind(&message.id)
    .fetch_all(&mut *conn)
    .await?;
    if let [(outbox_id, revision)] = &waiting[..] {
        replace(conn, account_id, outbox_id, message, *revision).await?;
    }
    Ok(())
}

/// Ergänzt einen eben übernommenen Entwurf. Ein älterer Eintrag zu ihm ist überholt; hat er
/// eigene Änderungen, wird er ein neuer Entwurf.
pub(super) async fn set_adopted_gmail_draft(
    conn: &mut SqliteConnection,
    account_id: &str,
    outbox_id: &str,
    message_id: &str,
    draft: &GmailDraft,
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE outbox SET gmail_draft_id = ?, gmail_thread_id = ?, gmail_thread_subject = ?,
             gmail_trace = ?
         WHERE account_id = ? AND id = ?",
    )
    .bind(&draft.id)
    .bind(draft.thread.as_ref().map(|thread| &thread.id))
    .bind(draft.thread.as_ref().map(|thread| &thread.subject))
    .bind(to_json(&draft.trace))
    .bind(account_id)
    .bind(outbox_id)
    .execute(&mut *conn)
    .await?;
    // Was gerade unterwegs ist, klärt sich mit der Antwort.
    let earlier: Vec<(String, bool)> = sqlx::query_as(
        "SELECT id, revision = uploaded_revision AND last_error IS NULL FROM outbox
         WHERE account_id = ? AND gmail_draft_id = ? AND id <> ? AND status = 'draft'
           AND draft_attempt IS NULL",
    )
    .bind(account_id)
    .bind(&draft.id)
    .bind(outbox_id)
    .fetch_all(&mut *conn)
    .await?;
    for (id, is_overtaken) in earlier {
        forget_previous(conn, account_id, &id, Some(message_id)).await?;
        if is_overtaken {
            sqlx::query("DELETE FROM outbox WHERE account_id = ? AND id = ?")
                .bind(account_id)
                .bind(&id)
                .execute(&mut *conn)
                .await?;
        } else {
            sqlx::query("UPDATE outbox SET remote_draft_id = NULL WHERE account_id = ? AND id = ?")
                .bind(account_id)
                .bind(&id)
                .execute(&mut *conn)
                .await?;
            lose(conn, account_id, &id).await?;
        }
    }
    Ok(())
}

/// Der Eintrag steht ab jetzt für die Mail `message`, den Stand `revision`.
async fn replace(
    conn: &mut SqliteConnection,
    account_id: &str,
    outbox_id: &str,
    message: &Message,
    revision: i64,
) -> sqlx::Result<()> {
    forget_previous(conn, account_id, outbox_id, Some(&message.id)).await?;
    // Zu holen ist sie nicht mehr.
    forget_missing_mail(conn, account_id, &message.id).await?;
    sqlx::query(
        "UPDATE outbox SET remote_draft_id = ?, draft_attempt = NULL, draft_key = NULL,
             uploaded_revision = MAX(uploaded_revision, ?), last_error = NULL,
             gmail_trace = json_set(gmail_trace, '$.threadId', ?, '$.isOpen', json('false'))
         WHERE account_id = ? AND id = ?",
    )
    .bind(&message.id)
    .bind(revision)
    .bind(&message.conversation_id)
    .bind(account_id)
    .bind(outbox_id)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Entfernt die bisherige Mail des Entwurfs, außer sie ist selbst schon `kept`.
async fn forget_previous(
    conn: &mut SqliteConnection,
    account_id: &str,
    outbox_id: &str,
    kept: Option<&str>,
) -> sqlx::Result<()> {
    let previous: Option<Option<String>> =
        sqlx::query_scalar("SELECT remote_draft_id FROM outbox WHERE account_id = ? AND id = ?")
            .bind(account_id)
            .bind(outbox_id)
            .fetch_optional(&mut *conn)
            .await?;
    if let Some(id) = previous.flatten().filter(|id| Some(id.as_str()) != kept) {
        delete_message_anywhere(conn, account_id, &id).await?;
        forget_missing_mail(conn, account_id, &id).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::{
        MissingMail, get_outbox, note_changed_mail, open_in_memory, save_draft, upsert_account,
        upsert_synced_message,
    };
    use super::*;
    use crate::model::{ComposeKind, DraftContent};

    const ACCOUNT: &str = "google-1";

    async fn db() -> Db {
        let db = open_in_memory().await;
        upsert_account(&db, ACCOUNT, "jana@example.org", None)
            .await
            .unwrap();
        db
    }

    fn draft(id: &str, subject: &str) -> Message {
        Message {
            id: id.into(),
            folder_id: "DRAFT".into(),
            subject: Some(subject.into()),
            sent_at: Some("2026-12-25T09:00:00Z".into()),
            labels: Some(vec!["DRAFT".into()]),
            ..Message::default()
        }
    }

    /// Eine Antwort, in der die Mail steht, kommt an; vermerkt ist sie, wenn sie noch fehlt.
    async fn fetched(db: &Db, message: &Message, is_noted: bool) -> bool {
        let mut conn = db.acquire().await.unwrap();
        if is_noted {
            let missing = MissingMail {
                id: message.id.clone(),
                has_attachments: None,
                is_new: true,
            };
            note_changed_mail(&mut conn, ACCOUNT, &missing)
                .await
                .unwrap();
        }
        upsert_synced_message(&mut conn, ACCOUNT, message)
            .await
            .unwrap();
        message_exists(&mut conn, ACCOUNT, &message.id)
            .await
            .unwrap()
    }

    /// Ein Stand, der hinausging, und die Mail dazu.
    async fn waiting(db: &Db, outbox_id: &str, subject: &str) {
        let content = DraftContent {
            subject: subject.into(),
            to: Vec::new(),
            cc: Vec::new(),
            bcc: Vec::new(),
            body_html: String::new(),
        };
        save_draft(db, ACCOUNT, outbox_id, ComposeKind::New, None, &content)
            .await
            .unwrap();
        let attempt = DraftAttempt {
            revision: 1,
            key: draft_key(&draft("", subject)),
            draft_id: None,
            thread: None,
            trace: &GmailTrace {
                history_id: "7".into(),
                began_at: 0,
                thread_id: None,
                is_open: true,
                key: 0,
                others: Vec::new(),
            },
        };
        begin_gmail_draft(db, ACCOUNT, outbox_id, &attempt)
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn a_replaced_draft_does_not_come_back_with_a_late_answer() {
        let db = db().await;
        let former = draft("d-1", "Probe");
        assert!(fetched(&db, &former, true).await);
        waiting(&db, "a", "Probe am Montag").await;
        for message in [&former, &draft("d-2", "Probe am Montag")] {
            let stored = StoredDraft {
                revision: 1,
                draft_id: "r-1",
                message,
                is_current: true,
                thread: None,
            };
            store_gmail_draft(&db, ACCOUNT, "a", &stored).await.unwrap();
        }
        assert!(!fetched(&db, &former, false).await);
        assert!(fetched(&db, &draft("d-2", "Probe am Montag"), false).await);
    }

    #[tokio::test]
    async fn only_one_waiting_draft_claims_a_mail() {
        let db = db().await;
        waiting(&db, "a", "Probe").await;
        waiting(&db, "b", "Auftritt").await;
        waiting(&db, "c", "Auftritt").await;
        for (n, subject) in ["Probe", "Auftritt", "Chor"].into_iter().enumerate() {
            assert!(fetched(&db, &draft(&format!("d-{n}"), subject), true).await);
        }
        for (id, expected) in [("a", Some("d-0")), ("b", None), ("c", None)] {
            let entry = get_outbox(&db, ACCOUNT, id).await.unwrap().unwrap();
            assert_eq!(entry.remote_draft_id.as_deref(), expected);
            assert_eq!(entry.draft_attempt.is_none(), expected.is_some());
        }
    }
}
