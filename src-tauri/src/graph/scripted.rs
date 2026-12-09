//! Provider für Tests: spielt vorgegebene Graph-Antworten der Reihe nach ab
//! und merkt sich, mit welchem Cursor jeweils gefragt wurde.

use std::collections::{HashMap, VecDeque};
use std::future::{Future, ready};
use std::sync::Mutex;

use super::{Provider, ProviderError, json};
use crate::model::{MailFolder, Message, Page};

pub enum Step {
    /// Graph-JSON einer Delta-Seite.
    Page(&'static str),
    Fail(ProviderError),
}

#[derive(Default)]
pub struct ScriptedProvider {
    folders: Mutex<VecDeque<Step>>,
    messages: Mutex<HashMap<String, VecDeque<Step>>>,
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
}
