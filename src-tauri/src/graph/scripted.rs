//! Provider für Tests: spielt vorgegebene Graph-Antworten der Reihe nach ab
//! und merkt sich, mit welchem Cursor jeweils gefragt wurde.
//!
//! Für die Outbox führt er ein kleines Postfach mit Entwürfen und gesendeten
//! Mails (`mailbox`). Mit `fault` lassen sich einzelne Aufrufe scheitern
//! lassen, auch so, dass der Anbieter die Änderung ausführt, die Antwort aber
//! verloren geht.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::future::{Future, ready};
use std::sync::Mutex;
use std::sync::atomic::Ordering;

use super::drafts::{self, DraftCalls};
use super::json;
use crate::model::{
    AttachmentKind, BodyType, Calendar, Change, ComposeKind, Contact, ContactFields, ContactFolder,
    DraftContent, Event, EventBody, EventFields, EventResponse, FileInfo, MailFolder, Message,
    MessageBody, MessageFlags, Page, Recipient, Recurrence, RemoteAttachment, RemoteDraft,
    RemoteDraftContent, Schedule, TimeWindow, UploadProgress, ZonedTime,
};
use crate::provider::{
    CalendarProvider, ContactsProvider, DeliveryError, Halt, MailProvider, OutgoingMail, Provider,
    ProviderError, SearchHits,
};

pub enum Step {
    /// Graph-JSON einer Delta-Seite.
    Page(&'static str),
    Fail(ProviderError),
}

/// Störung eines Outbox-Aufrufs.
pub enum Fault {
    /// Der Aufruf scheitert, beim Anbieter ändert sich nichts.
    Fail(ProviderError),
    /// Der Anbieter führt den Aufruf aus, die Antwort geht aber verloren.
    LoseResponse,
}

/// Eine Mail im nachgebauten Postfach.
#[derive(Debug, Clone)]
pub struct RemoteMail {
    pub kind: ComposeKind,
    pub source_id: Option<String>,
    pub marker: Option<String>,
    pub content: Option<DraftContent>,
    pub body_html: String,
    pub is_draft: bool,
    /// Anhänge als (ID, Name, Inhalt).
    pub attachments: Vec<(String, String, Vec<u8>)>,
    /// Content-IDs eingebetteter Bilder, je ID des Anhangs.
    pub content_ids: HashMap<String, String>,
}

impl RemoteMail {
    pub fn attachment_names(&self) -> Vec<&str> {
        self.attachments
            .iter()
            .map(|(_, n, _)| n.as_str())
            .collect()
    }
}

/// Einwahl, die der nachgebaute Anbieter in den Text einer Besprechung schreibt.
pub const TEAMS_BLOCK: &str = "<div>________________________________</div>\
    <div class=\"me-email-text\"><a href=\"https://teams.microsoft.com/l/meetup-join/1\">Beitreten</a></div>\
    <div>________________________________</div>";

/// Ein Termin im nachgebauten Kalender.
#[derive(Debug, Clone, Default)]
pub struct RemoteEvent {
    pub calendar_id: String,
    pub fields: EventFields,
    pub recurrence: Option<Recurrence>,
    pub transaction_id: Option<String>,
    /// Antworten auf die Einladung als (Antwort, Kommentar, gesendet).
    pub responses: Vec<(EventResponse, Option<String>, bool)>,
}

impl RemoteEvent {
    /// Wie Exchange: Eine neue Teams-Besprechung bekommt ihre Einwahl in den
    /// Text; ein neuer Text ohne sie macht die Besprechung wieder zunichte.
    fn settle_meeting(&mut self, before: Option<&str>) {
        if self.fields.is_online_meeting != Some(true) {
            return;
        }
        let had_block = before.is_some_and(|b| b.contains(TEAMS_BLOCK));
        let body = self.fields.body_html.get_or_insert_default();
        if !had_block {
            body.push_str(TEAMS_BLOCK);
        } else if !body.contains(TEAMS_BLOCK) {
            self.fields.is_online_meeting = Some(false);
        }
    }

    /// Der Termin, wie Graph ihn zurückgibt. Zeiten nur, wenn sie in UTC
    /// gesetzt wurden; die Tests rechnen nicht mit Zeitzonen.
    fn as_event(&self, id: &str) -> Event {
        let utc = |t: &Option<ZonedTime>| {
            t.as_ref()
                .filter(|t| t.time_zone == "UTC")
                .map(|t| format!("{}Z", t.date_time))
        };
        Event {
            id: id.to_owned(),
            calendar_id: self.calendar_id.clone(),
            event_type: Some(
                if self.recurrence.is_some() {
                    "seriesMaster"
                } else {
                    "singleInstance"
                }
                .into(),
            ),
            subject: self.fields.subject.clone(),
            start: utc(&self.fields.start),
            end: utc(&self.fields.end),
            is_all_day: self.fields.is_all_day,
            location: self.fields.location.clone(),
            attendees: self.fields.attendees.clone(),
            show_as: self.fields.show_as.clone(),
            is_online_meeting: self.fields.is_online_meeting,
            is_organizer: Some(true),
            response_status: Some(
                self.responses
                    .last()
                    .map_or("organizer", |(r, _, _)| r.status())
                    .into(),
            ),
            ..Event::default()
        }
    }
}

/// Ein Kontakt im nachgebauten Kontaktbestand.
#[derive(Debug, Clone, Default)]
pub struct RemoteContact {
    pub folder_id: String,
    pub fields: ContactFields,
    pub marker: Option<String>,
}

impl RemoteContact {
    fn as_contact(&self, id: &str) -> Contact {
        self.fields.to_contact(id, &self.folder_id)
    }
}

/// Ein laufender Upload in Teilen.
struct Upload {
    draft_id: String,
    name: String,
    content_id: Option<String>,
    size: u64,
    received: Vec<u8>,
}

/// Text, mit dem der Anbieter Antworten und Weiterleitungen anlegt.
pub fn server_quote(source_id: &str) -> String {
    format!("<html><body><hr><p>Zitat von {source_id}</p></body></html>")
}

#[derive(Default)]
pub struct ScriptedProvider {
    pub mailbox: Mutex<BTreeMap<String, RemoteMail>>,
    faults: Mutex<HashMap<String, VecDeque<Fault>>>,
    folders: Mutex<VecDeque<Step>>,
    messages: Mutex<HashMap<String, VecDeque<Step>>>,
    /// Texte je Mail; eine Mail ohne Eintrag gibt es beim Anbieter nicht.
    bodies: Mutex<HashMap<String, VecDeque<Step>>>,
    /// Standardordner (`inbox` usw.) und ihre IDs; fehlende gibt es nicht.
    roles: Mutex<HashMap<String, String>>,
    /// Laufende Uploads je Adresse.
    uploads: Mutex<HashMap<String, Upload>>,
    /// Antworten auf Suchen, der Reihe nach.
    searches: Mutex<VecDeque<Result<Vec<Message>, ProviderError>>>,
    /// Antworten auf Abfragen der Kalenderliste (Graph-JSON), der Reihe nach.
    calendars: Mutex<VecDeque<Step>>,
    /// Seiten aus `calendarView/delta` bzw. `calendarView` je Kalender.
    events: Mutex<HashMap<String, VecDeque<Step>>>,
    views: Mutex<HashMap<String, VecDeque<Step>>>,
    /// Nachgebauter Kalender für eigene Änderungen an Terminen.
    pub remote_events: Mutex<BTreeMap<String, RemoteEvent>>,
    /// Zeitraum jeder Terminabfrage ohne Cursor, in Aufrufreihenfolge.
    pub windows: Mutex<Vec<TimeWindow>>,
    /// Nachgebautes Postfach für Mail-Aktionen (Markieren, Verschieben, Löschen).
    pub remote_messages: Mutex<BTreeMap<String, Message>>,
    /// Nachgebaute Mailordner für eigene Änderungen an Ordnern.
    pub remote_folders: Mutex<BTreeMap<String, MailFolder>>,
    /// Verschieben vergibt eine neue ID (`<ID>-moved`) wie Graph ohne
    /// unveränderliche IDs.
    pub moves_change_id: std::sync::atomic::AtomicBool,
    /// Ein Konto ohne Kalender und Kontakte.
    pub mail_only: std::sync::atomic::AtomicBool,
    /// Antworten auf Abfragen der Kontaktordner (Graph-JSON), der Reihe nach.
    contact_folders: Mutex<VecDeque<Step>>,
    /// ID des Standardordners für Kontakte; ohne fehlt er in der Liste.
    default_contact_folder: Mutex<Option<String>>,
    /// Seiten aus `contacts/delta` je Kontaktordner.
    contacts: Mutex<HashMap<String, VecDeque<Step>>>,
    /// Nachgebauter Kontaktbestand für eigene Änderungen an Kontakten.
    pub remote_contacts: Mutex<BTreeMap<String, RemoteContact>>,
    /// (Bestand, Cursor) jeder Anfrage in Aufrufreihenfolge.
    pub calls: Mutex<Vec<(String, Option<String>)>>,
}

impl ScriptedProvider {
    pub fn folders(&self, steps: impl IntoIterator<Item = Step>) -> &Self {
        self.folders.lock().unwrap().extend(steps);
        self
    }

    pub fn messages(&self, folder_id: &str, steps: impl IntoIterator<Item = Step>) -> &Self {
        self.messages
            .lock()
            .unwrap()
            .entry(folder_id.to_owned())
            .or_default()
            .extend(steps);
        self
    }

    /// Antworten auf Abfragen des Texts einer Mail, der Reihe nach.
    pub fn body(&self, message_id: &str, steps: impl IntoIterator<Item = Step>) -> &Self {
        self.bodies
            .lock()
            .unwrap()
            .entry(message_id.to_owned())
            .or_default()
            .extend(steps);
        self
    }

    pub fn calendars(&self, steps: impl IntoIterator<Item = Step>) -> &Self {
        self.calendars.lock().unwrap().extend(steps);
        self
    }

    /// Seiten des Delta-Abgleichs im Standardkalender `calendar_id`.
    pub fn events(&self, calendar_id: &str, steps: impl IntoIterator<Item = Step>) -> &Self {
        self.events
            .lock()
            .unwrap()
            .entry(calendar_id.to_owned())
            .or_default()
            .extend(steps);
        self
    }

    /// Seiten der vollständigen Abfrage eines weiteren Kalenders.
    pub fn view(&self, calendar_id: &str, steps: impl IntoIterator<Item = Step>) -> &Self {
        self.views
            .lock()
            .unwrap()
            .entry(calendar_id.to_owned())
            .or_default()
            .extend(steps);
        self
    }

    /// Antworten auf Abfragen der Kontaktordner; `default_id` ist der
    /// Standardordner, den Graph nicht mitnennt.
    pub fn contact_folders(
        &self,
        default_id: Option<&str>,
        steps: impl IntoIterator<Item = Step>,
    ) -> &Self {
        *self.default_contact_folder.lock().unwrap() = default_id.map(str::to_owned);
        self.contact_folders.lock().unwrap().extend(steps);
        self
    }

    /// Seiten des Delta-Abgleichs im Kontaktordner `folder_id`.
    pub fn contacts(&self, folder_id: &str, steps: impl IntoIterator<Item = Step>) -> &Self {
        self.contacts
            .lock()
            .unwrap()
            .entry(folder_id.to_owned())
            .or_default()
            .extend(steps);
        self
    }

    pub fn role(&self, name: &str, folder_id: &str) -> &Self {
        self.roles
            .lock()
            .unwrap()
            .insert(name.to_owned(), folder_id.to_owned());
        self
    }

    /// Antwort auf die nächste Suche.
    pub fn search(&self, result: Result<Vec<Message>, ProviderError>) -> &Self {
        self.searches.lock().unwrap().push_back(result);
        self
    }

    /// Legt eine Mail ins Postfach, etwa einen in Outlook angefangenen Entwurf.
    pub fn put(&self, id: &str, mail: RemoteMail) -> &Self {
        self.mailbox.lock().unwrap().insert(id.to_owned(), mail);
        self
    }

    /// Stört den nächsten Aufruf von `operation` (`create_draft`,
    /// `find_by_marker`, `update_draft`, `send_draft`, `draft_body`,
    /// `add_attachment`, `create_upload_session`, `upload_chunk`,
    /// `delete_attachment`, `list_attachments`).
    pub fn fault(&self, operation: &str, fault: Fault) -> &Self {
        self.faults
            .lock()
            .unwrap()
            .entry(operation.to_owned())
            .or_default()
            .push_back(fault);
        self
    }

    /// Legt einen Termin in den nachgebauten Kalender.
    pub fn put_event(&self, id: &str, event: RemoteEvent) -> &Self {
        self.remote_events
            .lock()
            .unwrap()
            .insert(id.to_owned(), event);
        self
    }

    pub fn remote_event(&self, id: &str) -> Option<RemoteEvent> {
        self.remote_events.lock().unwrap().get(id).cloned()
    }

    /// Legt einen Kontakt in den nachgebauten Kontaktbestand.
    pub fn put_contact(&self, id: &str, contact: RemoteContact) -> &Self {
        self.remote_contacts
            .lock()
            .unwrap()
            .insert(id.to_owned(), contact);
        self
    }

    pub fn remote_contact(&self, id: &str) -> Option<RemoteContact> {
        self.remote_contacts.lock().unwrap().get(id).cloned()
    }

    /// Wie `outbox_call`, für den nachgebauten Kontaktbestand.
    fn contact_call<T>(
        &self,
        operation: &str,
        apply: impl FnOnce(&mut BTreeMap<String, RemoteContact>) -> T,
    ) -> Result<T, ProviderError> {
        self.record(operation.to_owned(), None);
        let fault = self
            .faults
            .lock()
            .unwrap()
            .get_mut(operation)
            .and_then(VecDeque::pop_front);
        match fault {
            Some(Fault::Fail(e)) => Err(e),
            Some(Fault::LoseResponse) => {
                apply(&mut self.remote_contacts.lock().unwrap());
                Err(ProviderError::Network("Verbindung abgebrochen".into()))
            }
            None => Ok(apply(&mut self.remote_contacts.lock().unwrap())),
        }
    }

    /// Legt eine Mail in das nachgebaute Postfach für Mail-Aktionen.
    pub fn put_message(&self, message: Message) -> &Self {
        self.remote_messages
            .lock()
            .unwrap()
            .insert(message.id.clone(), message);
        self
    }

    pub fn remote_message(&self, id: &str) -> Option<Message> {
        self.remote_messages.lock().unwrap().get(id).cloned()
    }

    /// Wie `outbox_call`, für das Postfach der Mail-Aktionen.
    fn message_call<T>(
        &self,
        operation: &str,
        apply: impl FnOnce(&mut BTreeMap<String, Message>) -> T,
    ) -> Result<T, ProviderError> {
        self.record(operation.to_owned(), None);
        let fault = self
            .faults
            .lock()
            .unwrap()
            .get_mut(operation)
            .and_then(VecDeque::pop_front);
        match fault {
            Some(Fault::Fail(e)) => Err(e),
            Some(Fault::LoseResponse) => {
                apply(&mut self.remote_messages.lock().unwrap());
                Err(ProviderError::Network("Verbindung abgebrochen".into()))
            }
            None => Ok(apply(&mut self.remote_messages.lock().unwrap())),
        }
    }

    /// Legt einen Ordner in das nachgebaute Postfach.
    pub fn put_folder(&self, folder: MailFolder) -> &Self {
        self.remote_folders
            .lock()
            .unwrap()
            .insert(folder.id.clone(), folder);
        self
    }

    /// Name und Elternordner eines Ordners beim Anbieter.
    pub fn remote_folder(&self, id: &str) -> Option<(String, String)> {
        self.remote_folders.lock().unwrap().get(id).map(|f| {
            (
                f.display_name.clone().unwrap_or_default(),
                f.parent_id.clone().unwrap_or_default(),
            )
        })
    }

    /// Wie `outbox_call`, für die Ordner. Gleichnamige Geschwister lehnt es
    /// mit 409 ab, bevor sich etwas ändert.
    fn folder_call<T>(
        &self,
        operation: &str,
        apply: impl FnOnce(&mut BTreeMap<String, MailFolder>) -> Result<T, ProviderError>,
    ) -> Result<T, ProviderError> {
        self.record(operation.to_owned(), None);
        let fault = self
            .faults
            .lock()
            .unwrap()
            .get_mut(operation)
            .and_then(VecDeque::pop_front);
        let mut folders = self.remote_folders.lock().unwrap();
        match fault {
            Some(Fault::Fail(e)) => Err(e),
            Some(Fault::LoseResponse) => {
                apply(&mut folders)?;
                Err(ProviderError::Network("Verbindung abgebrochen".into()))
            }
            None => apply(&mut folders),
        }
    }

    /// Wie `outbox_call`, für den nachgebauten Kalender.
    fn event_call<T>(
        &self,
        operation: &str,
        apply: impl FnOnce(&mut BTreeMap<String, RemoteEvent>) -> T,
    ) -> Result<T, ProviderError> {
        self.record(operation.to_owned(), None);
        let fault = self
            .faults
            .lock()
            .unwrap()
            .get_mut(operation)
            .and_then(VecDeque::pop_front);
        match fault {
            Some(Fault::Fail(e)) => Err(e),
            Some(Fault::LoseResponse) => {
                apply(&mut self.remote_events.lock().unwrap());
                Err(ProviderError::Network("Verbindung abgebrochen".into()))
            }
            None => Ok(apply(&mut self.remote_events.lock().unwrap())),
        }
    }

    /// Verschickte Mails im Postfach.
    pub fn sent(&self) -> Vec<RemoteMail> {
        self.mailbox
            .lock()
            .unwrap()
            .values()
            .filter(|m| !m.is_draft)
            .cloned()
            .collect()
    }

    /// Entwürfe im Postfach.
    pub fn drafts(&self) -> Vec<RemoteMail> {
        self.mailbox
            .lock()
            .unwrap()
            .values()
            .filter(|m| m.is_draft)
            .cloned()
            .collect()
    }

    /// Wie oft `operation` aufgerufen wurde.
    pub fn count(&self, operation: &str) -> usize {
        self.calls
            .lock()
            .unwrap()
            .iter()
            .filter(|(r, _)| r == operation)
            .count()
    }

    /// Führt `apply` aus, sofern keine Störung vorgesehen ist.
    fn outbox_call<T>(
        &self,
        operation: &str,
        apply: impl FnOnce(&mut BTreeMap<String, RemoteMail>) -> T,
    ) -> Result<T, ProviderError> {
        self.record(operation.to_owned(), None);
        let fault = self
            .faults
            .lock()
            .unwrap()
            .get_mut(operation)
            .and_then(VecDeque::pop_front);
        match fault {
            Some(Fault::Fail(e)) => Err(e),
            Some(Fault::LoseResponse) => {
                apply(&mut self.mailbox.lock().unwrap());
                Err(ProviderError::Network("Verbindung abgebrochen".into()))
            }
            None => Ok(apply(&mut self.mailbox.lock().unwrap())),
        }
    }

    pub fn cursors(&self, resource: &str) -> Vec<Option<String>> {
        self.calls
            .lock()
            .unwrap()
            .iter()
            .filter(|(r, _)| r == resource)
            .map(|(_, c)| c.clone())
            .collect()
    }

    fn record(&self, resource: String, cursor: Option<&str>) {
        self.calls
            .lock()
            .unwrap()
            .push((resource, cursor.map(str::to_owned)));
    }
}

/// 409, wenn unter `parent_id` schon ein anderer Ordner so heißt.
fn check_folder_name(
    folders: &BTreeMap<String, MailFolder>,
    id: &str,
    parent_id: &str,
    name: &str,
) -> Result<(), ProviderError> {
    let taken = folders.values().any(|f| {
        f.id != id
            && f.parent_id.as_deref() == Some(parent_id)
            && f.display_name.as_deref().unwrap_or_default().to_lowercase() == name.to_lowercase()
    });
    if taken {
        return Err(ProviderError::Conflict(
            "A folder with the specified name already exists.".into(),
        ));
    }
    Ok(())
}

impl Provider for ScriptedProvider {
    type Calendar = Self;
    type Contacts = Self;

    fn calendar(&self) -> Option<&Self> {
        (!self.mail_only.load(Ordering::Relaxed)).then_some(self)
    }

    fn contacts(&self) -> Option<&Self> {
        (!self.mail_only.load(Ordering::Relaxed)).then_some(self)
    }
}

impl MailProvider for ScriptedProvider {
    fn check_access(&self) -> impl Future<Output = Result<(), ProviderError>> + Send {
        ready(Ok(()))
    }

    fn mail_folders_delta(
        &self,
        cursor: Option<&str>,
    ) -> impl Future<Output = Result<Page<MailFolder>, ProviderError>> + Send {
        self.record("mail_folders".into(), cursor);
        let step = self
            .folders
            .lock()
            .unwrap()
            .pop_front()
            .expect("keine Ordner-Antwort mehr vorgesehen");
        ready(match step {
            Step::Page(body) => json::parse_mail_folders_page(body),
            Step::Fail(err) => Err(err),
        })
    }

    fn messages_delta(
        &self,
        folder_id: &str,
        cursor: Option<&str>,
    ) -> impl Future<Output = Result<Page<Message>, ProviderError>> + Send {
        self.record(format!("messages:{folder_id}"), cursor);
        let step = self
            .messages
            .lock()
            .unwrap()
            .get_mut(folder_id)
            .and_then(VecDeque::pop_front)
            .unwrap_or_else(|| panic!("keine Mail-Antwort mehr für {folder_id} vorgesehen"));
        ready(match step {
            Step::Page(body) => json::parse_messages_page(body, folder_id),
            Step::Fail(err) => Err(err),
        })
    }

    fn well_known_folder_id(
        &self,
        name: &str,
    ) -> impl Future<Output = Result<Option<String>, ProviderError>> + Send {
        ready(Ok(self.roles.lock().unwrap().get(name).cloned()))
    }

    fn message_body(
        &self,
        message_id: &str,
    ) -> impl Future<Output = Result<Option<MessageBody>, ProviderError>> + Send {
        self.record(format!("body:{message_id}"), None);
        let step = self
            .bodies
            .lock()
            .unwrap()
            .get_mut(message_id)
            .and_then(VecDeque::pop_front);
        ready(match step {
            None if self.mailbox.lock().unwrap().contains_key(message_id) => {
                self.outbox_call("draft_body", |mailbox| {
                    mailbox.get(message_id).map(|m| MessageBody {
                        content_type: BodyType::Html,
                        content: m.body_html.clone(),
                    })
                })
            }
            None => Ok(None),
            Some(Step::Page(body)) => json::parse_message_body(body).map(Some),
            Some(Step::Fail(err)) => Err(err),
        })
    }

    async fn send_mail(&self, mail: &OutgoingMail<'_>) -> Result<(), DeliveryError> {
        drafts::send(self, mail).await
    }

    async fn save_draft(&self, mail: &OutgoingMail<'_>, _: &Halt) -> Result<(), DeliveryError> {
        drafts::save(self, mail).await
    }

    fn delete_message(
        &self,
        message_id: &str,
    ) -> impl Future<Output = Result<(), ProviderError>> + Send {
        ready(self.outbox_call("delete_message", |mailbox| {
            mailbox.remove(message_id);
            self.remote_messages.lock().unwrap().remove(message_id);
        }))
    }

    fn get_message(
        &self,
        message_id: &str,
    ) -> impl Future<Output = Result<Option<Message>, ProviderError>> + Send {
        ready(self.message_call("get_message", |messages| messages.get(message_id).cloned()))
    }

    fn update_message(
        &self,
        message_id: &str,
        flags: &MessageFlags,
    ) -> impl Future<Output = Result<Option<Message>, ProviderError>> + Send {
        ready(self.message_call("update_message", |messages| {
            let message = messages.get_mut(message_id)?;
            if let Some(is_read) = flags.is_read {
                message.is_read = Some(is_read);
            }
            if let Some(flagged) = flags.flagged {
                message.flag_status = Some(if flagged { "flagged" } else { "notFlagged" }.into());
            }
            if let Some(categories) = &flags.categories {
                message.categories = Some(categories.clone());
            }
            Some(message.clone())
        }))
    }

    fn move_message(
        &self,
        message_id: &str,
        destination_id: &str,
    ) -> impl Future<Output = Result<Option<Message>, ProviderError>> + Send {
        let new_id = if self.moves_change_id.load(Ordering::Relaxed) {
            format!("{message_id}-moved")
        } else {
            message_id.to_owned()
        };
        ready(self.message_call("move_message", |messages| {
            // Einen Zielordner, dessen ID mit `fehlt` beginnt, gibt es nicht.
            if destination_id.starts_with("fehlt") {
                return None;
            }
            let mut message = messages.remove(message_id)?;
            message.id = new_id.clone();
            message.folder_id = destination_id.to_owned();
            messages.insert(new_id, message.clone());
            Some(message)
        }))
    }

    /// Die Wurzel des Postfachs heißt hier `root`.
    fn create_mail_folder(
        &self,
        parent_id: Option<&str>,
        name: &str,
    ) -> impl Future<Output = Result<Option<MailFolder>, ProviderError>> + Send {
        ready(self.folder_call("create_mail_folder", |folders| {
            let parent = parent_id.unwrap_or("root");
            if parent != "root" && !folders.contains_key(parent) {
                return Ok(None);
            }
            let id = format!("neu-{}", folders.len());
            check_folder_name(folders, &id, parent, name)?;
            let folder = MailFolder {
                id: id.clone(),
                parent_id: Some(parent.to_owned()),
                display_name: Some(name.to_owned()),
                ..MailFolder::default()
            };
            folders.insert(id, folder.clone());
            Ok(Some(folder))
        }))
    }

    fn rename_mail_folder(
        &self,
        folder_id: &str,
        name: &str,
    ) -> impl Future<Output = Result<Option<MailFolder>, ProviderError>> + Send {
        ready(self.folder_call("rename_mail_folder", |folders| {
            let Some(mut folder) = folders.get(folder_id).cloned() else {
                return Ok(None);
            };
            let parent = folder.parent_id.clone().unwrap_or_default();
            check_folder_name(folders, folder_id, &parent, name)?;
            folder.display_name = Some(name.to_owned());
            folders.insert(folder_id.to_owned(), folder.clone());
            Ok(Some(folder))
        }))
    }

    fn move_mail_folder(
        &self,
        folder_id: &str,
        destination_id: &str,
    ) -> impl Future<Output = Result<Option<MailFolder>, ProviderError>> + Send {
        ready(self.folder_call("move_mail_folder", |folders| {
            let Some(mut folder) = folders.get(folder_id).cloned() else {
                return Ok(None);
            };
            let destination_id = match destination_id {
                "msgfolderroot" => "root",
                id => id,
            };
            if destination_id != "root" && !folders.contains_key(destination_id) {
                return Ok(None);
            }
            let name = folder.display_name.clone().unwrap_or_default();
            check_folder_name(folders, folder_id, destination_id, &name)?;
            folder.parent_id = Some(destination_id.to_owned());
            folders.insert(folder_id.to_owned(), folder.clone());
            Ok(Some(folder))
        }))
    }

    fn delete_mail_folder(
        &self,
        folder_id: &str,
    ) -> impl Future<Output = Result<(), ProviderError>> + Send {
        ready(self.folder_call("delete_mail_folder", |folders| {
            folders.remove(folder_id);
            Ok(())
        }))
    }

    fn draft_content(
        &self,
        message_id: &str,
    ) -> impl Future<Output = Result<Option<RemoteDraftContent>, ProviderError>> + Send {
        ready(self.outbox_call("draft_content", |mailbox| {
            mailbox.get(message_id).map(|m| {
                let content = m.content.clone().unwrap_or(DraftContent {
                    subject: String::new(),
                    to: vec![],
                    cc: vec![],
                    bcc: vec![],
                    body_html: String::new(),
                });
                RemoteDraftContent {
                    subject: Some(content.subject),
                    to: content.to,
                    cc: content.cc,
                    bcc: content.bcc,
                    body: MessageBody {
                        content_type: BodyType::Html,
                        content: m.body_html.clone(),
                    },
                    is_draft: m.is_draft,
                    rest: None,
                }
            })
        }))
    }

    fn list_attachments(
        &self,
        message_id: &str,
    ) -> impl Future<Output = Result<Option<Vec<RemoteAttachment>>, ProviderError>> + Send {
        ready(self.outbox_call("list_attachments", |mailbox| {
            mailbox.get(message_id).map(|m| {
                m.attachments
                    .iter()
                    .map(|(id, name, content)| RemoteAttachment {
                        id: id.clone(),
                        name: name.clone(),
                        content_type: None,
                        // Wie Graph: etwas mehr als der Inhalt.
                        size: content.len() as i64 + 200,
                        is_inline: m.content_ids.contains_key(id),
                        content_id: m.content_ids.get(id).cloned(),
                        kind: AttachmentKind::File,
                    })
                    .collect()
            })
        }))
    }

    fn attachment_content(
        &self,
        message_id: &str,
        attachment_id: &str,
    ) -> impl Future<Output = Result<Option<Vec<u8>>, ProviderError>> + Send {
        ready(self.outbox_call("attachment_content", |mailbox| {
            mailbox.get(message_id).and_then(|m| {
                m.attachments
                    .iter()
                    .find(|(id, _, _)| id == attachment_id)
                    .map(|(_, _, content)| content.clone())
            })
        }))
    }

    fn search_messages(
        &self,
        query: &str,
    ) -> impl Future<Output = Result<SearchHits, ProviderError>> + Send {
        self.record(format!("search:{query}"), None);
        let mut searches = self.searches.lock().unwrap();
        let found = searches.pop_front().expect("keine Suchantwort vorgesehen");
        ready(found.map(SearchHits::from))
    }
}

impl DraftCalls for ScriptedProvider {
    fn create_draft(
        &self,
        kind: ComposeKind,
        source_id: Option<&str>,
        marker: &str,
    ) -> impl Future<Output = Result<String, ProviderError>> + Send {
        ready(self.outbox_call("create_draft", |mailbox| {
            let id = (1..)
                .map(|n| format!("draft-{n}"))
                .find(|id| !mailbox.contains_key(id))
                .expect("freie ID");
            let body_html = source_id.map(server_quote).unwrap_or_default();
            mailbox.insert(
                id.clone(),
                RemoteMail {
                    kind,
                    source_id: source_id.map(str::to_owned),
                    marker: (kind == ComposeKind::New).then(|| marker.to_owned()),
                    content: None,
                    body_html,
                    is_draft: true,
                    attachments: Vec::new(),
                    content_ids: HashMap::new(),
                },
            );
            id
        }))
    }

    fn find_by_marker(
        &self,
        marker: &str,
    ) -> impl Future<Output = Result<Vec<RemoteDraft>, ProviderError>> + Send {
        ready(self.outbox_call("find_by_marker", |mailbox| {
            mailbox
                .iter()
                .filter(|(_, m)| m.marker.as_deref() == Some(marker))
                .map(|(id, m)| RemoteDraft {
                    id: id.clone(),
                    is_draft: m.is_draft,
                })
                .collect()
        }))
    }

    fn update_draft(
        &self,
        draft_id: &str,
        content: &DraftContent,
        marker: &str,
    ) -> impl Future<Output = Result<bool, ProviderError>> + Send {
        ready(self.outbox_call("update_draft", |mailbox| {
            match mailbox.get_mut(draft_id).filter(|m| m.is_draft) {
                Some(mail) => {
                    mail.body_html = content.body_html.clone();
                    mail.content = Some(content.clone());
                    mail.marker = Some(marker.to_owned());
                    true
                }
                None => false,
            }
        }))
    }

    fn send_draft(
        &self,
        draft_id: &str,
    ) -> impl Future<Output = Result<bool, ProviderError>> + Send {
        ready(self.outbox_call("send_draft", |mailbox| {
            match mailbox.get_mut(draft_id).filter(|m| m.is_draft) {
                Some(mail) => {
                    mail.is_draft = false;
                    true
                }
                None => false,
            }
        }))
    }

    fn add_attachment(
        &self,
        draft_id: &str,
        file: FileInfo<'_>,
        content: &[u8],
    ) -> impl Future<Output = Result<Option<String>, ProviderError>> + Send {
        ready(self.outbox_call("add_attachment", |mailbox| {
            mailbox
                .get_mut(draft_id)
                .filter(|m| m.is_draft)
                .map(|m| attach(m, file.name, file.content_id, content.to_vec()))
        }))
    }

    fn create_upload_session(
        &self,
        draft_id: &str,
        file: FileInfo<'_>,
        size: u64,
    ) -> impl Future<Output = Result<Option<String>, ProviderError>> + Send {
        let exists = self
            .mailbox
            .lock()
            .unwrap()
            .get(draft_id)
            .is_some_and(|m| m.is_draft);
        ready(self.outbox_call("create_upload_session", |_| {
            exists.then(|| {
                let mut uploads = self.uploads.lock().unwrap();
                let url = format!("https://upload.example/{}", uploads.len() + 1);
                uploads.insert(
                    url.clone(),
                    Upload {
                        draft_id: draft_id.to_owned(),
                        name: file.name.to_owned(),
                        content_id: file.content_id.map(Into::into),
                        size,
                        received: Vec::new(),
                    },
                );
                url
            })
        }))
    }

    fn upload_chunk(
        &self,
        upload_url: &str,
        offset: u64,
        total: u64,
        chunk: &[u8],
    ) -> impl Future<Output = Result<UploadProgress, ProviderError>> + Send {
        let result = self.outbox_call("upload_chunk", |mailbox| {
            let mut uploads = self.uploads.lock().unwrap();
            let Some(upload) = uploads.get_mut(upload_url) else {
                return Err(ProviderError::NotFound("Upload-Sitzung abgelaufen".into()));
            };
            assert_eq!(upload.size, total, "Gesamtgröße bleibt gleich");
            assert_eq!(upload.received.len() as u64, offset, "Teile lückenlos");
            upload.received.extend_from_slice(chunk);
            if (upload.received.len() as u64) < upload.size {
                return Ok(UploadProgress::More {
                    next_offset: upload.received.len() as u64,
                });
            }
            let upload = uploads.remove(upload_url).expect("eben gefunden");
            let id = mailbox.get_mut(&upload.draft_id).map(|m| {
                attach(
                    m,
                    &upload.name,
                    upload.content_id.as_deref(),
                    upload.received,
                )
            });
            Ok(UploadProgress::Done { attachment_id: id })
        });
        ready(result.and_then(|r| r))
    }

    fn delete_attachment(
        &self,
        draft_id: &str,
        attachment_id: &str,
    ) -> impl Future<Output = Result<(), ProviderError>> + Send {
        ready(self.outbox_call("delete_attachment", |mailbox| {
            if let Some(m) = mailbox.get_mut(draft_id) {
                m.attachments.retain(|(id, _, _)| id != attachment_id);
            }
        }))
    }
}

impl CalendarProvider for ScriptedProvider {
    fn calendars(&self) -> impl Future<Output = Result<Vec<Calendar>, ProviderError>> + Send {
        self.record("calendars".into(), None);
        let step = self
            .calendars
            .lock()
            .unwrap()
            .pop_front()
            .expect("keine Kalender-Antwort mehr vorgesehen");
        ready(match step {
            Step::Page(body) => json::parse_calendars_page(body).map(|page| {
                page.changes
                    .into_iter()
                    .filter_map(|c| match c {
                        Change::Upsert(c) | Change::Older(c) => Some(c),
                        Change::Removed { .. } => None,
                    })
                    .collect()
            }),
            Step::Fail(err) => Err(err),
        })
    }

    fn events_delta(
        &self,
        calendar_id: &str,
        window: &TimeWindow,
        cursor: Option<&str>,
    ) -> impl Future<Output = Result<Page<Event>, ProviderError>> + Send {
        self.record(format!("events:{calendar_id}"), cursor);
        if cursor.is_none() {
            self.windows.lock().unwrap().push(window.clone());
        }
        let step = self
            .events
            .lock()
            .unwrap()
            .get_mut(calendar_id)
            .and_then(VecDeque::pop_front)
            .unwrap_or_else(|| panic!("keine Termin-Antwort mehr für {calendar_id} vorgesehen"));
        ready(match step {
            Step::Page(body) => json::parse_events_delta_page(body, calendar_id),
            Step::Fail(err) => Err(err),
        })
    }

    fn calendar_view(
        &self,
        calendar_id: &str,
        window: &TimeWindow,
        cursor: Option<&str>,
    ) -> impl Future<Output = Result<Page<Event>, ProviderError>> + Send {
        self.record(format!("view:{calendar_id}"), cursor);
        if cursor.is_none() {
            self.windows.lock().unwrap().push(window.clone());
        }
        let step = self
            .views
            .lock()
            .unwrap()
            .get_mut(calendar_id)
            .and_then(VecDeque::pop_front)
            .unwrap_or_else(|| panic!("keine Kalender-Abfrage mehr für {calendar_id} vorgesehen"));
        ready(match step {
            Step::Page(body) => json::parse_events_list_page(body, calendar_id),
            Step::Fail(err) => Err(err),
        })
    }

    fn create_event(
        &self,
        calendar_id: &str,
        fields: &EventFields,
        recurrence: Option<&Recurrence>,
        transaction_id: &str,
    ) -> impl Future<Output = Result<Event, ProviderError>> + Send {
        ready(self.event_call("create_event", |events| {
            // Wie Graph: dieselbe transactionId ergibt denselben Termin.
            if let Some((id, existing)) = events
                .iter()
                .find(|(_, e)| e.transaction_id.as_deref() == Some(transaction_id))
            {
                return existing.as_event(id);
            }
            let id = (1..)
                .map(|n| format!("evt-new-{n}"))
                .find(|id| !events.contains_key(id))
                .expect("freie ID");
            let mut event = RemoteEvent {
                calendar_id: calendar_id.to_owned(),
                fields: fields.clone(),
                recurrence: recurrence.cloned(),
                transaction_id: Some(transaction_id.to_owned()),
                responses: Vec::new(),
            };
            event.settle_meeting(None);
            let created = event.as_event(&id);
            events.insert(id, event);
            created
        }))
    }

    fn update_event(
        &self,
        event_id: &str,
        _calendar_id: &str,
        fields: &EventFields,
    ) -> impl Future<Output = Result<Option<Event>, ProviderError>> + Send {
        ready(self.event_call("update_event", |events| {
            events.get_mut(event_id).map(|event| {
                let before = event.fields.body_html.clone();
                event.fields.merge(fields);
                event.settle_meeting(before.as_deref());
                event.as_event(event_id)
            })
        }))
    }

    fn delete_event(
        &self,
        event_id: &str,
    ) -> impl Future<Output = Result<(), ProviderError>> + Send {
        ready(self.event_call("delete_event", |events| {
            events.remove(event_id);
        }))
    }

    fn respond_to_event(
        &self,
        event_id: &str,
        response: EventResponse,
        comment: Option<&str>,
        send_response: bool,
    ) -> impl Future<Output = Result<bool, ProviderError>> + Send {
        ready(self.event_call(
            "respond_to_event",
            |events| match events.get_mut(event_id) {
                Some(event) => {
                    event
                        .responses
                        .push((response, comment.map(str::to_owned), send_response));
                    true
                }
                None => false,
            },
        ))
    }

    fn event_times(
        &self,
        event_id: &str,
        time_zone: &str,
    ) -> impl Future<Output = Result<Option<(ZonedTime, ZonedTime)>, ProviderError>> + Send {
        ready(self.event_call("event_times", |events| {
            let event = events.get(event_id)?;
            // Die Tests legen Serien gleich in der angefragten Zone an.
            let zoned = |t: &Option<ZonedTime>| {
                t.clone().map(|t| ZonedTime {
                    time_zone: time_zone.to_owned(),
                    ..t
                })
            };
            Some((zoned(&event.fields.start)?, zoned(&event.fields.end)?))
        }))
    }

    fn event_body(
        &self,
        event_id: &str,
    ) -> impl Future<Output = Result<Option<EventBody>, ProviderError>> + Send {
        ready(self.event_call("event_body", |events| {
            events.get(event_id).map(|event| EventBody {
                is_online_meeting: event.fields.is_online_meeting == Some(true),
                body: event.fields.body_html.clone().map(|content| MessageBody {
                    content_type: BodyType::Html,
                    content,
                }),
            })
        }))
    }

    fn schedules(
        &self,
        addresses: &[String],
        _window: &TimeWindow,
    ) -> impl Future<Output = Result<Vec<Schedule>, ProviderError>> + Send {
        self.record(format!("schedules:{}", addresses.join(",")), None);
        ready(Ok(Vec::new()))
    }
}

impl ContactsProvider for ScriptedProvider {
    fn contact_folders(
        &self,
    ) -> impl Future<Output = Result<Vec<ContactFolder>, ProviderError>> + Send {
        self.record("contact_folders".into(), None);
        let step = self
            .contact_folders
            .lock()
            .unwrap()
            .pop_front()
            .expect("keine Antwort auf Kontaktordner mehr vorgesehen");
        let default_id = self.default_contact_folder.lock().unwrap().clone();
        ready(match step {
            Step::Page(body) => json::parse_contact_folders_page(body).map(|page| {
                let mut folders: Vec<ContactFolder> = page
                    .changes
                    .into_iter()
                    .filter_map(|c| match c {
                        Change::Upsert(f) | Change::Older(f) => Some(f),
                        Change::Removed { .. } => None,
                    })
                    .collect();
                if let Some(id) = default_id {
                    folders.insert(
                        0,
                        ContactFolder {
                            id,
                            is_default: true,
                            ..ContactFolder::default()
                        },
                    );
                }
                folders
            }),
            Step::Fail(err) => Err(err),
        })
    }

    fn contacts_delta(
        &self,
        folder_id: &str,
        cursor: Option<&str>,
    ) -> impl Future<Output = Result<Page<Contact>, ProviderError>> + Send {
        self.record(format!("contacts:{folder_id}"), cursor);
        let step = self
            .contacts
            .lock()
            .unwrap()
            .get_mut(folder_id)
            .and_then(VecDeque::pop_front)
            .unwrap_or_else(|| panic!("keine Kontakt-Antwort mehr für {folder_id} vorgesehen"));
        ready(match step {
            Step::Page(body) => json::parse_contacts_page(body, folder_id),
            Step::Fail(err) => Err(err),
        })
    }

    fn create_contact(
        &self,
        folder_id: Option<&str>,
        fields: &ContactFields,
        marker: &str,
    ) -> impl Future<Output = Result<Contact, ProviderError>> + Send {
        let folder = folder_id
            .map(str::to_owned)
            .or_else(|| self.default_contact_folder.lock().unwrap().clone())
            .unwrap_or_else(|| "cf-default".into());
        ready(self.contact_call("create_contact", |contacts| {
            let id = (1..)
                .map(|n| format!("ct-new-{n}"))
                .find(|id| !contacts.contains_key(id))
                .expect("freie ID");
            let contact = RemoteContact {
                folder_id: folder,
                fields: fields.clone(),
                marker: Some(marker.to_owned()),
            };
            let created = contact.as_contact(&id);
            contacts.insert(id, contact);
            created
        }))
    }

    fn find_contact_by_marker(
        &self,
        folder_id: Option<&str>,
        marker: &str,
    ) -> impl Future<Output = Result<Option<Contact>, ProviderError>> + Send {
        let folder = folder_id
            .map(str::to_owned)
            .or_else(|| self.default_contact_folder.lock().unwrap().clone())
            .unwrap_or_else(|| "cf-default".into());
        ready(self.contact_call("find_contact_by_marker", |contacts| {
            contacts
                .iter()
                .find(|(_, c)| c.folder_id == folder && c.marker.as_deref() == Some(marker))
                .map(|(id, c)| c.as_contact(id))
        }))
    }

    fn update_contact(
        &self,
        contact_id: &str,
        fields: &ContactFields,
    ) -> impl Future<Output = Result<Option<Contact>, ProviderError>> + Send {
        ready(self.contact_call("update_contact", |contacts| {
            contacts.get_mut(contact_id).map(|contact| {
                contact.fields.merge(fields);
                contact.as_contact(contact_id)
            })
        }))
    }

    fn delete_contact(
        &self,
        contact_id: &str,
    ) -> impl Future<Output = Result<(), ProviderError>> + Send {
        ready(self.contact_call("delete_contact", |contacts| {
            contacts.remove(contact_id);
        }))
    }

    fn get_contact(
        &self,
        contact_id: &str,
    ) -> impl Future<Output = Result<Option<Contact>, ProviderError>> + Send {
        ready(self.contact_call("get_contact", |contacts| {
            contacts.get(contact_id).map(|c| c.as_contact(contact_id))
        }))
    }

    fn search_people(
        &self,
        query: &str,
    ) -> impl Future<Output = Result<Vec<Recipient>, ProviderError>> + Send {
        self.record(format!("people:{query}"), None);
        ready(Ok(Vec::new()))
    }
}

/// Hängt `content` an und gibt die neue ID zurück.
fn attach(mail: &mut RemoteMail, name: &str, content_id: Option<&str>, content: Vec<u8>) -> String {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1);
    let id = format!("att-{}", NEXT.fetch_add(1, Ordering::Relaxed));
    if let Some(content_id) = content_id {
        mail.content_ids.insert(id.clone(), content_id.to_owned());
    }
    mail.attachments
        .push((id.clone(), name.to_owned(), content));
    id
}
