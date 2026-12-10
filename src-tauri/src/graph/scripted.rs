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

use super::{Provider, ProviderError, json};
use crate::model::{
    BodyType, ComposeKind, DraftContent, MailFolder, Message, MessageBody, Page, RemoteDraft,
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

    pub fn role(&self, name: &str, folder_id: &str) -> &Self {
        self.roles
            .lock()
            .unwrap()
            .insert(name.to_owned(), folder_id.to_owned());
        self
    }

    /// Stört den nächsten Aufruf von `operation` (`create_draft`,
    /// `find_by_marker`, `update_draft`, `send_draft`, `draft_body`).
    pub fn fault(&self, operation: &str, fault: Fault) -> &Self {
        self.faults
            .lock()
            .unwrap()
            .entry(operation.to_owned())
            .or_default()
            .push_back(fault);
        self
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

impl Provider for ScriptedProvider {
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

    fn delete_message(
        &self,
        message_id: &str,
    ) -> impl Future<Output = Result<(), ProviderError>> + Send {
        ready(self.outbox_call("delete_message", |mailbox| {
            mailbox.remove(message_id);
        }))
    }
}
