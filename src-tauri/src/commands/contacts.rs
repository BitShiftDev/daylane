//! Kontakte: Abgleich im Hintergrund und auf Wunsch, Ordner, Liste, Suche
//! und Details für die Oberfläche, dazu Anlegen, Ändern und Löschen über die
//! allgemeine Outbox (`pending_op`).

use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};

use super::accounts::{AccountState, emit_for};
use super::calendar::spawn_pending_changes;
use super::mail_actions::not_discarded;
use super::{AppState, CommandError, CommandResult, ErrorKind};
use crate::auth;
use crate::db;
use crate::graph::ProviderError;
use crate::model::{Contact, ContactFields, PendingChange, PostalAddress, Recipient};
use crate::sync::outbox::is_plausible_address;
use crate::sync::{self, SyncError, contact_ops};

/// So viele Treffer liefert eine Suche in den Kontakten höchstens.
const CONTACT_SEARCH_LIMIT: i64 = 500;

/// Kontakte ändern sich selten; sie werden im Hintergrund höchstens so oft
/// abgeglichen.
pub const CONTACTS_INTERVAL: Duration = Duration::from_secs(15 * 60);

/// Ereignis nach jedem Kontaktabgleich im Hintergrund, mit `ContactsSyncSummary`.
pub const CONTACTS_SYNCED_EVENT: &str = "contacts-synced";
/// Ereignis nach einem fehlgeschlagenen Kontaktabgleich im Hintergrund, mit `CommandError`.
pub const CONTACTS_SYNC_FAILED_EVENT: &str = "contacts-sync-failed";
/// Ereignis, wenn sich eigene Änderungen an Kontakten verändert haben
/// (angenommen, verschoben, abgelehnt), mit `ContactChangesSummary`.
pub const CONTACT_CHANGES_EVENT: &str = "contact-changes";

/// So viele Mailadressen und Telefonnummern je Art nimmt Exchange an.
const MAX_EMAIL_ADDRESSES: usize = 3;
const MAX_PHONES: usize = 2;

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContactsSyncSummary {
    folders_changed: usize,
    contacts_changed: usize,
}

impl AccountState {
    /// Gleicht Kontaktordner und Kontakte ab, wenn `force` gesetzt oder es
    /// fällig ist. `None`, wenn nichts zu tun war.
    pub(super) async fn sync_contacts_now(
        &self,
        force: bool,
    ) -> CommandResult<Option<ContactsSyncSummary>> {
        self.sign_out_signal
            .run(self.sync_contacts_locked(force))
            .await
    }

    async fn sync_contacts_locked(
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
        let account_id = self.id();
        let graph = self.graph()?;

        let folders_report = sync::sync_contact_folders(&self.db, &graph, account_id).await?;
        let mut contacts_changed = 0;
        for folder in db::list_contact_folders(&self.db, account_id).await? {
            match sync::sync_contacts(&self.db, &graph, account_id, &folder).await {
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
pub(super) async fn sync_contacts_if_due(app: &AppHandle, account: &AccountState) {
    match account.sync_contacts_now(false).await {
        Ok(Some(summary)) => emit_for(app, account, CONTACTS_SYNCED_EVENT, summary),
        Ok(None) => {}
        Err(e) if e.kind == ErrorKind::SignedOut => {}
        Err(e) => emit_for(app, account, CONTACTS_SYNC_FAILED_EVENT, e),
    }
}

/// Gleicht Kontaktordner und Kontakte sofort ab, etwa beim Öffnen der
/// Kontakte oder über „Abgleichen“.
#[tauri::command]
pub async fn sync_contacts(
    state: State<'_, AppState>,
    account_id: String,
) -> CommandResult<ContactsSyncSummary> {
    let account = state.account(&account_id)?;
    Ok(account.sync_contacts_now(true).await?.unwrap_or_default())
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
    account_id: String,
) -> CommandResult<Vec<ContactFolderSummary>> {
    let account = state.account(&account_id)?;
    let account_id = account.id();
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
    account_id: String,
    folder_id: Option<String>,
    query: Option<String>,
) -> CommandResult<Vec<ContactSummary>> {
    let account = state.account(&account_id)?;
    let account_id = account.id();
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
    /// Anzeigename, wie er beim Anbieter steht; `name` ist der beste Ersatz.
    display_name: Option<String>,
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
    /// Eine eigene Änderung wartet noch auf den Anbieter.
    is_pending: bool,
}

impl From<Contact> for ContactDetail {
    fn from(c: Contact) -> Self {
        Self {
            name: contact_name(&c),
            display_name: c.display_name.clone(),
            is_pending: false,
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
    account_id: String,
    contact_id: String,
) -> CommandResult<ContactDetail> {
    let account = state.account(&account_id)?;
    let account_id = account.id();
    let mut detail = ContactDetail::from(stored_contact(&state, account_id, &contact_id).await?);
    let mut conn = state.db.acquire().await?;
    detail.is_pending = db::has_pending_op(&mut conn, account_id, &contact_id).await?;
    Ok(detail)
}

async fn stored_contact(
    state: &AppState,
    account_id: &str,
    contact_id: &str,
) -> CommandResult<Contact> {
    db::get_contact(&state.db, account_id, contact_id)
        .await?
        .ok_or_else(|| CommandError::new(ErrorKind::NotFound, "Den Kontakt gibt es nicht mehr."))
}

// ---------- Anlegen, Ändern, Löschen ----------

/// Werte aus dem Kontaktformular. Leere Felder heißen „kein Wert“; was das
/// Formular nicht kennt (Spitzname, Kategorien usw.), bleibt unverändert.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ContactInput {
    /// Nur beim Anlegen: Zielordner; ohne der Standardordner.
    folder_id: Option<String>,
    /// Leer: aus Vor-, zweitem und Nachnamen, sonst Firma oder Mailadresse.
    display_name: String,
    title: String,
    given_name: String,
    middle_name: String,
    surname: String,
    email_addresses: Vec<String>,
    mobile_phone: String,
    business_phones: Vec<String>,
    home_phones: Vec<String>,
    company_name: String,
    department: String,
    job_title: String,
    business_home_page: String,
    business_address: PostalAddress,
    home_address: PostalAddress,
    /// `YYYY-MM-DD` oder leer.
    birthday: String,
    personal_notes: String,
}

fn invalid(message: impl Into<String>) -> CommandError {
    CommandError::new(ErrorKind::Invalid, message)
}

/// Nicht leere Einträge einer Liste, ohne Leerraum am Rand.
fn filled(list: &[String]) -> Vec<String> {
    list.iter()
        .map(|v| v.trim())
        .filter(|v| !v.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Anschrift ohne Leerraum am Rand; leere Teile fehlen.
fn tidy_address(a: &PostalAddress) -> PostalAddress {
    let part = |v: &Option<String>| {
        v.as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_owned)
    };
    PostalAddress {
        street: part(&a.street),
        postal_code: part(&a.postal_code),
        city: part(&a.city),
        state: part(&a.state),
        country_or_region: part(&a.country_or_region),
    }
}

impl ContactInput {
    fn validate(&self) -> CommandResult<()> {
        let emails = filled(&self.email_addresses);
        if let Some(bad) = emails.iter().find(|a| !is_plausible_address(Some(a))) {
            return Err(invalid(format!("„{bad}“ ist keine gültige Mailadresse.")));
        }
        if emails.len() > MAX_EMAIL_ADDRESSES {
            return Err(invalid("Ein Kontakt hat höchstens drei Mailadressen."));
        }
        if filled(&self.business_phones).len() > MAX_PHONES
            || filled(&self.home_phones).len() > MAX_PHONES
        {
            return Err(invalid(
                "Je Art gibt es höchstens zwei Telefonnummern (geschäftlich, privat).",
            ));
        }
        let birthday = self.birthday.trim();
        if !birthday.is_empty() && crate::civil::parse_date(birthday).is_none() {
            return Err(invalid("Der Geburtstag ist kein gültiges Datum."));
        }
        if self.display_name().is_empty() {
            return Err(invalid(
                "Der Kontakt braucht einen Namen, eine Firma oder eine Mailadresse.",
            ));
        }
        Ok(())
    }

    /// Anzeigename: eingegeben, sonst aus den Namensteilen, der Firma oder
    /// der ersten Mailadresse.
    fn display_name(&self) -> String {
        let given = self.display_name.trim();
        if !given.is_empty() {
            return given.to_owned();
        }
        let parts: Vec<&str> = [&self.given_name, &self.middle_name, &self.surname]
            .into_iter()
            .map(|p| p.trim())
            .filter(|p| !p.is_empty())
            .collect();
        if !parts.is_empty() {
            return parts.join(" ");
        }
        let company = self.company_name.trim();
        if !company.is_empty() {
            return company.to_owned();
        }
        filled(&self.email_addresses)
            .into_iter()
            .next()
            .unwrap_or_default()
    }

    /// Mailadressen mit Namen. Eine schon gespeicherte Adresse behält ihren
    /// Namen, außer er war der alte Anzeigename und der ändert sich.
    fn emails(&self, stored: Option<&Contact>) -> Vec<Recipient> {
        let display = self.display_name();
        let old_display = stored.and_then(|c| c.display_name.clone());
        let renamed = old_display.as_deref() != Some(display.as_str());
        let mut seen = Vec::<String>::new();
        let mut list = Vec::new();
        for address in filled(&self.email_addresses) {
            let key = address.to_lowercase();
            if seen.contains(&key) {
                continue;
            }
            seen.push(key.clone());
            let before = stored
                .and_then(|c| c.email_addresses.as_ref())
                .and_then(|l| {
                    l.iter().find(|r| {
                        r.address.as_deref().map(|a| a.trim().to_lowercase()) == Some(key.clone())
                    })
                });
            let name = match before {
                Some(r) if !renamed || (r.name.is_some() && r.name != old_display) => {
                    r.name.clone()
                }
                _ => Some(display.clone()),
            };
            list.push(Recipient {
                name,
                address: Some(address),
            });
        }
        list
    }

    /// Felder für einen neuen Kontakt; leere fehlen.
    fn create_fields(&self) -> ContactFields {
        let text = |v: &str| Some(v.trim().to_owned()).filter(|v| !v.is_empty());
        let list = |l: &[String]| Some(filled(l)).filter(|l| !l.is_empty());
        let address = |a: &PostalAddress| Some(tidy_address(a)).filter(|a| !a.is_empty());
        let emails = self.emails(None);
        ContactFields {
            display_name: Some(self.display_name()),
            given_name: text(&self.given_name),
            middle_name: text(&self.middle_name),
            surname: text(&self.surname),
            title: text(&self.title),
            email_addresses: (!emails.is_empty()).then_some(emails),
            business_phones: list(&self.business_phones),
            home_phones: list(&self.home_phones),
            mobile_phone: text(&self.mobile_phone),
            company_name: text(&self.company_name),
            department: text(&self.department),
            job_title: text(&self.job_title),
            business_home_page: text(&self.business_home_page),
            business_address: address(&self.business_address),
            home_address: address(&self.home_address),
            birthday: text(&self.birthday),
            personal_notes: text(&self.personal_notes),
        }
    }

    /// Was sich gegenüber dem gespeicherten Kontakt ändert.
    fn changes(&self, stored: &Contact) -> ContactFields {
        let mut f = ContactFields::default();
        let changed = |new: &str, old: &Option<String>| {
            let new = new.trim();
            (new != old.as_deref().unwrap_or_default().trim()).then(|| new.to_owned())
        };
        f.display_name = changed(&self.display_name(), &stored.display_name);
        f.given_name = changed(&self.given_name, &stored.given_name);
        f.middle_name = changed(&self.middle_name, &stored.middle_name);
        f.surname = changed(&self.surname, &stored.surname);
        f.title = changed(&self.title, &stored.title);
        f.mobile_phone = changed(&self.mobile_phone, &stored.mobile_phone);
        f.company_name = changed(&self.company_name, &stored.company_name);
        f.department = changed(&self.department, &stored.department);
        f.job_title = changed(&self.job_title, &stored.job_title);
        f.business_home_page = changed(&self.business_home_page, &stored.business_home_page);
        f.birthday = changed(&self.birthday, &stored.birthday);
        f.personal_notes = changed(&self.personal_notes, &stored.personal_notes);

        let tidy_recipients = |l: &[Recipient]| -> Vec<Recipient> {
            l.iter()
                .filter_map(|r| {
                    let address = r.address.as_deref()?.trim();
                    (!address.is_empty()).then(|| Recipient {
                        name: r.name.clone(),
                        address: Some(address.to_owned()),
                    })
                })
                .collect()
        };
        let emails = self.emails(Some(stored));
        if emails != tidy_recipients(stored.email_addresses.as_deref().unwrap_or_default()) {
            f.email_addresses = Some(emails);
        }
        let list = |new: &[String], old: &Option<Vec<String>>| {
            let new = filled(new);
            (new != filled(old.as_deref().unwrap_or_default())).then_some(new)
        };
        f.business_phones = list(&self.business_phones, &stored.business_phones);
        f.home_phones = list(&self.home_phones, &stored.home_phones);
        let address = |new: &PostalAddress, old: &Option<PostalAddress>| {
            let new = tidy_address(new);
            let old = old.as_ref().map(tidy_address).unwrap_or_default();
            (new != old).then_some(new)
        };
        f.business_address = address(&self.business_address, &stored.business_address);
        f.home_address = address(&self.home_address, &stored.home_address);
        f
    }
}

/// Legt einen Kontakt an, im gewählten Ordner oder im Standardordner. Er
/// steht sofort in der Liste; gibt seine lokale ID zurück.
#[tauri::command]
pub async fn create_contact(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
    contact: ContactInput,
) -> CommandResult<String> {
    contact.validate()?;
    let account = state.account(&account_id)?;
    let account_id = account.id();
    let folders = db::list_contact_folders(&state.db, account_id).await?;
    let folder = match &contact.folder_id {
        Some(id) => Some(folders.iter().find(|f| &f.id == id).ok_or_else(|| {
            CommandError::new(ErrorKind::NotFound, "Den Ordner gibt es nicht mehr.")
        })?),
        None => folders.iter().find(|f| f.is_default),
    };
    // Der Standardordner geht über `/me/contacts`, auch wenn seine ID
    // (noch) nicht bekannt ist.
    let remote_folder = folder.filter(|f| !f.is_default).map(|f| f.id.as_str());
    let local_folder = folder.map(|f| f.id.as_str()).unwrap_or_default();
    let id = contact_ops::queue_create(
        &state.db,
        account_id,
        &auth::pkce::random_token(),
        remote_folder,
        local_folder,
        contact.create_fields(),
        &contact.display_name(),
    )
    .await?;
    spawn_pending_changes(app, account);
    Ok(id)
}

/// Ändert einen Kontakt; nur geänderte Felder gehen an den Anbieter.
#[tauri::command]
pub async fn update_contact(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
    contact_id: String,
    contact: ContactInput,
) -> CommandResult<()> {
    contact.validate()?;
    let account = state.account(&account_id)?;
    let account_id = account.id();
    let stored = stored_contact(&state, account_id, &contact_id).await?;
    let fields = contact.changes(&stored);
    if fields.is_empty() {
        return Ok(());
    }
    contact_ops::queue_update(
        &state.db,
        account_id,
        &auth::pkce::random_token(),
        &stored,
        fields,
        &contact.display_name(),
    )
    .await?;
    spawn_pending_changes(app, account);
    Ok(())
}

/// Löscht einen Kontakt; beim Anbieter landet er in „Gelöschte Elemente“.
#[tauri::command]
pub async fn delete_contact(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
    contact_id: String,
) -> CommandResult<()> {
    let account = state.account(&account_id)?;
    let account_id = account.id();
    let stored = stored_contact(&state, account_id, &contact_id).await?;
    contact_ops::queue_delete(
        &state.db,
        account_id,
        &auth::pkce::random_token(),
        &stored,
        &contact_name(&stored).unwrap_or_default(),
    )
    .await?;
    spawn_pending_changes(app, account);
    Ok(())
}

/// Neuer Kontakt, den der Anbieter angelegt hat: lokale und neue ID.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatedContact {
    local_id: String,
    id: String,
}

/// Inhalt von `CONTACT_CHANGES_EVENT`.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContactChangesSummary {
    pub(super) created: Vec<CreatedContact>,
}

impl ContactChangesSummary {
    pub(super) fn new(created: &[(String, String)]) -> Self {
        Self {
            created: created
                .iter()
                .map(|(local_id, id)| CreatedContact {
                    local_id: local_id.clone(),
                    id: id.clone(),
                })
                .collect(),
        }
    }
}

#[derive(Debug, Serialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ContactChangeStatus {
    /// Wartet auf den nächsten Versuch.
    Queued,
    /// Vom Anbieter abgelehnt; wartet auf „Erneut versuchen“ oder „Verwerfen“.
    Failed,
}

/// Eine eigene Änderung an einem Kontakt, die noch nicht beim Anbieter ist.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContactChange {
    id: String,
    contact_id: String,
    /// `create`, `update` oder `delete`.
    kind: &'static str,
    name: String,
    status: ContactChangeStatus,
    attempts: i64,
    last_error: Option<String>,
    created_at: String,
    next_attempt_at: String,
}

/// Eigene Änderungen an Kontakten, die noch nicht beim Anbieter angekommen
/// sind, älteste zuerst.
#[tauri::command]
pub async fn contact_changes(
    state: State<'_, AppState>,
    account_id: String,
) -> CommandResult<Vec<ContactChange>> {
    let account = state.account(&account_id)?;
    let ops = db::list_pending_ops(&state.db, account.id()).await?;
    Ok(ops
        .into_iter()
        .filter_map(|op| {
            let PendingChange::Contact(contact_op) = &op.op else {
                return None;
            };
            Some(ContactChange {
                kind: contact_op.kind(),
                id: op.id,
                contact_id: op.target_id,
                name: op.label,
                status: match op.status {
                    db::PendingStatus::Queued => ContactChangeStatus::Queued,
                    db::PendingStatus::Failed => ContactChangeStatus::Failed,
                },
                attempts: op.attempts,
                last_error: op.last_error,
                created_at: op.created_at,
                next_attempt_at: op.next_attempt_at,
            })
        })
        .collect())
}

/// Versucht eine wartende oder abgelehnte Änderung an einem Kontakt sofort erneut.
#[tauri::command]
pub async fn retry_contact_change(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
    id: String,
) -> CommandResult<()> {
    let account = state.account(&account_id)?;
    if !db::requeue_op(&state.db, account.id(), &id).await? {
        return Err(CommandError::new(
            ErrorKind::NotFound,
            "Die Änderung wartet nicht mehr.",
        ));
    }
    spawn_pending_changes(app, account);
    Ok(())
}

/// Verwirft eine Änderung an einem Kontakt. Der Kontakt wird beim Anbieter
/// neu geholt, damit lokal wieder sein Stand gilt; offline schlägt das mit
/// `network` fehl, und die Änderung bleibt stehen.
#[tauri::command]
pub async fn discard_contact_change(
    state: State<'_, AppState>,
    account_id: String,
    id: String,
) -> CommandResult<()> {
    let account = state.account(&account_id)?;
    let discard = async {
        let _pending = account.pending_lock.lock().await;
        contact_ops::discard(&state.db, &account.graph()?, account.id(), &id)
            .await
            .map_err(not_discarded)
    };
    account.sign_out_signal.run(discard).await?;
    Ok(())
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

    fn input() -> ContactInput {
        ContactInput {
            given_name: " Anna ".into(),
            surname: "Berger".into(),
            email_addresses: vec!["anna@example.org".into(), " ".into()],
            mobile_phone: "0171 1111".into(),
            ..ContactInput::default()
        }
    }

    fn stored() -> Contact {
        Contact {
            id: "ct-anna".into(),
            folder_id: "cf-default".into(),
            display_name: Some("Anna Berger".into()),
            given_name: Some("Anna".into()),
            surname: Some("Berger".into()),
            email_addresses: Some(vec![Recipient {
                name: Some("Anna Berger".into()),
                address: Some("anna@example.org".into()),
            }]),
            mobile_phone: Some("0171 1111".into()),
            nick_name: Some("Anni".into()),
            ..Contact::default()
        }
    }

    #[test]
    fn validates_addresses_counts_birthday_and_name() {
        assert!(input().validate().is_ok());
        let cases = [
            ContactInput {
                email_addresses: vec!["kein-at".into()],
                ..input()
            },
            ContactInput {
                email_addresses: vec![
                    "a@x.de".into(),
                    "b@x.de".into(),
                    "c@x.de".into(),
                    "d@x.de".into(),
                ],
                ..input()
            },
            ContactInput {
                home_phones: vec!["1".into(), "2".into(), "3".into()],
                ..input()
            },
            ContactInput {
                birthday: "1990-02-30".into(),
                ..input()
            },
            ContactInput::default(),
        ];
        for bad in cases {
            let err = bad.validate().unwrap_err();
            assert_eq!(err.kind, ErrorKind::Invalid, "{bad:?}");
        }
        let company_only = ContactInput {
            company_name: "Praxis am Ring".into(),
            ..ContactInput::default()
        };
        assert_eq!(company_only.display_name(), "Praxis am Ring");
    }

    #[test]
    fn new_contact_gets_a_display_name_and_only_filled_fields() {
        let fields = input().create_fields();
        assert_eq!(fields.display_name.as_deref(), Some("Anna Berger"));
        assert_eq!(fields.given_name.as_deref(), Some("Anna"));
        assert_eq!(fields.company_name, None);
        assert_eq!(fields.business_address, None);
        assert_eq!(
            fields.email_addresses,
            Some(vec![Recipient {
                name: Some("Anna Berger".into()),
                address: Some("anna@example.org".into()),
            }])
        );
    }

    #[test]
    fn unchanged_form_changes_nothing() {
        assert!(input().changes(&stored()).is_empty());
    }

    #[test]
    fn changes_contain_only_what_differs_and_clear_with_empty_values() {
        let changed = ContactInput {
            mobile_phone: String::new(),
            job_title: "Architektin".into(),
            home_address: PostalAddress {
                city: Some(" Köln ".into()),
                ..PostalAddress::default()
            },
            ..input()
        };
        let fields = changed.changes(&stored());
        assert_eq!(
            fields,
            ContactFields {
                mobile_phone: Some(String::new()),
                job_title: Some("Architektin".into()),
                home_address: Some(PostalAddress {
                    city: Some("Köln".into()),
                    ..PostalAddress::default()
                }),
                ..ContactFields::default()
            }
        );
        let mut with_address = stored();
        with_address.home_address = Some(PostalAddress {
            city: Some("Köln".into()),
            ..PostalAddress::default()
        });
        let cleared = input().changes(&with_address);
        assert_eq!(cleared.home_address, Some(PostalAddress::default()));
    }

    #[test]
    fn renaming_carries_the_name_of_addresses_along() {
        let mut stored = stored();
        stored.email_addresses.as_mut().unwrap().push(Recipient {
            name: Some("Büro Berger".into()),
            address: Some("buero@example.org".into()),
        });
        let renamed = ContactInput {
            surname: "Schmidt".into(),
            email_addresses: vec![
                "ANNA@example.org".into(),
                "buero@example.org".into(),
                "neu@example.org".into(),
            ],
            ..input()
        };
        let fields = renamed.changes(&stored);
        assert_eq!(fields.display_name.as_deref(), Some("Anna Schmidt"));
        assert_eq!(fields.surname.as_deref(), Some("Schmidt"));
        let names: Vec<_> = fields
            .email_addresses
            .unwrap()
            .into_iter()
            .map(|r| r.name.unwrap_or_default())
            .collect();
        assert_eq!(names, ["Anna Schmidt", "Büro Berger", "Anna Schmidt"]);
    }
}
