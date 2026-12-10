use std::time::Duration;

use super::outbox::insert_above_quote;
use super::*;
use crate::db::{OutboxEntry, OutboxStatus};
use crate::graph::scripted::{Fault, ScriptedProvider, server_quote};
use crate::model::{ComposeKind, DraftContent, Recipient};

const ACCOUNT: &str = "acc-1";

async fn setup() -> Db {
    let db = db::open_in_memory().await;
    db::upsert_account(&db, ACCOUNT, "alex@example.org", Some("Alex"))
        .await
        .unwrap();
    db
}

fn content(subject: &str) -> DraftContent {
    DraftContent {
        subject: subject.into(),
        to: vec![Recipient {
            name: Some("Anna Berger".into()),
            address: Some("anna@example.org".into()),
        }],
        cc: vec![],
        bcc: vec![],
        body_html: "<p>Hallo Anna</p>".into(),
    }
}

async fn queue(db: &Db, id: &str, kind: ComposeKind, source: Option<&str>) {
    db::insert_outbox(db, ACCOUNT, id, kind, source, &content("Termin"))
        .await
        .unwrap();
}

async fn entry(db: &Db, id: &str) -> OutboxEntry {
    db::get_outbox(db, ACCOUNT, id)
        .await
        .unwrap()
        .expect("in der Outbox")
}

async fn retry_now(db: &Db, id: &str) {
    assert!(db::requeue_outbox(db, ACCOUNT, id).await.unwrap());
}

fn network() -> ProviderError {
    ProviderError::Network("offline".into())
}

#[tokio::test]
async fn sends_new_mail_and_removes_it_from_outbox() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    queue(&db, "out-1", ComposeKind::New, None).await;

    let report = process_outbox(&db, &provider, ACCOUNT).await.unwrap();

    assert_eq!(report.sent, 1);
    assert!(db::list_outbox(&db, ACCOUNT).await.unwrap().is_empty());
    let sent = provider.sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].content, Some(content("Termin")));
    assert_eq!(sent[0].marker.as_deref(), Some("out-1"));
}

#[tokio::test]
async fn reply_puts_own_text_above_quote_of_provider() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    queue(&db, "out-1", ComposeKind::Reply, Some("msg-1")).await;

    process_outbox(&db, &provider, ACCOUNT).await.unwrap();

    let sent = provider.sent();
    assert_eq!(sent[0].source_id.as_deref(), Some("msg-1"));
    assert_eq!(
        sent[0].body_html,
        "<html><body><div><p>Hallo Anna</p></div><hr><p>Zitat von msg-1</p></body></html>"
    );
}

#[tokio::test]
async fn offline_keeps_mail_and_tries_again_later() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    provider.fault("create_draft", Fault::Fail(network()));
    queue(&db, "out-1", ComposeKind::New, None).await;

    let report = process_outbox(&db, &provider, ACCOUNT).await.unwrap();

    assert_eq!(report.deferred, 1);
    let waiting = entry(&db, "out-1").await;
    assert_eq!(waiting.status, OutboxStatus::Queued);
    assert_eq!(waiting.attempts, 1);
    assert!(waiting.next_attempt_at > waiting.created_at);
    assert!(waiting.last_error.unwrap().contains("offline"));
    // Noch nicht fällig: Ein zweiter Lauf lässt sie liegen.
    assert_eq!(
        process_outbox(&db, &provider, ACCOUNT).await.unwrap(),
        OutboxReport::default()
    );

    retry_now(&db, "out-1").await;
    assert_eq!(
        process_outbox(&db, &provider, ACCOUNT).await.unwrap().sent,
        1
    );
    assert_eq!(provider.sent().len(), 1);
}

#[tokio::test]
async fn lost_answer_to_create_adopts_draft_instead_of_creating_second() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    provider.fault("create_draft", Fault::LoseResponse);
    queue(&db, "out-1", ComposeKind::New, None).await;

    process_outbox(&db, &provider, ACCOUNT).await.unwrap();
    retry_now(&db, "out-1").await;
    process_outbox(&db, &provider, ACCOUNT).await.unwrap();

    assert_eq!(provider.count("create_draft"), 1);
    assert_eq!(provider.sent().len(), 1);
    assert!(provider.drafts().is_empty(), "kein verwaister Entwurf");
}

#[tokio::test]
async fn lost_answer_to_send_does_not_send_twice() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    provider.fault("send_draft", Fault::LoseResponse);
    queue(&db, "out-1", ComposeKind::Reply, Some("msg-1")).await;

    process_outbox(&db, &provider, ACCOUNT).await.unwrap();
    assert!(entry(&db, "out-1").await.send_attempted);
    retry_now(&db, "out-1").await;
    let report = process_outbox(&db, &provider, ACCOUNT).await.unwrap();

    assert_eq!(report.sent, 1);
    assert_eq!(provider.count("send_draft"), 1);
    assert_eq!(provider.sent().len(), 1);
}

#[tokio::test]
async fn failed_send_without_answer_sends_draft_that_is_still_there() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    provider.fault("send_draft", Fault::Fail(network()));
    queue(&db, "out-1", ComposeKind::New, None).await;

    process_outbox(&db, &provider, ACCOUNT).await.unwrap();
    retry_now(&db, "out-1").await;
    process_outbox(&db, &provider, ACCOUNT).await.unwrap();

    assert_eq!(provider.count("send_draft"), 2);
    assert_eq!(provider.sent().len(), 1);
    assert!(db::list_outbox(&db, ACCOUNT).await.unwrap().is_empty());
}

#[tokio::test]
async fn rejected_mail_stays_failed_until_retried() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    provider.fault(
        "update_draft",
        Fault::Fail(ProviderError::Http {
            status: 400,
            code: "ErrorInvalidRecipients".into(),
            message: "Ungültiger Empfänger".into(),
        }),
    );
    queue(&db, "out-1", ComposeKind::New, None).await;

    let report = process_outbox(&db, &provider, ACCOUNT).await.unwrap();

    assert_eq!(report.failed, 1);
    let failed = entry(&db, "out-1").await;
    assert_eq!(failed.status, OutboxStatus::Failed);
    assert!(!failed.send_attempted);
    assert!(failed.last_error.unwrap().contains("Ungültiger Empfänger"));
    assert!(db::due_outbox(&db, ACCOUNT).await.unwrap().is_empty());

    retry_now(&db, "out-1").await;
    assert_eq!(
        process_outbox(&db, &provider, ACCOUNT).await.unwrap().sent,
        1
    );
    assert_eq!(provider.count("create_draft"), 1, "Entwurf wiederverwendet");
}

#[tokio::test]
async fn throttling_waits_as_told_and_holds_back_the_rest() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    provider.fault(
        "create_draft",
        Fault::Fail(ProviderError::Throttled {
            retry_after: Duration::from_secs(120),
        }),
    );
    queue(&db, "out-1", ComposeKind::New, None).await;
    queue(&db, "out-2", ComposeKind::New, None).await;

    let report = process_outbox(&db, &provider, ACCOUNT).await.unwrap();

    assert_eq!(report.deferred, 1);
    assert_eq!(
        provider.count("create_draft"),
        1,
        "zweite Mail nicht versucht"
    );
    let throttled = entry(&db, "out-1").await;
    let waited: i64 = sqlx::query_scalar(
        "SELECT CAST(round((julianday(?) - julianday('now')) * 86400) AS INTEGER)",
    )
    .bind(&throttled.next_attempt_at)
    .fetch_one(&db)
    .await
    .unwrap();
    assert!((118..=120).contains(&waited), "{waited}");
}

#[tokio::test]
async fn draft_deleted_at_provider_is_created_again() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    provider.fault("update_draft", Fault::Fail(network()));
    queue(&db, "out-1", ComposeKind::Forward, Some("msg-1")).await;
    process_outbox(&db, &provider, ACCOUNT).await.unwrap();
    let first = entry(&db, "out-1").await.remote_draft_id.unwrap();
    provider.mailbox.lock().unwrap().remove(&first);

    retry_now(&db, "out-1").await;
    assert_eq!(
        process_outbox(&db, &provider, ACCOUNT)
            .await
            .unwrap()
            .deferred,
        1
    );
    retry_now(&db, "out-1").await;
    assert_eq!(
        process_outbox(&db, &provider, ACCOUNT).await.unwrap().sent,
        1
    );

    assert_eq!(provider.count("create_draft"), 2);
    let sent = provider.sent();
    assert_eq!(sent.len(), 1);
    assert!(sent[0].body_html.contains(&server_quote("msg-1")[12..]));
}

#[test]
fn own_text_goes_right_after_body_tag() {
    assert_eq!(
        insert_above_quote(
            "<p>Neu</p>",
            "<html><head></head><BODY dir=\"ltr\"><hr>Alt</BODY></html>"
        ),
        "<html><head></head><BODY dir=\"ltr\"><div><p>Neu</p></div><hr>Alt</BODY></html>"
    );
}

#[test]
fn own_text_goes_first_without_body_tag() {
    assert_eq!(
        insert_above_quote("<p>Neu</p>", "<bodyguard>Alt</bodyguard>"),
        "<div><p>Neu</p></div><bodyguard>Alt</bodyguard>"
    );
}
