//! Kontakte: Abgleich im Hintergrund und auf Wunsch, Ordner, Liste, Suche
//! und Details für die Oberfläche.

use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use super::{AppState, CommandError, CommandResult, ErrorKind};
use crate::db;
use crate::graph::ProviderError;
use crate::model::{Contact, PostalAddress, Recipient};
use crate::sync::{self, SyncError};

/// So viele Treffer liefert eine Suche in den Kontakten höchstens.
const CONTACT_SEARCH_LIMIT: i64 = 500;

/// Kontakte ändern sich selten; sie werden im Hintergrund höchstens so oft
/// abgeglichen.
pub const CONTACTS_INTERVAL: Duration = Duration::from_secs(15 * 60);

/// Ereignis nach jedem Kontaktabgleich im Hintergrund, mit `ContactsSyncSummary`.
pub const CONTACTS_SYNCED_EVENT: &str = "contacts-synced";
/// Ereignis nach einem fehlgeschlagenen Kontaktabgleich im Hintergrund, mit `CommandError`.
pub const CONTACTS_SYNC_FAILED_EVENT: &str = "contacts-sync-failed";

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContactsSyncSummary {
    folders_changed: usize,
    contacts_changed: usize,
}

impl AppState {
    /// Gleicht Kontaktordner und Kontakte ab, wenn `force` gesetzt oder es
    /// fällig ist. `None`, wenn nichts zu tun war.
    pub(super) async fn sync_contacts_now(
        &self,
        force: bool,
    ) -> CommandResult<Option<ContactsSyncSummary>> {
        let _sync = self.contacts_lock.lock().await;
        let due = force
            || self
                .contacts_synced
                .lock()
                .expect("Sperre nicht vergiftet")
                .is_none_or(|at| at.elapsed() >= CONTACTS_INTERVAL);
        if !due {
            return Ok(None);
        }
        let session = self.session().await?;
        let account_id = session.account_id().to_owned();
        let graph = self.graph(&session);

        let folders_report = sync::sync_contact_folders(&self.db, &graph, &account_id).await?;
        let mut contacts_changed = 0;
        for folder in db::list_contact_folders(&self.db, &account_id).await? {
            match sync::sync_contacts(&self.db, &graph, &account_id, &folder).await {
                Ok(report) => contacts_changed += report.upserted + report.removed,
                // Ein Ordner, der gerade verschwunden ist, soll die übrigen
                // nicht aufhalten; der nächste Ordnerabgleich räumt ihn weg.
                Err(SyncError::Provider(ProviderError::Http {
                    status: 403 | 404, ..
                })) if !folder.is_default => {}
                Err(e) => return Err(e.into()),
            }
        }
        *self.contacts_synced.lock().expect("Sperre nicht vergiftet") = Some(Instant::now());
        Ok(Some(ContactsSyncSummary {
            folders_changed: folders_report.upserted + folders_report.removed,
            contacts_changed,
        }))
    }
}

/// Gleicht die Kontakte ab, wenn es fällig ist, und meldet das Ergebnis der
/// Oberfläche.
pub(super) async fn sync_contacts_if_due(app: &AppHandle) {
    let state = app.state::<AppState>();
    let _ = match state.sync_contacts_now(false).await {
        Ok(Some(summary)) => app.emit(CONTACTS_SYNCED_EVENT, summary),
        Ok(None) => Ok(()),
        Err(e) if e.kind == ErrorKind::SignedOut => Ok(()),
        Err(e) => app.emit(CONTACTS_SYNC_FAILED_EVENT, e),
    };
}

/// Gleicht Kontaktordner und Kontakte sofort ab, etwa beim Öffnen der
/// Kontakte oder über „Abgleichen“.
#[tauri::command]
pub async fn sync_contacts(state: State<'_, AppState>) -> CommandResult<ContactsSyncSummary> {
    Ok(state.sync_contacts_now(true).await?.unwrap_or_default())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContactFolderSummary {
    id: String,
    /// Den Standardordner nennt Graph ohne Namen; die Oberfläche nennt ihn „Kontakte“.
    name: Option<String>,
    is_default: bool,
    contact_count: i64,
}

/// Kontaktordner aus der lokalen Datenbank, der Standardordner zuerst.
#[tauri::command]
pub async fn contact_folders(
    state: State<'_, AppState>,
) -> CommandResult<Vec<ContactFolderSummary>> {
    let session = state.session().await?;
    let account_id = session.account_id();
    let counts = db::contact_counts(&state.db, account_id).await?;
    Ok(db::list_contact_folders(&state.db, account_id)
        .await?
        .into_iter()
        .map(|f| ContactFolderSummary {
            contact_count: counts.get(&f.id).copied().unwrap_or(0),
            id: f.id,
            name: f.display_name.filter(|n| !n.trim().is_empty()),
            is_default: f.is_default,
        })
        .collect())
}

/// Eine Zeile der Kontaktliste.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContactSummary {
    id: String,
    folder_id: String,
    /// Anzeigename, sonst der zusammengesetzte Name, „Speichern unter“, die
    /// Firma oder die erste Mailadresse; `None`, wenn nichts davon da ist.
    name: Option<String>,
    /// Erste Mailadresse.
    email: Option<String>,
    company_name: Option<String>,
    job_title: Option<String>,
}

impl From<Contact> for ContactSummary {
    fn from(c: Contact) -> Self {
        Self {
            name: contact_name(&c),
            email: first_address(&c),
            id: c.id,
            folder_id: c.folder_id,
            company_name: c.company_name,
            job_title: c.job_title,
        }
    }
}

/// Kontakte aus der lokalen Datenbank, nach Namen sortiert: alle oder die
/// eines Ordners, mit `query` nur die passenden (Name, Mailadresse, Firma,
/// Telefonnummer; jedes Wort auch als Wortanfang).
#[tauri::command]
pub async fn contacts(
    state: State<'_, AppState>,
    folder_id: Option<String>,
    query: Option<String>,
) -> CommandResult<Vec<ContactSummary>> {
    let session = state.session().await?;
    let account_id = session.account_id();
    let folder_id = folder_id.as_deref();
    let found = match query.as_deref().map(str::trim).filter(|q| !q.is_empty()) {
        None => db::list_contacts(&state.db, account_id, folder_id).await?,
        Some(query) => match db::fts_query(query) {
            Some(fts) => {
                db::search_contacts(&state.db, account_id, folder_id, &fts, CONTACT_SEARCH_LIMIT)
                    .await?
            }
            None => Vec::new(),
        },
    };
    Ok(found.into_iter().map(ContactSummary::from).collect())
}

/// Alles, was die Detailansicht eines Kontakts zeigt. Leere Angaben fehlen
/// (`None`) bzw. sind leere Listen.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContactDetail {
    id: String,
    folder_id: String,
    name: Option<String>,
    given_name: Option<String>,
    middle_name: Option<String>,
    surname: Option<String>,
    nick_name: Option<String>,
    title: Option<String>,
    generation: Option<String>,
    email_addresses: Vec<Recipient>,
    im_addresses: Vec<String>,
    business_phones: Vec<String>,
    home_phones: Vec<String>,
    mobile_phone: Option<String>,
    company_name: Option<String>,
    department: Option<String>,
    job_title: Option<String>,
    office_location: Option<String>,
    profession: Option<String>,
    manager: Option<String>,
    assistant_name: Option<String>,
    spouse_name: Option<String>,
    business_home_page: Option<String>,
    business_address: Option<PostalAddress>,
    home_address: Option<PostalAddress>,
    other_address: Option<PostalAddress>,
    /// `YYYY-MM-DD`.
    birthday: Option<String>,
    personal_notes: Option<String>,
    categories: Vec<String>,
    /// Letzte Änderung beim Anbieter, UTC.
    modified_at: Option<String>,
}

impl From<Contact> for ContactDetail {
    fn from(c: Contact) -> Self {
        Self {
            name: contact_name(&c),
            id: c.id,
            folder_id: c.folder_id,
            given_name: c.given_name,
            middle_name: c.middle_name,
            surname: c.surname,
            nick_name: c.nick_name,
            title: c.title,
            generation: c.generation,
            email_addresses: c
                .email_addresses
                .unwrap_or_default()
                .into_iter()
                .filter(|r| r.address.as_deref().is_some_and(|a| !a.trim().is_empty()))
                .collect(),
            im_addresses: c.im_addresses.unwrap_or_default(),
            business_phones: c.business_phones.unwrap_or_default(),
            home_phones: c.home_phones.unwrap_or_default(),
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
            birthday: c.birthday,
            personal_notes: c.personal_notes,
            categories: c.categories.unwrap_or_default(),
            modified_at: c.modified_at,
        }
    }
}

#[tauri::command]
pub async fn contact_detail(
    state: State<'_, AppState>,
    contact_id: String,
) -> CommandResult<ContactDetail> {
    let session = state.session().await?;
    db::get_contact(&state.db, session.account_id(), &contact_id)
        .await?
        .map(ContactDetail::from)
        .ok_or_else(|| CommandError::new(ErrorKind::NotFound, "Den Kontakt gibt es nicht mehr."))
}

/// Name, unter dem ein Kontakt in Liste und Details steht.
pub(super) fn contact_name(c: &Contact) -> Option<String> {
    let filled = |v: &Option<String>| {
        v.as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_owned)
    };
    let parts: Vec<&str> = [&c.given_name, &c.middle_name, &c.surname]
        .into_iter()
        .filter_map(|p| p.as_deref().map(str::trim).filter(|p| !p.is_empty()))
        .collect();
    filled(&c.display_name)
        .or_else(|| (!parts.is_empty()).then(|| parts.join(" ")))
        .or_else(|| filled(&c.file_as))
        .or_else(|| filled(&c.company_name))
        .or_else(|| first_address(c))
}

fn first_address(c: &Contact) -> Option<String> {
    c.email_addresses
        .iter()
        .flatten()
        .filter_map(|r| r.address.as_deref().map(str::trim))
        .find(|a| !a.is_empty())
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn address(a: &str) -> Recipient {
        Recipient {
            name: None,
            address: Some(a.into()),
        }
    }

    #[test]
    fn name_falls_back_from_display_name_to_address() {
        let mut c = Contact {
            display_name: Some("  ".into()),
            given_name: Some("Renée".into()),
            surname: Some("Müller".into()),
            file_as: Some("Müller, Renée".into()),
            company_name: Some("Praxis am Ring".into()),
            email_addresses: Some(vec![address(" "), address("r@example.de")]),
            ..Contact::default()
        };
        assert_eq!(contact_name(&c).as_deref(), Some("Renée Müller"));
        c.given_name = None;
        assert_eq!(contact_name(&c).as_deref(), Some("Müller"));
        c.surname = None;
        assert_eq!(contact_name(&c).as_deref(), Some("Müller, Renée"));
        c.file_as = None;
        assert_eq!(contact_name(&c).as_deref(), Some("Praxis am Ring"));
        c.company_name = None;
        assert_eq!(contact_name(&c).as_deref(), Some("r@example.de"));
        c.email_addresses = None;
        assert_eq!(contact_name(&c), None);
        c.display_name = Some("Dr. Renée Müller".into());
        assert_eq!(contact_name(&c).as_deref(), Some("Dr. Renée Müller"));
    }

    #[test]
    fn detail_drops_addresses_without_text() {
        let detail = ContactDetail::from(Contact {
            id: "ct-1".into(),
            email_addresses: Some(vec![address(""), address("a@example.org")]),
            ..Contact::default()
        });
        assert_eq!(detail.email_addresses, vec![address("a@example.org")]);
        assert!(detail.business_phones.is_empty());
    }
}
