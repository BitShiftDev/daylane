//! Kontaktordner und Kontakte. Alle Schreibvorgänge sind wiederholbar; nicht
//! gelieferte Felder (`None`) behalten ihren bisherigen Wert, geleerte
//! werden als leere Zeichenkette bzw. leere Liste gespeichert.

use std::collections::{HashMap, HashSet};

use sqlx::sqlite::SqliteRow;
use sqlx::{Row, SqliteConnection};

use super::{Db, from_json, to_json};
use crate::model::{Contact, ContactFolder, PostalAddress};

/// Alle Mailadressen aus den Kontakten, klein geschrieben; `None`, solange der
/// Standardordner noch nie vollständig abgeglichen wurde. Bei einem geteilten
/// Postfach sind es die Kontakte des Kontos, über das es läuft.
pub async fn contact_addresses(db: &Db, account_id: &str) -> sqlx::Result<Option<HashSet<String>>> {
    let person_id: String =
        sqlx::query_scalar("SELECT COALESCE(MAX(shared_via), ?1) FROM account WHERE id = ?1")
            .bind(account_id)
            .fetch_one(db)
            .await?;
    let synced: bool = sqlx::query_scalar(
        "SELECT EXISTS (
             SELECT 1 FROM contact_folder f
             JOIN sync_state s ON s.account_id = f.account_id AND s.resource = 'contacts:' || f.id
             WHERE f.account_id = ? AND f.is_default = 1)",
    )
    .bind(&person_id)
    .fetch_one(db)
    .await?;
    if !synced {
        return Ok(None);
    }
    let addresses: Vec<String> = sqlx::query_scalar(
        "SELECT json_extract(e.value, '$.address')
         FROM contact c, json_each(COALESCE(NULLIF(c.email_addresses, ''), '[]')) e
         WHERE c.account_id = ? AND json_extract(e.value, '$.address') IS NOT NULL",
    )
    .bind(&person_id)
    .fetch_all(db)
    .await?;
    Ok(Some(
        addresses
            .iter()
            .map(|a| a.trim().to_lowercase())
            .filter(|a| !a.is_empty())
            .collect(),
    ))
}

/// Sync-Stand der Kontakte eines Ordners.
pub fn contacts_resource(folder_id: &str) -> String {
    format!("contacts:{folder_id}")
}

// ---------- Ordner ----------

/// Legt einen Kontaktordner an oder aktualisiert ihn; `position` ist seine
/// Stelle in der Liste des Anbieters.
pub async fn upsert_contact_folder(
    conn: &mut SqliteConnection,
    account_id: &str,
    folder: &ContactFolder,
    position: i64,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO contact_folder (account_id, id, parent_id, display_name, is_default, position)
         VALUES (?, ?, ?, ?, ?, ?)
         ON CONFLICT (account_id, id) DO UPDATE SET
             parent_id    = COALESCE(excluded.parent_id,    contact_folder.parent_id),
             display_name = COALESCE(excluded.display_name, contact_folder.display_name),
             is_default   = excluded.is_default,
             position     = excluded.position",
    )
    .bind(account_id)
    .bind(&folder.id)
    .bind(&folder.parent_id)
    .bind(&folder.display_name)
    .bind(folder.is_default)
    .bind(position)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Löscht einen Kontaktordner samt seinen Kontakten und seinem Sync-Stand.
pub async fn delete_contact_folder(
    conn: &mut SqliteConnection,
    account_id: &str,
    folder_id: &str,
) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM contact WHERE account_id = ? AND folder_id = ?")
        .bind(account_id)
        .bind(folder_id)
        .execute(&mut *conn)
        .await?;
    sqlx::query("DELETE FROM sync_state WHERE account_id = ? AND resource = ?")
        .bind(account_id)
        .bind(contacts_resource(folder_id))
        .execute(&mut *conn)
        .await?;
    sqlx::query("DELETE FROM contact_folder WHERE account_id = ? AND id = ?")
        .bind(account_id)
        .bind(folder_id)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

/// Alle Kontaktordner eines Kontos, der Standardordner zuerst, sonst in der
/// Reihenfolge des Anbieters.
pub async fn list_contact_folders(db: &Db, account_id: &str) -> sqlx::Result<Vec<ContactFolder>> {
    let mut conn = db.acquire().await?;
    list_contact_folders_in(&mut conn, account_id).await
}

/// Wie `list_contact_folders`, innerhalb einer Transaktion.
pub async fn list_contact_folders_in(
    conn: &mut SqliteConnection,
    account_id: &str,
) -> sqlx::Result<Vec<ContactFolder>> {
    let rows = sqlx::query(
        "SELECT id, parent_id, display_name, is_default FROM contact_folder
         WHERE account_id = ?
         ORDER BY is_default DESC, position, display_name COLLATE NOCASE, id",
    )
    .bind(account_id)
    .fetch_all(&mut *conn)
    .await?;
    rows.iter()
        .map(|r| {
            Ok(ContactFolder {
                id: r.try_get("id")?,
                parent_id: r.try_get("parent_id")?,
                display_name: r.try_get("display_name")?,
                is_default: r.try_get("is_default")?,
            })
        })
        .collect()
}

// ---------- Kontakte ----------

/// Spalten, die `contact_from_row` liest.
macro_rules! contact_columns {
    () => {
        "id, folder_id, display_name, given_name, middle_name, surname, nick_name, title,
         generation, file_as, email_addresses, im_addresses, business_phones, home_phones,
         mobile_phone, company_name, department, job_title, office_location, profession,
         manager, assistant_name, spouse_name, business_home_page, business_address,
         home_address, other_address, birthday, personal_notes, categories, change_key,
         modified_at"
    };
}

/// Sortierung nach dem angezeigten Namen; ohne Namen nach der ersten Adresse.
macro_rules! contact_order {
    () => {
        " ORDER BY COALESCE(NULLIF(display_name, ''), NULLIF(file_as, ''),
                   json_extract(email_addresses, '$[0].address'), '') COLLATE NOCASE, id"
    };
}

/// Anschrift für die Datenbank: leer gespeichert, wenn sie keine Angabe enthält.
fn address_column(address: &Option<PostalAddress>) -> Option<String> {
    address.as_ref().map(|a| {
        if a.is_empty() {
            String::new()
        } else {
            serde_json::to_string(a).expect("Serialisierung einfacher Typen schlägt nicht fehl")
        }
    })
}

/// Legt einen Kontakt an oder aktualisiert ihn. Der Ordner wird immer übernommen.
pub async fn upsert_contact(
    conn: &mut SqliteConnection,
    account_id: &str,
    contact: &Contact,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO contact
             (account_id, id, folder_id, display_name, given_name, middle_name, surname,
              nick_name, title, generation, file_as, email_addresses, im_addresses,
              business_phones, home_phones, mobile_phone, company_name, department, job_title,
              office_location, profession, manager, assistant_name, spouse_name,
              business_home_page, business_address, home_address, other_address, birthday,
              personal_notes, categories, change_key, modified_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?,
                 ?, ?, ?, ?, ?, ?)
         ON CONFLICT (account_id, id) DO UPDATE SET
             folder_id          = excluded.folder_id,
             display_name       = COALESCE(excluded.display_name,       contact.display_name),
             given_name         = COALESCE(excluded.given_name,         contact.given_name),
             middle_name        = COALESCE(excluded.middle_name,        contact.middle_name),
             surname            = COALESCE(excluded.surname,            contact.surname),
             nick_name          = COALESCE(excluded.nick_name,          contact.nick_name),
             title              = COALESCE(excluded.title,              contact.title),
             generation         = COALESCE(excluded.generation,         contact.generation),
             file_as            = COALESCE(excluded.file_as,            contact.file_as),
             email_addresses    = COALESCE(excluded.email_addresses,    contact.email_addresses),
             im_addresses       = COALESCE(excluded.im_addresses,       contact.im_addresses),
             business_phones    = COALESCE(excluded.business_phones,    contact.business_phones),
             home_phones        = COALESCE(excluded.home_phones,        contact.home_phones),
             mobile_phone       = COALESCE(excluded.mobile_phone,       contact.mobile_phone),
             company_name       = COALESCE(excluded.company_name,       contact.company_name),
             department         = COALESCE(excluded.department,         contact.department),
             job_title          = COALESCE(excluded.job_title,          contact.job_title),
             office_location    = COALESCE(excluded.office_location,    contact.office_location),
             profession         = COALESCE(excluded.profession,         contact.profession),
             manager            = COALESCE(excluded.manager,            contact.manager),
             assistant_name     = COALESCE(excluded.assistant_name,     contact.assistant_name),
             spouse_name        = COALESCE(excluded.spouse_name,        contact.spouse_name),
             business_home_page = COALESCE(excluded.business_home_page, contact.business_home_page),
             business_address   = COALESCE(excluded.business_address,   contact.business_address),
             home_address       = COALESCE(excluded.home_address,       contact.home_address),
             other_address      = COALESCE(excluded.other_address,      contact.other_address),
             birthday           = COALESCE(excluded.birthday,           contact.birthday),
             personal_notes     = COALESCE(excluded.personal_notes,     contact.personal_notes),
             categories         = COALESCE(excluded.categories,         contact.categories),
             change_key         = COALESCE(excluded.change_key,         contact.change_key),
             modified_at        = COALESCE(excluded.modified_at,        contact.modified_at)",
    )
    .bind(account_id)
    .bind(&contact.id)
    .bind(&contact.folder_id)
    .bind(&contact.display_name)
    .bind(&contact.given_name)
    .bind(&contact.middle_name)
    .bind(&contact.surname)
    .bind(&contact.nick_name)
    .bind(&contact.title)
    .bind(&contact.generation)
    .bind(&contact.file_as)
    .bind(to_json(&contact.email_addresses))
    .bind(to_json(&contact.im_addresses))
    .bind(to_json(&contact.business_phones))
    .bind(to_json(&contact.home_phones))
    .bind(&contact.mobile_phone)
    .bind(&contact.company_name)
    .bind(&contact.department)
    .bind(&contact.job_title)
    .bind(&contact.office_location)
    .bind(&contact.profession)
    .bind(&contact.manager)
    .bind(&contact.assistant_name)
    .bind(&contact.spouse_name)
    .bind(&contact.business_home_page)
    .bind(address_column(&contact.business_address))
    .bind(address_column(&contact.home_address))
    .bind(address_column(&contact.other_address))
    .bind(&contact.birthday)
    .bind(&contact.personal_notes)
    .bind(to_json(&contact.categories))
    .bind(&contact.change_key)
    .bind(&contact.modified_at)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Löscht einen Kontakt, aber nur, wenn er noch im genannten Ordner liegt;
/// sonst könnte die späte Meldung des alten Ordners einen verschobenen Kontakt löschen.
pub async fn delete_contact_in_folder(
    conn: &mut SqliteConnection,
    account_id: &str,
    folder_id: &str,
    contact_id: &str,
) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM contact WHERE account_id = ? AND folder_id = ? AND id = ?")
        .bind(account_id)
        .bind(folder_id)
        .bind(contact_id)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

/// Löscht einen Kontakt, gleich in welchem Ordner er liegt.
pub async fn delete_contact(
    conn: &mut SqliteConnection,
    account_id: &str,
    contact_id: &str,
) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM contact WHERE account_id = ? AND id = ?")
        .bind(account_id)
        .bind(contact_id)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

pub async fn contact_folder_exists(
    conn: &mut SqliteConnection,
    account_id: &str,
    folder_id: &str,
) -> sqlx::Result<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM contact_folder WHERE account_id = ? AND id = ?)",
    )
    .bind(account_id)
    .bind(folder_id)
    .fetch_one(&mut *conn)
    .await
}

pub async fn contact_ids_in_folder(
    conn: &mut SqliteConnection,
    account_id: &str,
    folder_id: &str,
) -> sqlx::Result<HashSet<String>> {
    let ids: Vec<String> =
        sqlx::query_scalar("SELECT id FROM contact WHERE account_id = ? AND folder_id = ?")
            .bind(account_id)
            .bind(folder_id)
            .fetch_all(&mut *conn)
            .await?;
    Ok(ids.into_iter().collect())
}

/// Alle Kontakte eines Kontos, nach Namen sortiert; mit `folder_id` nur die
/// eines Ordners.
pub async fn list_contacts(
    db: &Db,
    account_id: &str,
    folder_id: Option<&str>,
) -> sqlx::Result<Vec<Contact>> {
    let rows = sqlx::query(concat!(
        "SELECT ",
        contact_columns!(),
        " FROM contact WHERE account_id = ?1 AND (?2 IS NULL OR folder_id = ?2)",
        contact_order!()
    ))
    .bind(account_id)
    .bind(folder_id)
    .fetch_all(db)
    .await?;
    rows.iter().map(contact_from_row).collect()
}

pub async fn get_contact(
    db: &Db,
    account_id: &str,
    contact_id: &str,
) -> sqlx::Result<Option<Contact>> {
    let row = sqlx::query(concat!(
        "SELECT ",
        contact_columns!(),
        " FROM contact WHERE account_id = ? AND id = ?"
    ))
    .bind(account_id)
    .bind(contact_id)
    .fetch_optional(db)
    .await?;
    row.as_ref().map(contact_from_row).transpose()
}

/// Zahl der Kontakte je Ordner; Ordner ohne Kontakte fehlen.
pub async fn contact_counts(db: &Db, account_id: &str) -> sqlx::Result<HashMap<String, i64>> {
    let rows: Vec<(String, i64)> = sqlx::query_as(
        "SELECT folder_id, count(*) FROM contact WHERE account_id = ? GROUP BY folder_id",
    )
    .bind(account_id)
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().collect())
}

/// Kontakte, die zur Abfrage `query` (siehe `super::fts_query`) passen, in
/// Name, Adressen, Firma oder Telefonnummern; nach Namen sortiert. Mit
/// `folder_id` nur die eines Ordners.
pub async fn search_contacts(
    db: &Db,
    account_id: &str,
    folder_id: Option<&str>,
    query: &str,
    limit: i64,
) -> sqlx::Result<Vec<Contact>> {
    let rows = sqlx::query(concat!(
        "SELECT ",
        contact_columns!(),
        " FROM contact
         WHERE account_id = ?1 AND (?2 IS NULL OR folder_id = ?2)
           AND rowid IN (SELECT rowid FROM contact_search WHERE contact_search MATCH ?3)",
        contact_order!(),
        " LIMIT ?4"
    ))
    .bind(account_id)
    .bind(folder_id)
    .bind(query)
    .bind(limit)
    .fetch_all(db)
    .await?;
    rows.iter().map(contact_from_row).collect()
}

/// Kontakte für Adressvorschläge: nur Name und Mailadressen zählen, nicht
/// Firma oder Telefonnummer. `query` wie bei `search_contacts`.
pub async fn suggest_contacts(
    db: &Db,
    account_id: &str,
    query: &str,
    limit: i64,
) -> sqlx::Result<Vec<Contact>> {
    let rows = sqlx::query(concat!(
        "SELECT ",
        contact_columns!(),
        " FROM contact
         WHERE account_id = ?1
           AND email_addresses IS NOT NULL AND email_addresses NOT IN ('', '[]')
           AND rowid IN (SELECT rowid FROM contact_search WHERE contact_search MATCH ?2)",
        contact_order!(),
        " LIMIT ?3"
    ))
    .bind(account_id)
    .bind(format!("{{name emails}} : ({query})"))
    .bind(limit)
    .fetch_all(db)
    .await?;
    rows.iter().map(contact_from_row).collect()
}

fn contact_from_row(r: &SqliteRow) -> sqlx::Result<Contact> {
    let text = |column: &str| -> sqlx::Result<Option<String>> {
        Ok(r.try_get::<Option<String>, _>(column)?
            .filter(|v| !v.is_empty()))
    };
    fn list<T: serde::de::DeserializeOwned>(value: Option<String>) -> sqlx::Result<Option<Vec<T>>> {
        Ok(from_json::<Vec<T>>(value.filter(|v| !v.is_empty()))?.filter(|l| !l.is_empty()))
    }
    let address = |column: &str| -> sqlx::Result<Option<PostalAddress>> {
        Ok(from_json::<PostalAddress>(text(column)?)?.filter(|a| !a.is_empty()))
    };
    Ok(Contact {
        id: r.try_get("id")?,
        folder_id: r.try_get("folder_id")?,
        display_name: text("display_name")?,
        given_name: text("given_name")?,
        middle_name: text("middle_name")?,
        surname: text("surname")?,
        nick_name: text("nick_name")?,
        title: text("title")?,
        generation: text("generation")?,
        file_as: text("file_as")?,
        email_addresses: list(r.try_get("email_addresses")?)?,
        im_addresses: list(r.try_get("im_addresses")?)?,
        business_phones: list(r.try_get("business_phones")?)?,
        home_phones: list(r.try_get("home_phones")?)?,
        mobile_phone: text("mobile_phone")?,
        company_name: text("company_name")?,
        department: text("department")?,
        job_title: text("job_title")?,
        office_location: text("office_location")?,
        profession: text("profession")?,
        manager: text("manager")?,
        assistant_name: text("assistant_name")?,
        spouse_name: text("spouse_name")?,
        business_home_page: text("business_home_page")?,
        business_address: address("business_address")?,
        home_address: address("home_address")?,
        other_address: address("other_address")?,
        birthday: text("birthday")?,
        personal_notes: text("personal_notes")?,
        categories: list(r.try_get("categories")?)?,
        change_key: text("change_key")?,
        modified_at: text("modified_at")?,
    })
}

#[cfg(test)]
mod tests {
    use super::super::{fts_query, open_in_memory, upsert_account};
    use super::*;
    use crate::model::Recipient;

    const ACCOUNT: &str = "acc-1";

    async fn setup() -> Db {
        let db = open_in_memory().await;
        upsert_account(&db, ACCOUNT, "alex@example.org", Some("Alex"))
            .await
            .unwrap();
        db
    }

    fn renee() -> Contact {
        Contact {
            id: "ct-1".into(),
            folder_id: "cf-default".into(),
            display_name: Some("Dr. Renée Müller".into()),
            given_name: Some("Renée".into()),
            surname: Some("Müller".into()),
            email_addresses: Some(vec![Recipient {
                name: Some("Renée Müller".into()),
                address: Some("r.mueller@praxis.example.de".into()),
            }]),
            business_phones: Some(vec!["0221 998877".into()]),
            mobile_phone: Some("+49 171 5550001".into()),
            company_name: Some("Praxis am Ring".into()),
            home_address: Some(PostalAddress {
                city: Some("Köln".into()),
                ..PostalAddress::default()
            }),
            ..Contact::default()
        }
    }

    async fn put(db: &Db, contact: &Contact) {
        let mut conn = db.acquire().await.unwrap();
        upsert_contact(&mut conn, ACCOUNT, contact).await.unwrap();
    }

    async fn search(db: &Db, input: &str) -> Vec<String> {
        search_contacts(db, ACCOUNT, None, &fts_query(input).unwrap(), 20)
            .await
            .unwrap()
            .into_iter()
            .map(|c| c.id)
            .collect()
    }

    #[tokio::test]
    async fn stores_and_reads_contact() {
        let db = setup().await;
        put(&db, &renee()).await;
        assert_eq!(
            get_contact(&db, ACCOUNT, "ct-1").await.unwrap(),
            Some(renee())
        );
    }

    #[tokio::test]
    async fn missing_fields_stay_and_cleared_fields_go() {
        let db = setup().await;
        put(&db, &renee()).await;

        put(
            &db,
            &Contact {
                id: "ct-1".into(),
                folder_id: "cf-default".into(),
                mobile_phone: Some(String::new()),
                business_phones: Some(Vec::new()),
                home_address: Some(PostalAddress::default()),
                job_title: Some("Ärztin".into()),
                ..Contact::default()
            },
        )
        .await;

        let stored = get_contact(&db, ACCOUNT, "ct-1").await.unwrap().unwrap();
        assert_eq!(stored.display_name.as_deref(), Some("Dr. Renée Müller"));
        assert_eq!(stored.job_title.as_deref(), Some("Ärztin"));
        assert_eq!(stored.mobile_phone, None);
        assert_eq!(stored.business_phones, None);
        assert_eq!(stored.home_address, None);
        assert!(stored.email_addresses.is_some());
    }

    #[tokio::test]
    async fn search_finds_name_address_company_and_phone() {
        let db = setup().await;
        put(&db, &renee()).await;

        assert_eq!(search(&db, "Renee").await, ["ct-1"]);
        assert_eq!(search(&db, "mul").await, ["ct-1"]);
        assert_eq!(search(&db, "mueller").await, ["ct-1"]);
        assert_eq!(search(&db, "praxis ring").await, ["ct-1"]);
        assert_eq!(search(&db, "998877").await, ["ct-1"]);
        assert_eq!(search(&db, "5550001").await, ["ct-1"]);
        assert!(
            search(&db, "Köln").await.is_empty(),
            "Anschriften nicht im Index"
        );
        assert!(search(&db, "Becker").await.is_empty());
    }

    #[tokio::test]
    async fn search_follows_changes_and_deletions() {
        let db = setup().await;
        put(&db, &renee()).await;
        put(
            &db,
            &Contact {
                id: "ct-1".into(),
                folder_id: "cf-default".into(),
                company_name: Some("Klinik Nord".into()),
                business_phones: Some(Vec::new()),
                ..Contact::default()
            },
        )
        .await;
        assert_eq!(search(&db, "klinik").await, ["ct-1"]);
        assert!(search(&db, "praxis ring").await.is_empty());
        assert!(search(&db, "998877").await.is_empty());

        let mut conn = db.acquire().await.unwrap();
        delete_contact_in_folder(&mut conn, ACCOUNT, "cf-other", "ct-1")
            .await
            .unwrap();
        drop(conn);
        assert_eq!(search(&db, "klinik").await, ["ct-1"], "anderer Ordner");

        let mut conn = db.acquire().await.unwrap();
        delete_contact_in_folder(&mut conn, ACCOUNT, "cf-default", "ct-1")
            .await
            .unwrap();
        drop(conn);
        assert!(search(&db, "klinik").await.is_empty());
    }

    #[tokio::test]
    async fn contacts_are_sorted_by_name_then_address() {
        let db = setup().await;
        for (id, name, address) in [
            ("ct-a", Some("zora Lange"), "z@example.org"),
            ("ct-b", None, "b@example.org"),
            ("ct-c", Some("Anton Weber"), "a@example.org"),
        ] {
            put(
                &db,
                &Contact {
                    id: id.into(),
                    folder_id: if id == "ct-b" { "cf-x" } else { "cf-default" }.into(),
                    display_name: name.map(Into::into),
                    email_addresses: Some(vec![Recipient {
                        name: None,
                        address: Some(address.into()),
                    }]),
                    ..Contact::default()
                },
            )
            .await;
        }
        let ids = |list: Vec<Contact>| list.into_iter().map(|c| c.id).collect::<Vec<_>>();
        assert_eq!(
            ids(list_contacts(&db, ACCOUNT, None).await.unwrap()),
            ["ct-c", "ct-b", "ct-a"]
        );
        assert_eq!(
            ids(list_contacts(&db, ACCOUNT, Some("cf-default"))
                .await
                .unwrap()),
            ["ct-c", "ct-a"]
        );
    }

    #[tokio::test]
    async fn search_and_counts_per_folder() {
        let db = setup().await;
        put(&db, &renee()).await;
        put(
            &db,
            &Contact {
                id: "ct-2".into(),
                folder_id: "cf-family".into(),
                display_name: Some("Renate Müller".into()),
                ..Contact::default()
            },
        )
        .await;
        let query = fts_query("müller").unwrap();
        let ids = |list: Vec<Contact>| list.into_iter().map(|c| c.id).collect::<Vec<_>>();
        assert_eq!(
            ids(search_contacts(&db, ACCOUNT, None, &query, 20)
                .await
                .unwrap()),
            ["ct-1", "ct-2"]
        );
        assert_eq!(
            ids(search_contacts(&db, ACCOUNT, Some("cf-family"), &query, 20)
                .await
                .unwrap()),
            ["ct-2"]
        );
        let counts = contact_counts(&db, ACCOUNT).await.unwrap();
        assert_eq!(counts.get("cf-default"), Some(&1));
        assert_eq!(counts.get("cf-family"), Some(&1));
        assert_eq!(counts.len(), 2);
    }

    #[tokio::test]
    async fn removing_account_removes_contacts_and_index() {
        let db = setup().await;
        put(&db, &renee()).await;
        super::super::remove_account(&db, ACCOUNT).await.unwrap();
        let left: i64 = sqlx::query_scalar("SELECT count(*) FROM contact_search")
            .fetch_one(&db)
            .await
            .unwrap();
        assert_eq!(left, 0);
    }
}
