//! Kontaktordner und Kontakte aus Graph-JSON.
//!
//! Anders als sonst unterscheidet das Einlesen hier ein fehlendes Feld (nicht
//! geliefert, `None`) von einem Feld mit `null` (beim Anbieter geleert, leerer
//! Wert). Bei Kontakten werden Telefonnummern oder Anschriften oft gelöscht;
//! ein Upsert soll sie dann nicht behalten.

use serde::{Deserialize, Deserializer};
use serde_json::{Map, Value, json};

use super::{GraphEmailAddress, invalid, parse_list_page, parse_page};
use crate::graph::ProviderError;
use crate::model::{Contact, ContactFields, ContactFolder, Page, PostalAddress, Recipient};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GraphContactFolder {
    id: String,
    parent_folder_id: Option<String>,
    display_name: Option<String>,
}

/// Liest ein vorhandenes Feld; `null` wird zum leeren Wert. Fehlt das Feld,
/// greift `#[serde(default)]` und es bleibt `None`.
fn present<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    Ok(Some(
        Option::<T>::deserialize(deserializer)?.unwrap_or_default(),
    ))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GraphContact {
    id: String,
    /// Nur bei einzeln abgefragten Kontakten von Bedeutung; im Delta gilt
    /// der abgefragte Ordner.
    parent_folder_id: Option<String>,
    #[serde(default, deserialize_with = "present")]
    display_name: Option<String>,
    #[serde(default, deserialize_with = "present")]
    given_name: Option<String>,
    #[serde(default, deserialize_with = "present")]
    middle_name: Option<String>,
    #[serde(default, deserialize_with = "present")]
    surname: Option<String>,
    #[serde(default, deserialize_with = "present")]
    nick_name: Option<String>,
    #[serde(default, deserialize_with = "present")]
    title: Option<String>,
    #[serde(default, deserialize_with = "present")]
    generation: Option<String>,
    #[serde(default, deserialize_with = "present")]
    file_as: Option<String>,
    #[serde(default, deserialize_with = "present")]
    email_addresses: Option<Vec<GraphEmailAddress>>,
    #[serde(default, deserialize_with = "present")]
    im_addresses: Option<Vec<String>>,
    #[serde(default, deserialize_with = "present")]
    business_phones: Option<Vec<String>>,
    #[serde(default, deserialize_with = "present")]
    home_phones: Option<Vec<String>>,
    #[serde(default, deserialize_with = "present")]
    mobile_phone: Option<String>,
    #[serde(default, deserialize_with = "present")]
    company_name: Option<String>,
    #[serde(default, deserialize_with = "present")]
    department: Option<String>,
    #[serde(default, deserialize_with = "present")]
    job_title: Option<String>,
    #[serde(default, deserialize_with = "present")]
    office_location: Option<String>,
    #[serde(default, deserialize_with = "present")]
    profession: Option<String>,
    #[serde(default, deserialize_with = "present")]
    manager: Option<String>,
    #[serde(default, deserialize_with = "present")]
    assistant_name: Option<String>,
    #[serde(default, deserialize_with = "present")]
    spouse_name: Option<String>,
    #[serde(default, deserialize_with = "present")]
    business_home_page: Option<String>,
    #[serde(default, deserialize_with = "present")]
    business_address: Option<PostalAddress>,
    #[serde(default, deserialize_with = "present")]
    home_address: Option<PostalAddress>,
    #[serde(default, deserialize_with = "present")]
    other_address: Option<PostalAddress>,
    #[serde(default, deserialize_with = "present")]
    birthday: Option<String>,
    #[serde(default, deserialize_with = "present")]
    personal_notes: Option<String>,
    #[serde(default, deserialize_with = "present")]
    categories: Option<Vec<String>>,
    change_key: Option<String>,
    last_modified_date_time: Option<String>,
}

/// Seite der Ordnerliste (`/me/contactFolders`), ohne Delta. Ob ein Ordner
/// der Standardordner ist, steht nicht darin.
pub fn parse_contact_folders_page(body: &str) -> Result<Page<ContactFolder>, ProviderError> {
    parse_list_page(body, |f: GraphContactFolder| {
        Ok(ContactFolder {
            id: f.id,
            parent_id: f.parent_folder_id,
            display_name: f.display_name,
            is_default: false,
        })
    })
}

/// Ordner der Kontakte in einer Liste wie `/me/contacts?$select=parentFolderId`,
/// in der Reihenfolge der Liste.
pub fn parse_contact_parents(body: &str) -> Result<Vec<String>, ProviderError> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Item {
        parent_folder_id: Option<String>,
    }
    #[derive(Deserialize)]
    struct List {
        value: Vec<Item>,
    }
    let list: List = serde_json::from_str(body).map_err(invalid)?;
    Ok(list
        .value
        .into_iter()
        .filter_map(|i| i.parent_folder_id)
        .collect())
}

/// Personen aus `/me/people`, je Mailadresse ein Empfänger mit dem
/// Anzeigenamen der Person, in der Reihenfolge der Relevanz laut Graph.
pub fn parse_people(body: &str) -> Result<Vec<Recipient>, ProviderError> {
    #[derive(Deserialize)]
    struct Address {
        address: Option<String>,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Person {
        display_name: Option<String>,
        #[serde(default)]
        scored_email_addresses: Vec<Address>,
    }
    #[derive(Deserialize)]
    struct List {
        value: Vec<Person>,
    }
    let list: List = serde_json::from_str(body).map_err(invalid)?;
    Ok(list
        .value
        .into_iter()
        .flat_map(|p| {
            let name = p.display_name.filter(|n| !n.trim().is_empty());
            p.scored_email_addresses
                .into_iter()
                .filter_map(|a| a.address.filter(|a| !a.trim().is_empty()))
                .map(move |address| Recipient {
                    name: name.clone(),
                    address: Some(address),
                })
        })
        .collect())
}

/// Delta-Seite der Kontakte eines Ordners. `folder_id` gilt statt
/// `parentFolderId`, weil eine Seite nur Kontakte dieses Ordners beschreibt.
pub fn parse_contacts_page(body: &str, folder_id: &str) -> Result<Page<Contact>, ProviderError> {
    parse_page(body, |c: GraphContact| Ok(contact(c, folder_id)))
}

/// Ein einzelner Kontakt, etwa die Antwort auf Anlegen oder Ändern. Er liegt
/// im Ordner `parentFolderId`, ohne Angabe in `folder_id`.
pub fn parse_contact(body: &str, folder_id: &str) -> Result<Contact, ProviderError> {
    let c: GraphContact = serde_json::from_str(body).map_err(invalid)?;
    let folder = c
        .parent_folder_id
        .clone()
        .filter(|f| !f.is_empty())
        .unwrap_or_else(|| folder_id.to_owned());
    Ok(contact(c, &folder))
}

/// Kontakte aus einer Liste wie `/me/contacts?$filter=…`, ohne Folgeseiten.
pub fn parse_contact_list(body: &str, folder_id: &str) -> Result<Vec<Contact>, ProviderError> {
    #[derive(Deserialize)]
    struct List {
        value: Vec<Value>,
    }
    let list: List = serde_json::from_str(body).map_err(invalid)?;
    list.value
        .into_iter()
        .map(|item| parse_contact(&item.to_string(), folder_id))
        .collect()
}

/// Inhalt für `POST …/contacts` und `PATCH /me/contacts/{id}`: nur die
/// gesetzten Felder. Geleerte Texte gehen als `null`, geleerte Anschriften
/// mit leeren Teilen, damit der Anbieter sie wirklich entfernt.
pub fn contact_payload(fields: &ContactFields) -> Value {
    let mut map = Map::new();
    let text = |value: &str| {
        let value = value.trim();
        if value.is_empty() {
            Value::Null
        } else {
            Value::String(value.to_owned())
        }
    };
    macro_rules! texts {
        ($($field:ident => $name:literal),* $(,)?) => {
            $(if let Some(value) = &fields.$field {
                map.insert($name.into(), text(value));
            })*
        };
    }
    texts!(
        display_name => "displayName",
        given_name => "givenName",
        middle_name => "middleName",
        surname => "surname",
        title => "title",
        mobile_phone => "mobilePhone",
        company_name => "companyName",
        department => "department",
        job_title => "jobTitle",
        business_home_page => "businessHomePage",
        personal_notes => "personalNotes",
    );
    if let Some(list) = &fields.email_addresses {
        let list: Vec<Value> = list
            .iter()
            .filter_map(|r| {
                let address = r.address.as_deref()?.trim();
                (!address.is_empty()).then(|| {
                    json!({
                        "address": address,
                        "name": r.name.as_deref().map(str::trim).filter(|n| !n.is_empty()).unwrap_or(address),
                    })
                })
            })
            .collect();
        map.insert("emailAddresses".into(), Value::Array(list));
    }
    for (name, list) in [
        ("businessPhones", &fields.business_phones),
        ("homePhones", &fields.home_phones),
    ] {
        if let Some(list) = list {
            let phones: Vec<&str> = list
                .iter()
                .map(|p| p.trim())
                .filter(|p| !p.is_empty())
                .collect();
            map.insert(name.into(), json!(phones));
        }
    }
    for (name, address) in [
        ("businessAddress", &fields.business_address),
        ("homeAddress", &fields.home_address),
    ] {
        if let Some(a) = address {
            let part =
                |v: &Option<String>| v.as_deref().map(str::trim).unwrap_or_default().to_owned();
            map.insert(
                name.into(),
                json!({
                    "street": part(&a.street),
                    "postalCode": part(&a.postal_code),
                    "city": part(&a.city),
                    "state": part(&a.state),
                    "countryOrRegion": part(&a.country_or_region),
                }),
            );
        }
    }
    if let Some(birthday) = &fields.birthday {
        // Mittag UTC: Das Datum bleibt in allen Zeitzonen dasselbe.
        let value = if crate::civil::parse_date(birthday).is_some() {
            Value::String(format!("{birthday}T12:00:00Z"))
        } else {
            Value::Null
        };
        map.insert("birthday".into(), value);
    }
    Value::Object(map)
}

fn contact(c: GraphContact, folder_id: &str) -> Contact {
    Contact {
        id: c.id,
        folder_id: folder_id.to_owned(),
        display_name: c.display_name,
        given_name: c.given_name,
        middle_name: c.middle_name,
        surname: c.surname,
        nick_name: c.nick_name,
        title: c.title,
        generation: c.generation,
        file_as: c.file_as,
        email_addresses: c.email_addresses.map(|list| {
            list.into_iter()
                .filter(|e| e.address.as_deref().is_some_and(|a| !a.trim().is_empty()))
                .map(|e| Recipient {
                    name: e.name.filter(|n| !n.trim().is_empty()),
                    address: e.address.map(|a| a.trim().to_owned()),
                })
                .collect()
        }),
        im_addresses: c.im_addresses.map(non_empty),
        business_phones: c.business_phones.map(non_empty),
        home_phones: c.home_phones.map(non_empty),
        mobile_phone: c.mobile_phone,
        company_name: c.company_name,
        department: c.department,
        job_title: c.job_title,
        office_location: c.office_location,
        profession: c.profession,
        manager: c.manager,
        assistant_name: c.assistant_name,
        spouse_name: c.spouse_name,
        business_home_page: c.business_home_page,
        business_address: c.business_address,
        home_address: c.home_address,
        other_address: c.other_address,
        birthday: c.birthday.map(|b| birthday_date(&b)),
        personal_notes: c.personal_notes,
        categories: c.categories.map(non_empty),
        change_key: c.change_key,
        modified_at: c.last_modified_date_time,
    }
}

fn non_empty(list: Vec<String>) -> Vec<String> {
    list.into_iter().filter(|v| !v.trim().is_empty()).collect()
}

/// Datum eines Geburtstags. Graph liefert einen Zeitpunkt in UTC, Outlook
/// legt ihn auf Mittag oder Mitternacht; maßgeblich ist nur das Datum.
/// Leer, wenn es keins ist.
fn birthday_date(value: &str) -> String {
    let date = value.get(..10).unwrap_or_default();
    if crate::civil::parse_date(date).is_some() {
        date.to_owned()
    } else {
        String::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Change, Next};

    const FOLDERS: &str = include_str!("../../fixtures/graph/contact_folders.json");
    const CONTACTS_1: &str = include_str!("../../fixtures/graph/contacts_initial_1.json");
    const CONTACTS_DELTA: &str = include_str!("../../fixtures/graph/contacts_delta_1.json");

    fn upserts(page: Page<Contact>) -> Vec<Contact> {
        page.changes
            .into_iter()
            .filter_map(|c| match c {
                Change::Upsert(c) | Change::Older(c) => Some(c),
                Change::Removed { .. } => None,
            })
            .collect()
    }

    #[test]
    fn parses_folder_list_without_link_as_last_page() {
        let page = parse_contact_folders_page(FOLDERS).unwrap();
        assert_eq!(page.next, Next::Done(String::new()));
        let Change::Upsert(first) = &page.changes[0] else {
            panic!("erwartet Ordner");
        };
        assert_eq!(first.display_name.as_deref(), Some("Kollegen"));
        assert_eq!(first.parent_id.as_deref(), Some("cf-default"));
        assert!(!first.is_default);
    }

    #[test]
    fn parses_full_contact() {
        let page = parse_contacts_page(CONTACTS_1, "cf-default").unwrap();
        assert!(matches!(page.next, Next::More(_)));
        let jana = upserts(page).remove(0);
        assert_eq!(jana.id, "ct-jana");
        assert_eq!(jana.folder_id, "cf-default");
        assert_eq!(jana.display_name.as_deref(), Some("Jana Ortmann"));
        assert_eq!(
            jana.email_addresses.unwrap(),
            [
                Recipient {
                    name: Some("Jana Ortmann".into()),
                    address: Some("jana.ortmann@example.org".into())
                },
                Recipient {
                    name: None,
                    address: Some("jana@example.net".into())
                }
            ]
        );
        assert_eq!(jana.business_phones.unwrap(), ["+49 30 1234567"]);
        assert_eq!(jana.mobile_phone.as_deref(), Some("+49 170 1234567"));
        assert_eq!(jana.birthday.as_deref(), Some("1988-04-23"));
        let address = jana.business_address.unwrap();
        assert_eq!(address.city.as_deref(), Some("Berlin"));
        assert_eq!(address.postal_code.as_deref(), Some("10115"));
        assert_eq!(jana.modified_at.as_deref(), Some("2026-11-02T09:14:00Z"));
    }

    #[test]
    fn null_means_cleared_and_missing_means_unknown() {
        let jana = upserts(parse_contacts_page(CONTACTS_DELTA, "cf-default").unwrap()).remove(0);
        // Im Delta geleert:
        assert_eq!(jana.mobile_phone.as_deref(), Some(""));
        assert_eq!(jana.business_address, Some(PostalAddress::default()));
        assert_eq!(jana.home_phones, Some(Vec::new()));
        // Geändert:
        assert_eq!(jana.job_title.as_deref(), Some("Teamleitung Einkauf"));
        // Nicht geliefert:
        assert_eq!(jana.given_name, None);
        assert_eq!(jana.email_addresses, None);
    }

    #[test]
    fn delta_reports_removed_contacts() {
        let page = parse_contacts_page(CONTACTS_DELTA, "cf-default").unwrap();
        assert!(page.changes.contains(&Change::Removed {
            id: "ct-tom".into()
        }));
        assert!(matches!(page.next, Next::Done(_)));
    }

    #[test]
    fn birthday_keeps_only_the_date() {
        assert_eq!(birthday_date("1988-04-23T11:59:00Z"), "1988-04-23");
        assert_eq!(birthday_date("1988-04-23"), "1988-04-23");
        assert_eq!(birthday_date("kein Datum"), "");
        assert_eq!(birthday_date(""), "");
    }

    #[test]
    fn people_become_one_recipient_per_address() {
        let body = r#"{"value":[
            {"displayName":"Lea Brandt","scoredEmailAddresses":[
                {"address":"lea.brandt@example.com","relevanceScore":8},
                {"address":"","relevanceScore":1}]},
            {"displayName":" ","scoredEmailAddresses":[{"address":"raum-3@example.com"}]},
            {"displayName":"Ohne Adresse"}
        ]}"#;
        let found = parse_people(body).unwrap();
        assert_eq!(
            found,
            vec![
                Recipient {
                    name: Some("Lea Brandt".into()),
                    address: Some("lea.brandt@example.com".into()),
                },
                Recipient {
                    name: None,
                    address: Some("raum-3@example.com".into()),
                },
            ]
        );
    }

    #[test]
    fn reads_parent_folders_of_contacts() {
        let body = r#"{"value":[{"id":"ct-1","parentFolderId":"cf-default"},{"id":"ct-2"}]}"#;
        assert_eq!(parse_contact_parents(body).unwrap(), ["cf-default"]);
        assert!(parse_contact_parents(r#"{"value":[]}"#).unwrap().is_empty());
    }

    #[test]
    fn single_contact_lives_in_its_parent_folder() {
        let body = r#"{"id":"ct-9","parentFolderId":"cf-family","displayName":"Lena Koch",
            "emailAddresses":[{"name":"Lena","address":" lena@example.org "}],"birthday":null}"#;
        let c = parse_contact(body, "cf-default").unwrap();
        assert_eq!(c.folder_id, "cf-family");
        assert_eq!(c.display_name.as_deref(), Some("Lena Koch"));
        assert_eq!(c.birthday.as_deref(), Some(""));
        assert_eq!(
            c.email_addresses.unwrap()[0].address.as_deref(),
            Some("lena@example.org")
        );
        let without = parse_contact(r#"{"id":"ct-9"}"#, "cf-default").unwrap();
        assert_eq!(without.folder_id, "cf-default");
        let list =
            parse_contact_list(r#"{"value":[{"id":"ct-1"},{"id":"ct-2"}]}"#, "cf-x").unwrap();
        assert_eq!(list.len(), 2);
    }

    #[test]
    fn payload_contains_only_set_fields_and_clears_with_null() {
        let fields = ContactFields {
            display_name: Some("Lena Koch".into()),
            mobile_phone: Some(" ".into()),
            email_addresses: Some(vec![
                Recipient {
                    name: None,
                    address: Some("lena@example.org".into()),
                },
                Recipient {
                    name: Some("leer".into()),
                    address: Some(" ".into()),
                },
            ]),
            business_phones: Some(vec!["030 1234".into(), "".into()]),
            home_address: Some(PostalAddress {
                city: Some("Köln".into()),
                ..PostalAddress::default()
            }),
            birthday: Some("1990-02-28".into()),
            personal_notes: Some(String::new()),
            ..ContactFields::default()
        };
        let payload = contact_payload(&fields);
        assert_eq!(
            payload,
            json!({
                "displayName": "Lena Koch",
                "mobilePhone": null,
                "personalNotes": null,
                "emailAddresses": [{"address": "lena@example.org", "name": "lena@example.org"}],
                "businessPhones": ["030 1234"],
                "homeAddress": {"street": "", "postalCode": "", "city": "Köln", "state": "", "countryOrRegion": ""},
                "birthday": "1990-02-28T12:00:00Z",
            })
        );
        let cleared = contact_payload(&ContactFields {
            birthday: Some(String::new()),
            ..ContactFields::default()
        });
        assert_eq!(cleared, json!({ "birthday": null }));
        assert_eq!(contact_payload(&ContactFields::default()), json!({}));
    }
}
