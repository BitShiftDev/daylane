use std::time::Duration;

use super::outbox::{SenderChange, change_sender, discard, insert_above_quote};
use super::*;
use crate::db::{OutboxEntry, OutboxStatus};
use crate::graph::scripted::{Fault, RemoteMail, ScriptedProvider, server_quote};
use crate::model::{ComposeKind, DraftContent, FileInfo, Recipient};
use crate::provider::UPLOAD_CHUNK_SIZE;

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
    db::insert_outbox(db, ACCOUNT, id, kind, source, &content("Termin"), None)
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
        Fault::Fail(ProviderError::Rejected("Ungültiger Empfänger".into())),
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

// ---------- Entwürfe ----------

async fn save(db: &Db, id: &str, kind: ComposeKind, source: Option<&str>, content: &DraftContent) {
    db::save_draft(db, ACCOUNT, id, kind, source, content)
        .await
        .unwrap();
}

#[tokio::test]
async fn draft_is_stored_at_provider_but_not_sent() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    save(&db, "d-1", ComposeKind::New, None, &content("Angebot")).await;

    let report = process_outbox(&db, &provider, ACCOUNT).await.unwrap();

    assert_eq!(report.drafts_uploaded, 1);
    assert!(!report.changed(), "Postausgang unverändert");
    assert!(provider.sent().is_empty());
    let drafts = provider.drafts();
    assert_eq!(drafts.len(), 1);
    assert_eq!(drafts[0].content, Some(content("Angebot")));
    assert_eq!(drafts[0].marker.as_deref(), Some("d-1"));
    assert!(
        db::list_outbox(&db, ACCOUNT).await.unwrap().is_empty(),
        "nicht im Postausgang"
    );

    // Ohne Änderung kein zweiter Upload.
    process_outbox(&db, &provider, ACCOUNT).await.unwrap();
    assert_eq!(provider.count("update_draft"), 1);
}

#[tokio::test]
async fn draft_leaves_out_half_typed_addresses() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    let mut half = content("Angebot");
    half.cc = vec![Recipient {
        name: None,
        address: Some("ben@exa".into()),
    }];
    save(&db, "d-1", ComposeKind::New, None, &half).await;

    process_outbox(&db, &provider, ACCOUNT).await.unwrap();

    let uploaded = provider.drafts()[0].content.clone().unwrap();
    assert_eq!(uploaded.to, content("Angebot").to);
    assert!(uploaded.cc.is_empty());
}

#[tokio::test]
async fn edited_reply_draft_updates_the_same_draft_and_is_sent_from_it() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    save(
        &db,
        "d-1",
        ComposeKind::Reply,
        Some("msg-1"),
        &content("AW: Plan"),
    )
    .await;
    process_outbox(&db, &provider, ACCOUNT).await.unwrap();

    let mut edited = content("AW: Plan");
    edited.body_html = "<p>Hallo Anna, passt.</p>".into();
    save(&db, "d-1", ComposeKind::Reply, Some("msg-1"), &edited).await;
    process_outbox(&db, &provider, ACCOUNT).await.unwrap();
    assert_eq!(provider.count("update_draft"), 2);
    assert!(provider.drafts()[0].body_html.contains("passt."));

    assert!(
        db::queue_draft(&db, ACCOUNT, "d-1", &edited, None)
            .await
            .unwrap()
    );
    let report = process_outbox(&db, &provider, ACCOUNT).await.unwrap();

    assert_eq!(report.sent, 1);
    assert_eq!(provider.count("create_draft"), 1, "derselbe Entwurf");
    let sent = provider.sent();
    assert_eq!(
        sent[0].body_html,
        "<html><body><div><p>Hallo Anna, passt.</p></div><hr><p>Zitat von msg-1</p></body></html>"
    );
    assert!(provider.drafts().is_empty());
}

#[tokio::test]
async fn slow_upload_does_not_hide_a_newer_edit() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    save(&db, "d-1", ComposeKind::New, None, &content("Erster Stand")).await;
    let first = entry(&db, "d-1").await;
    // Während des Uploads von Stand 1 wird weitergetippt.
    save(
        &db,
        "d-1",
        ComposeKind::New,
        None,
        &content("Zweiter Stand"),
    )
    .await;
    db::set_draft_uploaded(&db, ACCOUNT, "d-1", first.revision, None)
        .await
        .unwrap();

    assert_eq!(db::dirty_drafts(&db, ACCOUNT).await.unwrap().len(), 1);
    process_outbox(&db, &provider, ACCOUNT).await.unwrap();
    assert_eq!(
        provider.drafts()[0].content.as_ref().unwrap().subject,
        "Zweiter Stand"
    );
}

#[tokio::test]
async fn offline_draft_waits_and_is_uploaded_later() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    provider.fault("create_draft", Fault::Fail(network()));
    save(&db, "d-1", ComposeKind::New, None, &content("Angebot")).await;

    let report = process_outbox(&db, &provider, ACCOUNT).await.unwrap();
    assert_eq!(report.drafts_uploaded, 0);
    assert_eq!(db::dirty_drafts(&db, ACCOUNT).await.unwrap().len(), 1);

    assert_eq!(
        process_outbox(&db, &provider, ACCOUNT)
            .await
            .unwrap()
            .drafts_uploaded,
        1
    );
    assert_eq!(provider.drafts().len(), 1);
}

#[tokio::test]
async fn adopted_draft_from_outlook_is_sent_without_new_draft() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    provider.put(
        "foreign-1",
        RemoteMail {
            kind: ComposeKind::New,
            source_id: None,
            marker: None,
            content: None,
            body_html: "<p>In Outlook angefangen</p>".into(),
            is_draft: true,
            attachments: vec![("att-x".into(), "Vertrag.pdf".into(), b"%PDF".to_vec())],
            content_ids: Default::default(),
        },
    );
    let mut adopted = content("Vertrag");
    adopted.body_html = "<p>In Outlook angefangen</p>".into();
    db::adopt_draft(&db, ACCOUNT, "d-1", "foreign-1", &adopted)
        .await
        .unwrap();
    assert!(
        db::dirty_drafts(&db, ACCOUNT).await.unwrap().is_empty(),
        "gilt als hochgeladen"
    );

    adopted.body_html = "<p>In Daylane fertig</p>".into();
    assert!(
        db::queue_draft(&db, ACCOUNT, "d-1", &adopted, None)
            .await
            .unwrap()
    );
    process_outbox(&db, &provider, ACCOUNT).await.unwrap();

    assert_eq!(provider.count("create_draft"), 0);
    let sent = provider.sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].body_html, "<p>In Daylane fertig</p>");
    assert_eq!(
        sent[0].attachment_names(),
        ["Vertrag.pdf"],
        "Anhang aus Outlook bleibt"
    );
}

// ---------- Anhänge ----------

fn file<'a>(name: &'a str, content_id: Option<&'a str>) -> FileInfo<'a> {
    FileInfo {
        name,
        content_type: "application/pdf",
        content_id,
    }
}

async fn attach(db: &Db, outbox_id: &str, id: &str, name: &str, content: &[u8]) {
    assert!(
        db::add_attachment(db, ACCOUNT, outbox_id, id, file(name, None), content)
            .await
            .unwrap()
    );
}

/// Inhalt, der sich über mehrere Teile beim Upload erstreckt.
fn large_file() -> Vec<u8> {
    (0..UPLOAD_CHUNK_SIZE * 2 + 1000)
        .map(|i| (i % 251) as u8)
        .collect()
}

#[tokio::test]
async fn small_and_large_attachments_reach_the_draft_before_sending() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    save(&db, "d-1", ComposeKind::New, None, &content("Unterlagen")).await;
    attach(&db, "d-1", "a-1", "Notiz.txt", b"klein").await;
    attach(&db, "d-1", "a-2", "Plan.pdf", &large_file()).await;
    assert!(
        db::queue_draft(&db, ACCOUNT, "d-1", &content("Unterlagen"), None)
            .await
            .unwrap()
    );

    let report = process_outbox(&db, &provider, ACCOUNT).await.unwrap();

    assert_eq!(report.sent, 1);
    assert_eq!(provider.count("add_attachment"), 1);
    assert_eq!(provider.count("create_upload_session"), 1);
    assert_eq!(provider.count("upload_chunk"), 3);
    let sent = &provider.sent()[0];
    assert_eq!(sent.attachment_names(), ["Notiz.txt", "Plan.pdf"]);
    assert_eq!(sent.attachments[0].2, b"klein");
    assert_eq!(sent.attachments[1].2, large_file());
    // Mit der Mail verschwinden auch ihre Anhänge aus der Datenbank.
    assert!(
        db::outbox_attachments(&db, ACCOUNT, "d-1")
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn lost_answer_to_attachment_upload_does_not_attach_twice() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    provider.fault("add_attachment", Fault::LoseResponse);
    save(&db, "d-1", ComposeKind::New, None, &content("Unterlagen")).await;
    attach(&db, "d-1", "a-1", "Notiz.txt", b"klein").await;
    assert!(
        db::queue_draft(&db, ACCOUNT, "d-1", &content("Unterlagen"), None)
            .await
            .unwrap()
    );

    assert_eq!(
        process_outbox(&db, &provider, ACCOUNT)
            .await
            .unwrap()
            .deferred,
        1
    );
    retry_now(&db, "d-1").await;
    assert_eq!(
        process_outbox(&db, &provider, ACCOUNT).await.unwrap().sent,
        1
    );

    assert_eq!(provider.count("add_attachment"), 1);
    assert_eq!(provider.sent()[0].attachment_names(), ["Notiz.txt"]);
}

#[tokio::test]
async fn failed_chunk_starts_the_upload_again() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    save(&db, "d-1", ComposeKind::New, None, &content("Unterlagen")).await;
    attach(&db, "d-1", "a-1", "Plan.pdf", &large_file()).await;
    provider.fault("upload_chunk", Fault::Fail(network()));
    assert!(
        db::queue_draft(&db, ACCOUNT, "d-1", &content("Unterlagen"), None)
            .await
            .unwrap()
    );

    // Erster Teil scheitert: beim nächsten Versuch beginnt der Upload neu.
    process_outbox(&db, &provider, ACCOUNT).await.unwrap();
    assert!(provider.drafts()[0].attachments.is_empty());
    retry_now(&db, "d-1").await;
    assert_eq!(
        process_outbox(&db, &provider, ACCOUNT).await.unwrap().sent,
        1
    );

    assert_eq!(provider.count("create_upload_session"), 2);
    assert_eq!(provider.sent()[0].attachments.len(), 1);
}

#[tokio::test]
async fn removed_attachment_is_deleted_from_the_draft() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    save(&db, "d-1", ComposeKind::New, None, &content("Unterlagen")).await;
    attach(&db, "d-1", "a-1", "Alt.pdf", b"alt").await;
    attach(&db, "d-1", "a-2", "Neu.pdf", b"neu").await;
    process_outbox(&db, &provider, ACCOUNT).await.unwrap();
    assert_eq!(provider.drafts()[0].attachments.len(), 2);

    db::remove_attachment(&db, ACCOUNT, "d-1", "a-1")
        .await
        .unwrap();
    process_outbox(&db, &provider, ACCOUNT).await.unwrap();

    assert_eq!(provider.drafts()[0].attachment_names(), ["Neu.pdf"]);
    let left = db::outbox_attachments(&db, ACCOUNT, "d-1").await.unwrap();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].name, "Neu.pdf");
}

#[tokio::test]
async fn attachment_not_yet_uploaded_is_simply_dropped() {
    let db = setup().await;
    save(&db, "d-1", ComposeKind::New, None, &content("Unterlagen")).await;
    attach(&db, "d-1", "a-1", "Alt.pdf", b"alt").await;

    db::remove_attachment(&db, ACCOUNT, "d-1", "a-1")
        .await
        .unwrap();

    assert!(
        db::outbox_attachments(&db, ACCOUNT, "d-1")
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn attachments_are_uploaded_again_when_the_draft_was_deleted() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    save(&db, "d-1", ComposeKind::New, None, &content("Unterlagen")).await;
    attach(&db, "d-1", "a-1", "Notiz.txt", b"klein").await;
    process_outbox(&db, &provider, ACCOUNT).await.unwrap();
    let first = entry(&db, "d-1").await.remote_draft_id.unwrap();
    provider.mailbox.lock().unwrap().remove(&first);

    assert!(
        db::queue_draft(&db, ACCOUNT, "d-1", &content("Unterlagen"), None)
            .await
            .unwrap()
    );
    process_outbox(&db, &provider, ACCOUNT).await.unwrap();
    retry_now(&db, "d-1").await;
    assert_eq!(
        process_outbox(&db, &provider, ACCOUNT).await.unwrap().sent,
        1
    );

    assert_eq!(provider.sent()[0].attachment_names(), ["Notiz.txt"]);
    assert_eq!(provider.count("add_attachment"), 2);
}

#[tokio::test]
async fn attachments_only_go_to_drafts() {
    let db = setup().await;
    queue(&db, "out-1", ComposeKind::New, None).await;
    assert!(
        !db::add_attachment(&db, ACCOUNT, "out-1", "a-1", file("x", None), b"x")
            .await
            .unwrap(),
        "schon unterwegs"
    );
    assert!(
        !db::add_attachment(&db, ACCOUNT, "fehlt", "a-1", file("x", None), b"x")
            .await
            .unwrap()
    );
}

// ---------- Bilder im Text ----------

async fn embed(db: &Db, id: &str, content_id: &str, content: &[u8]) {
    // Eingefügte Bildschirmfotos heißen alle gleich.
    let info = file("image.png", Some(content_id));
    assert!(
        db::add_attachment(db, ACCOUNT, "d-1", id, info, content)
            .await
            .unwrap()
    );
}

fn with_images(ids: &[&str]) -> DraftContent {
    DraftContent {
        body_html: ids
            .iter()
            .map(|id| format!(r#"<p><img src="cid:{id}"></p>"#))
            .collect(),
        ..content("Bilder")
    }
}

#[tokio::test]
async fn images_in_text_are_uploaded_with_their_content_id() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    save(&db, "d-1", ComposeKind::New, None, &with_images(&["A@x"])).await;
    embed(&db, "a-1", "A@x", b"klein").await;
    process_outbox(&db, &provider, ACCOUNT).await.unwrap();

    let draft = &provider.drafts()[0];
    let ids: Vec<_> = draft.content_ids.values().collect();
    assert_eq!(ids, ["A@x"]);
}

#[tokio::test]
async fn image_removed_from_text_is_not_sent_but_can_come_back() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    let both = with_images(&["a@x", "b@x"]);
    save(&db, "d-1", ComposeKind::New, None, &both).await;
    embed(&db, "a-1", "a@x", b"eins").await;
    embed(&db, "a-2", "b@x", b"zwei").await;
    process_outbox(&db, &provider, ACCOUNT).await.unwrap();
    assert_eq!(provider.drafts()[0].attachments.len(), 2);

    let one = with_images(&["b@x"]);
    save(&db, "d-1", ComposeKind::New, None, &one).await;
    process_outbox(&db, &provider, ACCOUNT).await.unwrap();
    assert_eq!(provider.drafts()[0].attachments[0].2, b"zwei");
    assert_eq!(provider.drafts()[0].attachments.len(), 1);

    // „Rückgängig“ im Editor holt das Bild zurück.
    assert!(
        db::queue_draft(&db, ACCOUNT, "d-1", &both, None)
            .await
            .unwrap()
    );
    process_outbox(&db, &provider, ACCOUNT).await.unwrap();
    assert_eq!(provider.sent()[0].attachments.len(), 2);
}

#[tokio::test]
async fn lost_answer_does_not_mix_up_images_with_the_same_name() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    let both = with_images(&["a@x", "b@x"]);
    save(&db, "d-1", ComposeKind::New, None, &both).await;
    embed(&db, "a-1", "a@x", b"eins").await;
    embed(&db, "a-2", "b@x", b"zwei").await;
    provider.fault("add_attachment", Fault::LoseResponse);
    process_outbox(&db, &provider, ACCOUNT).await.unwrap();
    process_outbox(&db, &provider, ACCOUNT).await.unwrap();

    let draft = &provider.drafts()[0];
    assert_eq!(draft.attachments.len(), 2);
    for (id, _, content) in &draft.attachments {
        let expected: &[u8] = if draft.content_ids[id] == "a@x" {
            b"eins"
        } else {
            b"zwei"
        };
        assert_eq!(content, expected);
    }
}

// ---------- Bedenkzeit und späteres Senden ----------

async fn queue_at(db: &Db, id: &str, send_at: &str) {
    let mail = content("Termin");
    db::insert_outbox(
        db,
        ACCOUNT,
        id,
        ComposeKind::New,
        None,
        &mail,
        Some(send_at),
    )
    .await
    .unwrap();
}

/// Zeitpunkt in `secs` Sekunden, wie ihn die Outbox speichert.
async fn in_seconds(db: &Db, secs: i64) -> String {
    sqlx::query_scalar("SELECT strftime('%Y-%m-%dT%H:%M:%fZ', 'now', ?)")
        .bind(format!("{secs:+} seconds"))
        .fetch_one(db)
        .await
        .unwrap()
}

#[tokio::test]
async fn scheduled_mail_waits_for_its_time() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    queue_at(&db, "spaeter", &in_seconds(&db, 3600).await).await;
    queue_at(&db, "vorbei", &in_seconds(&db, -3600).await).await;

    let overdue = db::next_first_attempt_in(&db, ACCOUNT).await.unwrap();
    assert!(overdue.unwrap() < 0.0);
    let report = process_outbox(&db, &provider, ACCOUNT).await.unwrap();

    assert_eq!(report.sent, 1);
    assert_eq!(provider.sent()[0].marker.as_deref(), Some("vorbei"));
    let next = db::next_first_attempt_in(&db, ACCOUNT).await.unwrap();
    assert!((3590.0..=3600.0).contains(&next.unwrap()), "{next:?}");
}

#[tokio::test]
async fn recalled_mail_is_a_draft_again_and_never_sent() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    save(&db, "d-1", ComposeKind::New, None, &content("Entwurf")).await;
    attach(&db, "d-1", "a-1", "Plan.pdf", b"%PDF").await;
    let soon = in_seconds(&db, 10).await;
    assert!(
        db::queue_draft(&db, ACCOUNT, "d-1", &content("Fertig"), Some(&soon))
            .await
            .unwrap()
    );

    assert!(db::recall_outbox(&db, ACCOUNT, "d-1").await.unwrap());

    let draft = entry(&db, "d-1").await;
    assert_eq!(draft.status, OutboxStatus::Draft);
    assert_eq!(draft.content.subject, "Fertig");
    process_outbox(&db, &provider, ACCOUNT).await.unwrap();
    assert!(provider.sent().is_empty());
    assert_eq!(provider.drafts()[0].attachment_names(), ["Plan.pdf"]);
}

#[tokio::test]
async fn mail_that_is_due_cannot_be_recalled() {
    let db = setup().await;
    queue(&db, "out-1", ComposeKind::New, None).await;
    assert!(!db::recall_outbox(&db, ACCOUNT, "out-1").await.unwrap());
    assert!(!db::recall_outbox(&db, ACCOUNT, "fehlt").await.unwrap());
    assert_eq!(entry(&db, "out-1").await.status, OutboxStatus::Queued);
}

#[tokio::test]
async fn closing_the_app_hurries_only_what_is_about_to_go() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    queue_at(&db, "gleich", &in_seconds(&db, 8).await).await;
    queue_at(&db, "morgen", &in_seconds(&db, 86_400).await).await;

    assert_eq!(db::hurry_outbox(&db, ACCOUNT, 30).await.unwrap(), 1);
    process_outbox(&db, &provider, ACCOUNT).await.unwrap();

    assert_eq!(provider.sent().len(), 1);
    assert_eq!(provider.sent()[0].marker.as_deref(), Some("gleich"));
    assert_eq!(entry(&db, "morgen").await.attempts, 0);
}

#[tokio::test]
async fn a_draft_discarded_offline_is_deleted_later() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    save(&db, "out-1", ComposeKind::New, None, &content("Entwurf")).await;
    process_outbox(&db, &provider, ACCOUNT).await.unwrap();
    // Der Abgleich kennt ihn noch nicht.
    let saved = entry(&db, "out-1").await;
    provider.fault("delete_message", Fault::Fail(network()));
    discard(&db, &provider, ACCOUNT, &saved, "op-1")
        .await
        .unwrap();
    assert_eq!(db::get_outbox(&db, ACCOUNT, "out-1").await.unwrap(), None);
    assert_eq!(provider.drafts().len(), 1);

    let report = process_pending_ops(&db, &provider, ACCOUNT).await.unwrap();
    assert_eq!(report.done, 1);
    assert!(provider.drafts().is_empty());
}

/// Bei Microsoft ist der Entwurf dann vielleicht schon die gesendete Mail.
#[tokio::test]
async fn discarding_a_mail_that_may_be_sent_deletes_nothing() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    provider.fault("send_draft", Fault::Fail(network()));
    queue(&db, "out-1", ComposeKind::New, None).await;
    process_outbox(&db, &provider, ACCOUNT).await.unwrap();
    let uncertain = entry(&db, "out-1").await;
    assert!(uncertain.send_attempted && uncertain.remote_draft_id.is_some());
    discard(&db, &provider, ACCOUNT, &uncertain, "op-1")
        .await
        .unwrap();
    let waiting = db::list_pending_ops(&db, ACCOUNT).await.unwrap();
    assert!(waiting.is_empty());
    assert_eq!(provider.count("delete_message"), 0);
}

const OTHER: &str = "acc-2";

/// Ein neuer Entwurf mit einer Datei, wie er beim Anbieter von `ACCOUNT` liegt.
async fn uploaded_draft(db: &Db, provider: &ScriptedProvider) -> String {
    db::upsert_account(db, OTHER, "alex@privat.example", None)
        .await
        .unwrap();
    save(db, "out-1", ComposeKind::New, None, &content("Entwurf")).await;
    attach(db, "out-1", "att-1", "Plan.txt", b"Plan").await;
    process_outbox(db, provider, ACCOUNT).await.unwrap();
    entry(db, "out-1").await.remote_draft_id.unwrap()
}

#[tokio::test]
async fn draft_with_another_sender_leaves_the_old_mailbox() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    uploaded_draft(&db, &provider).await;

    let changed = change_sender(&db, &provider, ACCOUNT, "out-1", OTHER, "weg-1")
        .await
        .unwrap();
    assert_eq!(changed, SenderChange::Changed);
    assert!(provider.drafts().is_empty());
    assert_eq!(db::get_outbox(&db, ACCOUNT, "out-1").await.unwrap(), None);

    // Im neuen Postfach entsteht er samt Datei neu.
    let other = ScriptedProvider::default();
    let report = process_outbox(&db, &other, OTHER).await.unwrap();
    assert_eq!(report.drafts_uploaded, 1);
    let files = db::outbox_attachments(&db, OTHER, "out-1").await.unwrap();
    assert_eq!(files.len(), 1);
    assert!(files[0].remote_id.is_some());
}

#[tokio::test]
async fn draft_keeps_its_sender_when_files_would_get_lost() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    let draft_id = uploaded_draft(&db, &provider).await;
    // In Outlook hat jemand noch etwas angehängt.
    provider
        .add_attachment(&draft_id, file("Outlook.pdf", None), b"PDF")
        .await
        .unwrap();
    let change = || change_sender(&db, &provider, ACCOUNT, "out-1", OTHER, "weg-1");
    assert_eq!(change().await.unwrap(), SenderChange::FilesAtProvider);

    // Offline lässt sich das nicht prüfen; dann bleibt er auch.
    provider.fault("list_attachments", Fault::Fail(network()));
    assert!(change().await.is_err());
    assert!(entry(&db, "out-1").await.remote_draft_id.is_some());
}
