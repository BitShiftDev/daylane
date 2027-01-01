//! Einplanen: Platz und Kennzeichnung gehören zusammen, auch beim Verlegen,
//! Archivieren und wenn in der Konversation etwas Neues ankommt.

use super::*;
use crate::model::{MailAction, MailOp, PendingChange};
use crate::sync::mail_ops::{ActionError, affected_messages, queue_action};
use crate::sync::mail_plan::{plan, unplan};

const ACCOUNT: &str = "acc-1";
const TEN: &str = "2026-12-22T10:00:00Z";
const NOON: &str = "2026-12-22T12:00:00Z";

/// Posteingang mit `a` (Konversation c1) und `flagged` (schon gekennzeichnet),
/// dazu das Archiv.
async fn setup() -> Db {
    let db = db::open_in_memory().await;
    db::upsert_account(&db, ACCOUNT, "alex@example.org", None)
        .await
        .unwrap();
    for id in ["inbox", "archive"] {
        let folder = MailFolder {
            id: id.into(),
            ..MailFolder::default()
        };
        let mut conn = db.acquire().await.unwrap();
        db::upsert_folder(&mut conn, ACCOUNT, &folder)
            .await
            .unwrap();
        drop(conn);
        db::set_well_known_folder(&db, ACCOUNT, id, id)
            .await
            .unwrap();
    }
    add(&db, "a", Some("c1"), "2026-12-21T08:00:00Z", "notFlagged").await;
    add(&db, "flagged", None, "2026-12-21T09:00:00Z", "flagged").await;
    db
}

async fn add(db: &Db, id: &str, conversation: Option<&str>, at: &str, flag: &str) {
    let message = Message {
        id: id.into(),
        folder_id: "inbox".into(),
        conversation_id: conversation.map(Into::into),
        subject: Some(format!("Betreff {id}")),
        received_at: Some(at.into()),
        flag_status: Some(flag.into()),
        ..Message::default()
    };
    let mut conn = db.acquire().await.unwrap();
    db::upsert_message(&mut conn, ACCOUNT, &message)
        .await
        .unwrap();
}

async fn plans(db: &Db) -> Vec<(String, String)> {
    db::mail_plans(db, ACCOUNT)
        .await
        .unwrap()
        .into_iter()
        .map(|p| (p.message_id, p.start_at))
        .collect()
}

async fn is_flagged(db: &Db, id: &str) -> bool {
    let message = db::get_message(db, ACCOUNT, id).await.unwrap().unwrap();
    message.flag_status.as_deref() == Some("flagged")
}

async fn ops(db: &Db) -> Vec<MailOp> {
    db::list_pending_ops(db, ACCOUNT)
        .await
        .unwrap()
        .into_iter()
        .filter_map(|op| match op.op {
            PendingChange::Mail(op) => Some(op),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn planning_flags_and_unplanning_unflags() {
    let db = setup().await;
    assert!(plan(&db, ACCOUNT, "a", NOON, true, "op-1").await.unwrap());
    // Verlegen kennzeichnet nicht noch einmal, merkt sich aber, woher es kam.
    assert!(!plan(&db, ACCOUNT, "a", TEN, true, "op-2").await.unwrap());
    assert_eq!(plans(&db).await, [("a".into(), TEN.into())]);
    assert!(is_flagged(&db, "a").await);
    assert_eq!(ops(&db).await, [MailOp::SetFlag { flagged: true }]);

    assert!(unplan(&db, ACCOUNT, "a", "op-3").await.unwrap());
    assert!(plans(&db).await.is_empty());
    assert!(!is_flagged(&db, "a").await);
    assert_eq!(ops(&db).await, [MailOp::SetFlag { flagged: false }]);
}

#[tokio::test]
async fn own_flag_survives() {
    let db = setup().await;
    assert!(
        !plan(&db, ACCOUNT, "flagged", TEN, true, "op-1")
            .await
            .unwrap()
    );
    assert!(!unplan(&db, ACCOUNT, "flagged", "op-2").await.unwrap());
    assert!(is_flagged(&db, "flagged").await);
    assert!(ops(&db).await.is_empty());
}

#[tokio::test]
async fn archiving_clears_plan_and_flag() {
    let db = setup().await;
    plan(&db, ACCOUNT, "a", TEN, true, "op-1").await.unwrap();
    plan(&db, ACCOUNT, "flagged", NOON, true, "op-2")
        .await
        .unwrap();
    let mut messages = Vec::new();
    for id in ["a", "flagged"] {
        messages.push(db::get_message(&db, ACCOUNT, id).await.unwrap().unwrap());
    }
    let mut n = 10;
    let changed = queue_action(&db, ACCOUNT, &messages, &MailAction::Archive, || {
        n += 1;
        format!("op-{n}")
    })
    .await
    .unwrap();
    assert_eq!(changed, 2);
    assert!(!is_flagged(&db, "a").await);
    assert!(is_flagged(&db, "flagged").await);

    // Zurück im Posteingang liegt sie wieder ohne Platz da.
    let archived = db::get_message(&db, ACCOUNT, "a").await.unwrap().unwrap();
    let back = MailAction::Move {
        folder_id: "inbox".into(),
    };
    queue_action(&db, ACCOUNT, &[archived], &back, || "op-20".into())
        .await
        .unwrap();
    assert!(plans(&db).await.is_empty());
}

/// Jemand hat die Mail anderswo weggeräumt, oder die Ansicht ist noch nicht so weit.
#[tokio::test]
async fn done_ends_the_plan_of_mail_that_is_already_filed() {
    for provider in ["microsoft", "imap"] {
        let db = setup().await;
        sqlx::query("UPDATE account SET provider = ?")
            .bind(provider)
            .execute(&db)
            .await
            .unwrap();
        plan(&db, ACCOUNT, "a", TEN, true, "op-1").await.unwrap();
        plan(&db, ACCOUNT, "flagged", NOON, true, "op-2")
            .await
            .unwrap();
        add(&db, "b", Some("c1"), "2026-12-22T07:00:00Z", "notFlagged").await;
        add(&db, "c", Some("c1"), "2026-12-22T08:00:00Z", "notFlagged").await;
        sqlx::query("DELETE FROM pending_op")
            .execute(&db)
            .await
            .unwrap();
        sqlx::query("UPDATE message SET folder_id = 'archive' WHERE id IN ('a', 'flagged')")
            .execute(&db)
            .await
            .unwrap();
        let done = async |id: &str, whole, action: &MailAction| {
            let ids = [id.to_owned()];
            let mails = affected_messages(&db, ACCOUNT, "inbox", &ids, whole, action)
                .await
                .unwrap();
            let mut n = 10;
            let next_id = || {
                n += 1;
                format!("op-{id}-{n}")
            };
            queue_action(&db, ACCOUNT, &mails, action, next_id)
                .await
                .unwrap()
        };
        let planned = async || db::planned_messages(&db, ACCOUNT).await.unwrap().len();

        // Einzeln gilt es nur der einen Mail, mit der Konversation auch der eingeplanten.
        assert_eq!(done("b", false, &MailAction::Archive).await, 1);
        assert_eq!(planned().await, 2);
        assert_eq!(done("c", true, &MailAction::Archive).await, 2, "{provider}");
        assert_eq!(planned().await, 1);
        assert!(!is_flagged(&db, "a").await);
        let unflag = MailOp::SetFlag { flagged: false };
        assert!(ops(&db).await.contains(&unflag), "{provider}");

        // Die eigene Kennzeichnung bleibt; auch ein gewählter Ordner statt des Archivs zählt.
        let before = ops(&db).await;
        let folder_id = "archive".to_owned();
        let to_folder = MailAction::Move { folder_id };
        assert_eq!(done("flagged", true, &to_folder).await, 0);
        assert_eq!(planned().await, 0);
        assert!(is_flagged(&db, "flagged").await);
        assert_eq!(ops(&db).await, before);
    }
}

#[tokio::test]
async fn newer_mail_in_the_conversation_brings_it_back() {
    let db = setup().await;
    plan(&db, ACCOUNT, "a", TEN, true, "op-1").await.unwrap();
    add(&db, "b", Some("c1"), "2026-12-22T07:00:00Z", "notFlagged").await;
    assert!(plans(&db).await.is_empty());
    plan(&db, ACCOUNT, "b", NOON, true, "op-2").await.unwrap();
    assert_eq!(plans(&db).await, [("b".into(), NOON.into())]);
}

#[tokio::test]
async fn only_mails_in_the_inbox() {
    let db = setup().await;
    let message = db::get_message(&db, ACCOUNT, "a").await.unwrap().unwrap();
    queue_action(&db, ACCOUNT, &[message], &MailAction::Archive, || {
        "op-1".into()
    })
    .await
    .unwrap();
    for id in ["a", "fehlt"] {
        let result = plan(&db, ACCOUNT, id, TEN, true, "op-2").await;
        assert!(matches!(result, Err(ActionError::Invalid(_))), "{id}");
    }
    assert!(!unplan(&db, ACCOUNT, "fehlt", "op-3").await.unwrap());
    db::remove_account(&db, ACCOUNT).await.unwrap();
}
