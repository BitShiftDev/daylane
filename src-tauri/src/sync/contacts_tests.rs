use std::time::Duration;

use super::*;
use crate::graph::scripted::{ScriptedProvider, Step};
use crate::model::ContactFolder;

const ACCOUNT: &str = "acc-1";

const FOLDERS: &str = include_str!("../../fixtures/graph/contact_folders.json");
const FOLDERS_WITHOUT_FAMILY: &str =
    include_str!("../../fixtures/graph/contact_folders_without_family.json");
const CONTACTS_1: &str = include_str!("../../fixtures/graph/contacts_initial_1.json");
const CONTACTS_2: &str = include_str!("../../fixtures/graph/contacts_initial_2.json");
const CONTACTS_DELTA: &str = include_str!("../../fixtures/graph/contacts_delta_1.json");
const CONTACTS_RESYNC: &str = include_str!("../../fixtures/graph/contacts_resync.json");
const FAMILY: &str = include_str!("../../fixtures/graph/contacts_family.json");

const PAGE_2_LINK: &str = "https://graph.microsoft.com/v1.0/me/contactFolders/cf-default/contacts/delta?$skiptoken=contacts-p2";
const DELTA_LINK_1: &str = "https://graph.microsoft.com/v1.0/me/contactFolders/cf-default/contacts/delta?$deltatoken=contacts-1";
const DELTA_LINK_2: &str = "https://graph.microsoft.com/v1.0/me/contactFolders/cf-default/contacts/delta?$deltatoken=contacts-2";

fn folder(id: &str) -> ContactFolder {
    ContactFolder {
        id: id.into(),
        ..ContactFolder::default()
    }
}

async fn setup() -> Db {
    let db = db::open_in_memory().await;
    db::upsert_account(&db, ACCOUNT, "alex.neumann@example.org", None)
        .await
        .unwrap();
    db
}

async fn contact_ids(db: &Db) -> Vec<String> {
    let mut ids: Vec<String> = db::list_contacts(db, ACCOUNT, None)
        .await
        .unwrap()
        .into_iter()
        .map(|c| c.id)
        .collect();
    ids.sort();
    ids
}

/// Standardordner mit ct-jana, ct-tom und ct-mueller.
async fn synced_default(db: &Db, provider: &ScriptedProvider) {
    provider.contacts(
        "cf-default",
        [Step::Page(CONTACTS_1), Step::Page(CONTACTS_2)],
    );
    sync_contacts(db, provider, ACCOUNT, &folder("cf-default"))
        .await
        .unwrap();
}

async fn search(db: &Db, input: &str) -> Vec<String> {
    db::search_contacts(db, ACCOUNT, None, &db::fts_query(input).unwrap(), 20)
        .await
        .unwrap()
        .into_iter()
        .map(|c| c.id)
        .collect()
}

#[tokio::test]
async fn folder_list_is_replaced_on_every_run() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    provider.contact_folders(
        Some("cf-default"),
        [
            Step::Page(FOLDERS),
            Step::Page(FOLDERS),
            Step::Page(FOLDERS_WITHOUT_FAMILY),
        ],
    );

    let first = sync_contact_folders(&db, &provider, ACCOUNT).await.unwrap();
    assert_eq!((first.upserted, first.removed), (3, 0));
    let folders: Vec<_> = db::list_contact_folders(&db, ACCOUNT)
        .await
        .unwrap()
        .into_iter()
        .map(|f| (f.id, f.display_name, f.is_default))
        .collect();
    assert_eq!(
        folders,
        [
            ("cf-default".to_owned(), None, true),
            (
                "cf-colleagues".to_owned(),
                Some("Kollegen".to_owned()),
                false
            ),
            ("cf-family".to_owned(), Some("Familie".to_owned()), false),
        ]
    );

    let second = sync_contact_folders(&db, &provider, ACCOUNT).await.unwrap();
    assert_eq!((second.upserted, second.removed), (0, 0));

    let third = sync_contact_folders(&db, &provider, ACCOUNT).await.unwrap();
    assert_eq!((third.upserted, third.removed), (1, 1));
    let folders = db::list_contact_folders(&db, ACCOUNT).await.unwrap();
    assert_eq!(folders.len(), 2);
    assert_eq!(folders[1].display_name.as_deref(), Some("Kollegium"));
}

#[tokio::test]
async fn removed_folder_takes_its_contacts_and_sync_state_along() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    provider.contact_folders(
        Some("cf-default"),
        [Step::Page(FOLDERS), Step::Page(FOLDERS_WITHOUT_FAMILY)],
    );
    sync_contact_folders(&db, &provider, ACCOUNT).await.unwrap();
    provider.contacts("cf-family", [Step::Page(FAMILY)]);
    sync_contacts(&db, &provider, ACCOUNT, &folder("cf-family"))
        .await
        .unwrap();
    assert_eq!(contact_ids(&db).await, ["ct-oma"]);

    sync_contact_folders(&db, &provider, ACCOUNT).await.unwrap();

    assert!(contact_ids(&db).await.is_empty());
    assert!(search(&db, "Ilse").await.is_empty());
    assert_eq!(
        db::delta_link(&db, ACCOUNT, &db::contacts_resource("cf-family"))
            .await
            .unwrap(),
        None
    );
}

#[tokio::test]
async fn folder_list_without_default_folder_still_works() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    provider.contact_folders(None, [Step::Page(r#"{"value": []}"#)]);

    let report = sync_contact_folders(&db, &provider, ACCOUNT).await.unwrap();

    assert_eq!((report.upserted, report.removed), (0, 0));
    assert!(
        db::list_contact_folders(&db, ACCOUNT)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn initial_sync_reads_all_pages_and_stores_delta_link() {
    let db = setup().await;
    let provider = ScriptedProvider::default();

    synced_default(&db, &provider).await;

    assert_eq!(contact_ids(&db).await, ["ct-jana", "ct-mueller", "ct-tom"]);
    assert_eq!(
        provider.cursors("contacts:cf-default"),
        [None, Some(PAGE_2_LINK.to_owned())]
    );
    assert_eq!(
        db::delta_link(&db, ACCOUNT, &db::contacts_resource("cf-default"))
            .await
            .unwrap()
            .as_deref(),
        Some(DELTA_LINK_1)
    );
    let jana = db::get_contact(&db, ACCOUNT, "ct-jana")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(jana.company_name.as_deref(), Some("Nordlicht Handel GmbH"));
    assert_eq!(jana.home_address, None, "leere Anschrift");
    assert_eq!(jana.birthday.as_deref(), Some("1988-04-23"));
}

#[tokio::test]
async fn delta_updates_clears_removes_and_adds() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    synced_default(&db, &provider).await;
    provider.contacts("cf-default", [Step::Page(CONTACTS_DELTA)]);

    let report = sync_contacts(&db, &provider, ACCOUNT, &folder("cf-default"))
        .await
        .unwrap();

    assert_eq!(
        (report.upserted, report.removed, report.full),
        (2, 1, false)
    );
    assert_eq!(
        provider
            .cursors("contacts:cf-default")
            .last()
            .unwrap()
            .as_deref(),
        Some(DELTA_LINK_1)
    );
    assert_eq!(contact_ids(&db).await, ["ct-jana", "ct-mueller", "ct-sam"]);
    let jana = db::get_contact(&db, ACCOUNT, "ct-jana")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(jana.job_title.as_deref(), Some("Teamleitung Einkauf"));
    assert_eq!(jana.mobile_phone, None);
    assert_eq!(jana.home_phones, None);
    assert_eq!(jana.business_address, None);
    // Nicht gelieferte Felder bleiben.
    assert_eq!(jana.display_name.as_deref(), Some("Jana Ortmann"));
    assert_eq!(jana.email_addresses.map(|e| e.len()), Some(2));
    assert_eq!(jana.business_phones.unwrap(), ["+49 30 1234567"]);
    assert_eq!(
        db::delta_link(&db, ACCOUNT, &db::contacts_resource("cf-default"))
            .await
            .unwrap()
            .as_deref(),
        Some(DELTA_LINK_2)
    );
    // Der Suchindex folgt.
    assert_eq!(search(&db, "teamleitung").await, ["ct-jana"]);
    assert_eq!(search(&db, "1234567").await, ["ct-jana"], "Festnetz bleibt");
    assert!(search(&db, "170").await.is_empty(), "Mobilnummer geleert");
    assert!(search(&db, "Becker").await.is_empty());
    assert_eq!(search(&db, "sam").await, ["ct-sam"]);
}

#[tokio::test]
async fn same_delta_twice_gives_same_result() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    synced_default(&db, &provider).await;
    provider.contacts(
        "cf-default",
        [Step::Page(CONTACTS_DELTA), Step::Page(CONTACTS_DELTA)],
    );

    sync_contacts(&db, &provider, ACCOUNT, &folder("cf-default"))
        .await
        .unwrap();
    let once = db::list_contacts(&db, ACCOUNT, None).await.unwrap();
    sync_contacts(&db, &provider, ACCOUNT, &folder("cf-default"))
        .await
        .unwrap();

    assert_eq!(db::list_contacts(&db, ACCOUNT, None).await.unwrap(), once);
    assert_eq!(search(&db, "sam").await, ["ct-sam"]);
}

#[tokio::test]
async fn aborted_initial_sync_starts_over_without_duplicates() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    provider.contacts(
        "cf-default",
        [
            Step::Page(CONTACTS_1),
            Step::Fail(ProviderError::Network("offline".into())),
        ],
    );
    let err = sync_contacts(&db, &provider, ACCOUNT, &folder("cf-default"))
        .await
        .unwrap_err();
    assert!(matches!(
        err,
        SyncError::Provider(ProviderError::Network(_))
    ));
    assert_eq!(contact_ids(&db).await, ["ct-jana", "ct-tom"]);
    assert_eq!(
        db::delta_link(&db, ACCOUNT, &db::contacts_resource("cf-default"))
            .await
            .unwrap(),
        None
    );

    synced_default(&db, &provider).await;

    assert_eq!(contact_ids(&db).await, ["ct-jana", "ct-mueller", "ct-tom"]);
    assert_eq!(search(&db, "jana").await, ["ct-jana"]);
}

#[tokio::test]
async fn gone_delta_link_triggers_full_resync() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    synced_default(&db, &provider).await;
    provider.contacts(
        "cf-default",
        [
            Step::Fail(ProviderError::Reset),
            Step::Page(CONTACTS_RESYNC),
        ],
    );

    let report = sync_contacts(&db, &provider, ACCOUNT, &folder("cf-default"))
        .await
        .unwrap();

    assert!(report.full);
    assert_eq!((report.upserted, report.removed), (1, 3));
    assert_eq!(contact_ids(&db).await, ["ct-sam"]);
    let cursors = provider.cursors("contacts:cf-default");
    assert_eq!(
        cursors[cursors.len() - 2..],
        [Some(DELTA_LINK_1.to_owned()), None]
    );
}

#[tokio::test]
async fn throttled_request_waits_and_is_repeated() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    synced_default(&db, &provider).await;
    provider.contacts(
        "cf-default",
        [
            Step::Fail(ProviderError::Throttled {
                retry_after: Duration::from_millis(30),
            }),
            Step::Page(CONTACTS_DELTA),
        ],
    );

    let started = std::time::Instant::now();
    sync_contacts(&db, &provider, ACCOUNT, &folder("cf-default"))
        .await
        .unwrap();

    assert!(started.elapsed() >= Duration::from_millis(30));
    let cursors = provider.cursors("contacts:cf-default");
    assert_eq!(
        cursors[cursors.len() - 2..],
        [Some(DELTA_LINK_1.to_owned()), Some(DELTA_LINK_1.to_owned())]
    );
    assert_eq!(contact_ids(&db).await, ["ct-jana", "ct-mueller", "ct-sam"]);
}

#[tokio::test]
async fn late_removal_from_old_folder_keeps_moved_contact() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    provider.contacts("cf-family", [Step::Page(FAMILY)]);
    sync_contacts(&db, &provider, ACCOUNT, &folder("cf-family"))
        .await
        .unwrap();
    // Oma Ilse wandert in den Standardordner; dessen Abgleich kommt zuerst.
    provider.contacts(
        "cf-default",
        [Step::Page(
            r#"{"value": [{"id": "ct-oma", "displayName": "Oma Ilse"}],
                "@odata.deltaLink": "https://graph.microsoft.com/v1.0/d?$deltatoken=x"}"#,
        )],
    );
    sync_contacts(&db, &provider, ACCOUNT, &folder("cf-default"))
        .await
        .unwrap();
    provider.contacts(
        "cf-family",
        [Step::Page(
            r#"{"value": [{"id": "ct-oma", "@removed": {"reason": "deleted"}}],
                "@odata.deltaLink": "https://graph.microsoft.com/v1.0/d?$deltatoken=y"}"#,
        )],
    );

    sync_contacts(&db, &provider, ACCOUNT, &folder("cf-family"))
        .await
        .unwrap();

    let oma = db::get_contact(&db, ACCOUNT, "ct-oma")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(oma.folder_id, "cf-default");
    assert_eq!(oma.home_phones.unwrap(), ["0511 223344"]);
    assert_eq!(search(&db, "ilse").await, ["ct-oma"]);
}

#[tokio::test]
async fn search_ignores_accents_and_finds_address_parts() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    synced_default(&db, &provider).await;

    assert_eq!(search(&db, "renee").await, ["ct-mueller"]);
    assert_eq!(search(&db, "muller").await, ["ct-mueller"]);
    assert_eq!(
        search(&db, "mueller").await,
        ["ct-mueller"],
        "aus der Adresse"
    );
    assert_eq!(search(&db, "example.org").await, ["ct-jana"]);
    assert_eq!(search(&db, "ex").await, ["ct-mueller", "ct-jana", "ct-tom"]);
}
