//! Eigene Änderungen an Kontakten über die allgemeine Outbox gegen den
//! nachgebauten Kontaktbestand des `ScriptedProvider`: lokal zuerst,
//! Zusammenfassen, Markierung gegen doppelte Kontakte, Abgleich während einer
//! Änderung, offline, Ablehnung und Verwerfen.

use super::*;
use crate::db::PendingStatus;
use crate::graph::scripted::{Fault, RemoteContact, ScriptedProvider, Step};
use crate::model::{Contact, ContactFields, ContactFolder, ContactOp, PendingChange, Recipient};
use crate::sync::contact_ops::{discard, queue_create, queue_delete, queue_update};

const ACCOUNT: &str = "acc-1";
const DEFAULT: &str = "cf-default";

/// Kontaktordner „Kontakte“ (Standard) und `cf-family`; im Bestand und lokal
/// der Kontakt `ct-anna`.
async fn setup() -> (Db, ScriptedProvider) {
    let db = db::open_in_memory().await;
    db::upsert_account(&db, ACCOUNT, "alex@example.org", None)
        .await
        .unwrap();
    let mut conn = db.acquire().await.unwrap();
    for (position, (id, is_default)) in [(DEFAULT, true), ("cf-family", false)]
        .into_iter()
        .enumerate()
    {
        let folder = ContactFolder {
            id: id.into(),
            is_default,
            ..ContactFolder::default()
        };
        db::upsert_contact_folder(&mut conn, ACCOUNT, &folder, position as i64)
            .await
            .unwrap();
    }
    let anna = anna();
    db::upsert_contact(&mut conn, ACCOUNT, &anna.to_contact("ct-anna", DEFAULT))
        .await
        .unwrap();
    drop(conn);
    let provider = ScriptedProvider::default();
    provider.put_contact(
        "ct-anna",
        RemoteContact {
            folder_id: DEFAULT.into(),
            fields: anna,
            marker: None,
        },
    );
    (db, provider)
}

fn anna() -> ContactFields {
    ContactFields {
        display_name: Some("Anna Berger".into()),
        given_name: Some("Anna".into()),
        surname: Some("Berger".into()),
        email_addresses: Some(vec![Recipient {
            name: Some("Anna Berger".into()),
            address: Some("anna@example.org".into()),
        }]),
        mobile_phone: Some("0171 1111".into()),
        ..ContactFields::default()
    }
}

fn lena() -> ContactFields {
    ContactFields {
        display_name: Some("Lena Koch".into()),
        given_name: Some("Lena".into()),
        surname: Some("Koch".into()),
        ..ContactFields::default()
    }
}

async fn local(db: &Db, id: &str) -> Option<Contact> {
    db::get_contact(db, ACCOUNT, id).await.unwrap()
}

async fn ops(db: &Db) -> Vec<db::PendingOp> {
    db::list_pending_ops(db, ACCOUNT).await.unwrap()
}

async fn process(db: &Db, provider: &ScriptedProvider) -> PendingReport {
    process_pending_ops(db, provider, ACCOUNT).await.unwrap()
}

async fn create(db: &Db, op_id: &str, folder: Option<&str>, fields: ContactFields) -> String {
    let label = fields.display_name.clone().unwrap_or_default();
    queue_create(
        db,
        ACCOUNT,
        op_id,
        folder,
        folder.unwrap_or(DEFAULT),
        fields,
        &label,
    )
    .await
    .unwrap()
}

async fn update(db: &Db, op_id: &str, id: &str, fields: ContactFields) {
    let stored = local(db, id).await.unwrap();
    queue_update(db, ACCOUNT, op_id, &stored, fields, "Kontakt")
        .await
        .unwrap();
}

fn calls(provider: &ScriptedProvider, operation: &str) -> usize {
    provider
        .calls
        .lock()
        .unwrap()
        .iter()
        .filter(|(c, _)| c == operation)
        .count()
}

fn http(status: u16) -> ProviderError {
    ProviderError::Http {
        status,
        code: "ErrorInvalidRequest".into(),
        message: "abgelehnt".into(),
    }
}

#[tokio::test]
async fn new_contact_is_local_first_then_created_with_marker() {
    let (db, provider) = setup().await;
    let id = create(&db, "op-1", Some("cf-family"), lena()).await;
    assert_eq!(id, "local:op-1");
    let stored = local(&db, &id).await.unwrap();
    assert_eq!(stored.folder_id, "cf-family");
    assert_eq!(stored.display_name.as_deref(), Some("Lena Koch"));
    assert_eq!(ops(&db).await.len(), 1);

    let report = process(&db, &provider).await;
    assert_eq!(report.done, 1);
    assert!(report.contacts_changed);
    assert_eq!(
        report.created_contacts,
        [("local:op-1".to_owned(), "ct-new-1".to_owned())]
    );
    let remote = provider.remote_contact("ct-new-1").unwrap();
    assert_eq!(remote.marker.as_deref(), Some("op-1"));
    assert_eq!(remote.folder_id, "cf-family");
    assert!(local(&db, "local:op-1").await.is_none());
    assert_eq!(
        local(&db, "ct-new-1").await.unwrap().surname.as_deref(),
        Some("Koch")
    );
    assert!(ops(&db).await.is_empty());
    assert!(report.calendars.is_empty(), "Kontakte sind keine Kalender");
}

#[tokio::test]
async fn lost_response_finds_the_contact_instead_of_creating_a_second() {
    let (db, provider) = setup().await;
    create(&db, "op-1", None, lena()).await;
    provider.fault("create_contact", Fault::LoseResponse);

    let report = process(&db, &provider).await;
    assert_eq!(report.deferred, 1);
    assert!(local(&db, "local:op-1").await.is_some());
    db::requeue_op(&db, ACCOUNT, "op-1").await.unwrap();

    let report = process(&db, &provider).await;
    assert_eq!(report.done, 1);
    assert_eq!(calls(&provider, "create_contact"), 1);
    assert_eq!(calls(&provider, "find_contact_by_marker"), 1);
    assert_eq!(provider.remote_contacts.lock().unwrap().len(), 2);
    assert!(local(&db, "ct-new-1").await.is_some());
}

#[tokio::test]
async fn changes_before_the_first_attempt_merge_or_vanish() {
    let (db, provider) = setup().await;
    let id = create(&db, "op-1", None, lena()).await;
    update(
        &db,
        "op-2",
        &id,
        ContactFields {
            job_title: Some("Lektorin".into()),
            ..ContactFields::default()
        },
    )
    .await;
    let all = ops(&db).await;
    assert_eq!(all.len(), 1, "Ändern fließt ins Anlegen ein");
    let PendingChange::Contact(ContactOp::Create { fields, .. }) = &all[0].op else {
        panic!("erwartet Anlegen");
    };
    assert_eq!(fields.job_title.as_deref(), Some("Lektorin"));
    assert_eq!(fields.surname.as_deref(), Some("Koch"));

    let second = create(&db, "op-3", None, lena()).await;
    let stored = local(&db, &second).await.unwrap();
    queue_delete(&db, ACCOUNT, "op-4", &stored, "Lena Koch")
        .await
        .unwrap();
    assert!(local(&db, &second).await.is_none());
    assert_eq!(
        ops(&db).await.len(),
        1,
        "Löschen vor dem Anlegen braucht nichts"
    );

    process(&db, &provider).await;
    assert_eq!(calls(&provider, "create_contact"), 1);
    assert_eq!(calls(&provider, "delete_contact"), 0);
    assert_eq!(
        provider
            .remote_contact("ct-new-1")
            .unwrap()
            .fields
            .job_title
            .as_deref(),
        Some("Lektorin")
    );
}

#[tokio::test]
async fn updates_wait_for_a_create_in_flight_and_then_follow_the_new_id() {
    let (db, provider) = setup().await;
    let id = create(&db, "op-1", None, lena()).await;
    provider.fault(
        "create_contact",
        Fault::Fail(ProviderError::Network("weg".into())),
    );
    process(&db, &provider).await;
    // Das Anlegen war unterwegs; die Änderung folgt als eigene.
    update(
        &db,
        "op-2",
        &id,
        ContactFields {
            department: Some("Lektorat".into()),
            ..ContactFields::default()
        },
    )
    .await;
    assert_eq!(ops(&db).await.len(), 2);
    for op in ops(&db).await {
        db::requeue_op(&db, ACCOUNT, &op.id).await.unwrap();
    }

    let report = process(&db, &provider).await;
    assert_eq!(report.done, 2);
    let remote = provider.remote_contact("ct-new-1").unwrap();
    assert_eq!(remote.fields.department.as_deref(), Some("Lektorat"));
    assert_eq!(provider.remote_contacts.lock().unwrap().len(), 2);
    let stored = local(&db, "ct-new-1").await.unwrap();
    assert_eq!(stored.department.as_deref(), Some("Lektorat"));
    assert!(local(&db, &id).await.is_none());
}

#[tokio::test]
async fn update_applies_locally_merges_and_sends_only_changed_fields() {
    let (db, provider) = setup().await;
    update(
        &db,
        "op-1",
        "ct-anna",
        ContactFields {
            mobile_phone: Some(String::new()),
            ..ContactFields::default()
        },
    )
    .await;
    update(
        &db,
        "op-2",
        "ct-anna",
        ContactFields {
            job_title: Some("Architektin".into()),
            ..ContactFields::default()
        },
    )
    .await;
    let stored = local(&db, "ct-anna").await.unwrap();
    assert_eq!(stored.mobile_phone, None, "lokal schon geleert");
    assert_eq!(stored.job_title.as_deref(), Some("Architektin"));
    assert_eq!(ops(&db).await.len(), 1, "zwei Änderungen, ein Aufruf");

    // Beim Anbieter ändert jemand anderes die Firma.
    provider
        .remote_contacts
        .lock()
        .unwrap()
        .get_mut("ct-anna")
        .unwrap()
        .fields
        .company_name = Some("Nordlicht".into());

    process(&db, &provider).await;
    assert_eq!(calls(&provider, "update_contact"), 1);
    let remote = provider.remote_contact("ct-anna").unwrap();
    assert_eq!(remote.fields.mobile_phone.as_deref(), Some(""));
    assert_eq!(remote.fields.given_name.as_deref(), Some("Anna"));
    let stored = local(&db, "ct-anna").await.unwrap();
    assert_eq!(stored.company_name.as_deref(), Some("Nordlicht"));
    assert_eq!(stored.job_title.as_deref(), Some("Architektin"));
    assert!(ops(&db).await.is_empty());
}

/// Delta-Seite, auf der der Anbieter `ct-anna` noch mit altem Stand meldet.
const ANNA_DELTA: &str = r#"{
    "@odata.deltaLink": "https://graph.microsoft.com/v1.0/me/contactFolders/cf-default/contacts/delta?$deltatoken=d1",
    "value": [{"id": "ct-anna", "displayName": "Anna Berger", "mobilePhone": "0171 1111"}]
}"#;
const EMPTY_DELTA: &str = r#"{
    "@odata.deltaLink": "https://graph.microsoft.com/v1.0/me/contactFolders/cf-default/contacts/delta?$deltatoken=d2",
    "value": []
}"#;

#[tokio::test]
async fn sync_keeps_pending_changes_and_new_contacts() {
    let (db, provider) = setup().await;
    update(
        &db,
        "op-1",
        "ct-anna",
        ContactFields {
            mobile_phone: Some("0171 2222".into()),
            ..ContactFields::default()
        },
    )
    .await;
    create(&db, "op-2", None, lena()).await;
    let folder = ContactFolder {
        id: DEFAULT.into(),
        is_default: true,
        ..ContactFolder::default()
    };
    // Vollabgleich: Der Anbieter kennt den neuen Kontakt noch nicht.
    provider.contacts(DEFAULT, [Step::Page(ANNA_DELTA), Step::Page(EMPTY_DELTA)]);
    sync_contacts(&db, &provider, ACCOUNT, &folder)
        .await
        .unwrap();
    assert_eq!(
        local(&db, "ct-anna").await.unwrap().mobile_phone.as_deref(),
        Some("0171 2222")
    );
    assert!(local(&db, "local:op-2").await.is_some());

    process(&db, &provider).await;
    sync_contacts(&db, &provider, ACCOUNT, &folder)
        .await
        .unwrap();
    assert_eq!(
        local(&db, "ct-anna").await.unwrap().mobile_phone.as_deref(),
        Some("0171 2222")
    );
    assert!(local(&db, "ct-new-1").await.is_some());
}

#[tokio::test]
async fn delete_waits_locally_and_drops_unsent_updates() {
    let (db, provider) = setup().await;
    update(
        &db,
        "op-1",
        "ct-anna",
        ContactFields {
            job_title: Some("Architektin".into()),
            ..ContactFields::default()
        },
    )
    .await;
    let stored = local(&db, "ct-anna").await.unwrap();
    queue_delete(&db, ACCOUNT, "op-2", &stored, "Anna Berger")
        .await
        .unwrap();
    assert!(local(&db, "ct-anna").await.is_none());
    let all = ops(&db).await;
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].op, PendingChange::Contact(ContactOp::Delete));

    // Der Abgleich bringt den Kontakt nicht zurück, solange das Löschen wartet.
    let folder = ContactFolder {
        id: DEFAULT.into(),
        is_default: true,
        ..ContactFolder::default()
    };
    provider.contacts(DEFAULT, [Step::Page(ANNA_DELTA)]);
    sync_contacts(&db, &provider, ACCOUNT, &folder)
        .await
        .unwrap();
    assert!(local(&db, "ct-anna").await.is_none());

    process(&db, &provider).await;
    assert!(provider.remote_contact("ct-anna").is_none());
    assert_eq!(calls(&provider, "update_contact"), 0);
    assert!(ops(&db).await.is_empty());
}

#[tokio::test]
async fn contact_gone_at_the_provider_disappears_locally() {
    let (db, provider) = setup().await;
    provider.remote_contacts.lock().unwrap().remove("ct-anna");
    update(
        &db,
        "op-1",
        "ct-anna",
        ContactFields {
            job_title: Some("Architektin".into()),
            ..ContactFields::default()
        },
    )
    .await;
    let report = process(&db, &provider).await;
    assert_eq!(report.done, 1);
    assert!(local(&db, "ct-anna").await.is_none());
}

#[tokio::test]
async fn offline_waits_and_rejection_blocks_later_changes() {
    let (db, provider) = setup().await;
    provider.fault(
        "update_contact",
        Fault::Fail(ProviderError::Network("offline".into())),
    );
    update(
        &db,
        "op-1",
        "ct-anna",
        ContactFields {
            job_title: Some("A".into()),
            ..ContactFields::default()
        },
    )
    .await;
    let report = process(&db, &provider).await;
    assert_eq!(report.deferred, 1);
    let op = &ops(&db).await[0];
    assert_eq!(op.attempts, 1);
    assert!(op.started);

    db::requeue_op(&db, ACCOUNT, "op-1").await.unwrap();
    provider.fault("update_contact", Fault::Fail(http(400)));
    let report = process(&db, &provider).await;
    assert_eq!(report.failed, 1);
    assert_eq!(ops(&db).await[0].status, PendingStatus::Failed);

    // Eine spätere Änderung wartet hinter der abgelehnten.
    update(
        &db,
        "op-2",
        "ct-anna",
        ContactFields {
            department: Some("B".into()),
            ..ContactFields::default()
        },
    )
    .await;
    assert_eq!(ops(&db).await.len(), 2, "keine Änderung in eine abgelehnte");
    let report = process(&db, &provider).await;
    assert_eq!(report.done, 0);
    assert_eq!(calls(&provider, "update_contact"), 2);
}

#[tokio::test]
async fn discard_restores_the_provider_state() {
    let (db, provider) = setup().await;
    provider.fault("update_contact", Fault::Fail(http(400)));
    update(
        &db,
        "op-1",
        "ct-anna",
        ContactFields {
            display_name: Some("Falsch".into()),
            ..ContactFields::default()
        },
    )
    .await;
    process(&db, &provider).await;
    assert!(discard(&db, &provider, ACCOUNT, "op-1").await.unwrap());
    assert_eq!(
        local(&db, "ct-anna").await.unwrap().display_name.as_deref(),
        Some("Anna Berger")
    );
    assert!(ops(&db).await.is_empty());
    assert!(!discard(&db, &provider, ACCOUNT, "op-1").await.unwrap());

    // Verworfenes Löschen bringt den Kontakt zurück.
    let stored = local(&db, "ct-anna").await.unwrap();
    queue_delete(&db, ACCOUNT, "op-2", &stored, "Anna Berger")
        .await
        .unwrap();
    assert!(discard(&db, &provider, ACCOUNT, "op-2").await.unwrap());
    assert!(local(&db, "ct-anna").await.is_some());

    // Ein verworfenes Anlegen hinterlässt nichts.
    let id = create(&db, "op-3", None, lena()).await;
    assert!(discard(&db, &provider, ACCOUNT, "op-3").await.unwrap());
    assert!(local(&db, &id).await.is_none());
    assert!(ops(&db).await.is_empty());
    assert_eq!(calls(&provider, "create_contact"), 0);
}

#[tokio::test]
async fn discard_without_connection_keeps_the_change() {
    let (db, provider) = setup().await;
    let changed = ContactFields {
        display_name: Some("Falsch".into()),
        ..ContactFields::default()
    };
    update(&db, "op-1", "ct-anna", changed).await;
    provider.fault(
        "get_contact",
        Fault::Fail(ProviderError::Network("offline".into())),
    );

    assert!(discard(&db, &provider, ACCOUNT, "op-1").await.is_err());
    assert_eq!(ops(&db).await.len(), 1);

    assert!(discard(&db, &provider, ACCOUNT, "op-1").await.unwrap());
    assert!(ops(&db).await.is_empty());
    assert_eq!(
        local(&db, "ct-anna").await.unwrap().display_name.as_deref(),
        Some("Anna Berger")
    );
}

#[tokio::test]
async fn first_contact_reveals_the_default_folder() {
    let db = db::open_in_memory().await;
    db::upsert_account(&db, ACCOUNT, "alex@example.org", None)
        .await
        .unwrap();
    let provider = ScriptedProvider::default();
    provider.contact_folders(Some("cf-real-default"), []);
    queue_create(&db, ACCOUNT, "op-1", None, "", lena(), "Lena Koch")
        .await
        .unwrap();
    process(&db, &provider).await;
    let folders = db::list_contact_folders(&db, ACCOUNT).await.unwrap();
    assert_eq!(folders.len(), 1);
    assert!(folders[0].is_default);
    assert_eq!(folders[0].id, "cf-real-default");
    assert_eq!(
        local(&db, "ct-new-1").await.unwrap().folder_id,
        "cf-real-default"
    );
}
