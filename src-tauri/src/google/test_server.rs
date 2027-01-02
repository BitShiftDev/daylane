//! Ein nachgebautes Gmail für Tests, mit erfundenen Mails. Es antwortet wie das echte auf
//! die Anfragen, die Daylane stellt, und merkt sie sich.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use base64::Engine;
use base64::engine::general_purpose::{URL_SAFE, URL_SAFE_NO_PAD};
use mail_parser::{MessageParser, MessagePart};
use serde_json::{Value, json};
use wiremock::matchers::path_regex;
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

use crate::civil::now_seconds;

const PREFIX: &str = "/gmail/v1/users/me/";
const UPLOADS: &str = "/upload/gmail/v1/users/me/";
/// 2026-12-25T09:00:00Z; jede weitere Mail kam eine Minute später.
const FIRST: i64 = 1_798_189_200;

#[derive(Clone)]
pub(crate) struct Gmail(Arc<Mutex<Mailbox>>);

/// Antwort, die an die Stelle der eigentlichen tritt.
type Refusal = Box<dyn Fn(&str) -> Option<ResponseTemplate> + Send>;

/// Was im Browser geschieht, während ein Teil eines Uploads ankommt.
type Meanwhile = Box<dyn Fn(&str, &mut Mailbox) + Send>;

/// Was Gmail nach getaner Arbeit antwortet, statt der üblichen Antwort.
type Rewrite = Box<dyn Fn(&str, ResponseTemplate) -> ResponseTemplate + Send>;

pub(crate) struct Mailbox {
    /// ID und Name der eigenen Labels.
    pub(crate) labels: Vec<(String, String)>,
    /// Felder eigener Labels, die anders sind als üblich, nach ID.
    pub(crate) label_fields: HashMap<String, Value>,
    /// Benennt Gmail ein Label um, nimmt es die darunter mit.
    pub(crate) renames_below: bool,
    /// Was an Labels zu ändern war: Methode, ID (beim Anlegen leer) und Inhalt, auch Abgelehntes.
    label_changes: Vec<(String, String, Value)>,
    /// So viele Labels legte schon jemand über die Schnittstelle an.
    created_labels: usize,
    /// Die älteste zuerst.
    mails: Vec<Mail>,
    /// So viele kamen bisher an; danach richtet sich ihre Zeit.
    arrived: i64,
    /// Stand des Postfachs; jede Änderung erhöht ihn.
    pub(crate) history_id: u64,
    /// Alle Änderungen mit dem Stand danach.
    history: Vec<(u64, Value)>,
    /// Ältere Stände kennt Gmail nicht mehr.
    oldest_history_id: u64,
    /// So viele Änderungen passen höchstens auf eine Seite.
    pub(crate) history_page: usize,
    /// Bekommt den Pfad hinter `users/me/`, bei Listen mit ihrer Abfrage.
    pub(crate) refuse: Option<Refusal>,
    /// Bekommt denselben Pfad, nachdem die Anfrage schon gewirkt hat. So geht eine Antwort
    /// verloren, oder sie ist lange unterwegs.
    pub(crate) rewrite: Option<Rewrite>,
    /// Bekommt zu jedem Teil eines Uploads seinen Pfad, siehe [`Mailbox::receive_part`].
    pub(crate) meanwhile: Option<Meanwhile>,
    /// Änderungen beantwortet Gmail ohne die Labels der Mail.
    pub(crate) hides_labels: bool,
    /// Pfade, bei Listen mit ihrer Abfrage.
    requests: Vec<String>,
    /// Was an welcher Mail zu ändern war, in der Reihenfolge der Anfragen.
    modified: Vec<(String, Value)>,
    uploads: Vec<Upload>,
    /// Uploads in Teilen, von denen noch etwas fehlt, nach ihrer `upload_id`.
    parts: Vec<Option<Parts>>,
    /// Was Gmail auf die vollständigen antwortete, auch wenn die Antwort verloren ging.
    completed: HashMap<String, ResponseTemplate>,
    /// Von einem vollständigen Upload weiß Gmail danach nichts mehr.
    pub(crate) forgets_uploads: bool,
    /// So viel von einem Teil behält Gmail höchstens.
    pub(crate) keeps: usize,
    /// Die Entwürfe, der älteste zuerst.
    drafts: Vec<Draft>,
    /// So viele Entwürfe und Mails darin gab es schon.
    created_drafts: usize,
    drafted: usize,
    /// So viele Entwürfe passen höchstens auf eine Seite.
    pub(crate) draft_page: usize,
    /// Gibt jedem hochgeladenen Entwurf eine eigene Message-ID.
    pub(crate) replaces_message_ids: bool,
    /// IDs der Mails, die über die Schnittstelle hinausgingen, nicht im Browser.
    pub(crate) sent: Vec<String>,
    /// IDs der Mails, die ganz geholt wurden.
    whole: Vec<String>,
    /// So viele `attachmentId`s gab es schon; jede Antwort vergibt neue.
    attachment_ids: usize,
    /// Mail, `attachmentId` und Inhalt; ältere kennt Gmail nicht mehr.
    pub(crate) attachments: Vec<(String, String, Vec<u8>)>,
}

/// Eine hochgeladene Mail.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Upload {
    /// Methode und Pfad, etwa `POST drafts`.
    pub(crate) request: String,
    pub(crate) about: Value,
    pub(crate) mail: Vec<u8>,
}

impl Upload {
    /// Liest die zwei Teile so streng, wie Google sie beschreibt.
    fn read(path: &str, request: &Request) -> Self {
        let content_type = request.headers["content-type"].to_str().unwrap();
        let boundary = content_type.strip_prefix("multipart/related; boundary=");
        let boundary = boundary.expect(content_type);
        let strip = |body: &mut &[u8], expected: &str| {
            let rest = body.strip_prefix(expected.as_bytes());
            *body = rest.unwrap_or_else(|| panic!("Es fehlt {expected:?}"));
        };
        let mut body = &request.body[..];
        let start = format!("--{boundary}\r\nContent-Type: application/json; charset=UTF-8");
        strip(&mut body, &format!("{start}\r\n\r\n"));
        let end = body.iter().position(|byte| *byte == b'\r').unwrap();
        let about = serde_json::from_slice(&body[..end]).unwrap();
        body = &body[end..];
        let middle = format!("\r\n--{boundary}\r\nContent-Type: message/rfc822\r\n\r\n");
        strip(&mut body, &middle);
        let end = format!("\r\n--{boundary}--\r\n");
        Self {
            request: format!("{} {path}", request.method),
            about,
            mail: body.strip_suffix(end.as_bytes()).unwrap().to_vec(),
        }
    }
}

/// Ein Upload in Teilen.
struct Parts {
    /// Was daraus wird; die Mail wächst mit jedem Teil.
    upload: Upload,
    size: usize,
}

/// Ein Entwurf. Die Mail darin liegt auch im Postfach.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Draft {
    pub(crate) id: String,
    pub(crate) message_id: String,
}

struct Mail {
    id: String,
    /// Die Unterhaltung, zu der sie gehört.
    thread_id: String,
    /// Sekunden seit 1970.
    at: i64,
    labels: Vec<String>,
    has_attachments: bool,
    /// Findet nur die Suche bei Gmail.
    text: String,
    /// Der Aufbau; sonst folgt er aus `raw`, und ohne beides steht nur ein kurzer Text darin.
    payload: Option<Value>,
    raw: Vec<u8>,
}

/// Ein Teil einer Mail, dessen Inhalt gleich in der Antwort steht.
pub(crate) fn part(id: &str, content_type: &str, content: &[u8]) -> Value {
    let mut part = file(id, content_type, content);
    // Gmail setzt Füllzeichen; verlassen soll sich Daylane darauf nicht.
    let data = if id.is_empty() {
        URL_SAFE_NO_PAD.encode(content)
    } else {
        URL_SAFE.encode(content)
    };
    part["body"] = json!({ "size": content.len(), "data": data });
    part
}

/// Ein Teil, dessen Inhalt Gmail nur auf eine zweite Anfrage liefert.
pub(crate) fn file(id: &str, content_type: &str, content: &[u8]) -> Value {
    json!({
        "partId": id,
        "mimeType": content_type.split(';').next().unwrap(),
        "filename": "",
        "headers": [{ "name": "Content-Type", "value": content_type }],
        "body": { "size": content.len(), "file": content },
    })
}

/// Mehrere Teile zusammen.
pub(crate) fn multipart(id: &str, kind: &str, parts: &[Value]) -> Value {
    json!({
        "partId": id,
        "mimeType": format!("multipart/{kind}"),
        "filename": "",
        "headers": [{ "name": "Content-Type", "value": format!("multipart/{kind}; boundary=x") }],
        "body": { "size": 0 },
        "parts": parts,
    })
}

/// Der Aufbau einer ganzen Mail, wie Gmail ihn liefert: Text gleich darin, alles andere auf
/// eine zweite Anfrage.
fn payload_of(mail: &MessagePart<'_>, id: String) -> Value {
    let headers = String::from_utf8_lossy(mail.raw_headers()).replace("\r\n ", " ");
    let headers = headers.replace("\r\n\t", " ");
    let headers = headers.lines().filter_map(|line| line.split_once(": "));
    let headers: Vec<_> = headers
        .map(|(name, value)| json!({ "name": name, "value": value }))
        .collect();
    let content_type = mail.content_type().map_or("text/plain".to_owned(), |t| {
        format!("{}/{}", t.ctype(), t.subtype().unwrap_or_default())
    });
    let mut payload = if mail.is_multipart() {
        let parts = mail.children().enumerate();
        let parts: Vec<_> = parts
            .map(|(at, part)| {
                let at = at.to_string();
                let id = if id.is_empty() {
                    at
                } else {
                    format!("{id}.{at}")
                };
                payload_of(&part, id)
            })
            .collect();
        let kind = content_type.strip_prefix("multipart/").unwrap();
        multipart(&id, kind, &parts)
    } else if mail.is_message() {
        file(&id, &content_type, mail.raw_body())
    } else if content_type.starts_with("text/") && mail.attachment_name().is_none() {
        part(&id, &content_type, &mail.decoded())
    } else {
        file(&id, &content_type, &mail.decoded())
    };
    payload["headers"] = json!(headers);
    payload
}

/// Ob der Aufbau einer Mail ihre Kopfzeilen schon mitbringt, siehe [`Gmail::set_whole`].
fn names_sender(payload: &Value) -> bool {
    let mut headers = payload["headers"].as_array().unwrap().iter();
    headers.any(|header| header["name"] == "From")
}

/// Gibt einem Teil eine weitere Kopfzeile.
pub(crate) fn with_header(mut part: Value, name: &str, value: &str) -> Value {
    let headers = part["headers"].as_array_mut().unwrap();
    headers.push(json!({ "name": name, "value": value }));
    part
}

impl Gmail {
    /// Ein leeres Postfach auf `server`.
    pub(crate) async fn start(server: &MockServer) -> Self {
        let gmail = Self(Arc::new(Mutex::new(Mailbox {
            labels: Vec::new(),
            label_fields: HashMap::new(),
            renames_below: false,
            label_changes: Vec::new(),
            created_labels: 0,
            mails: Vec::new(),
            arrived: 0,
            history_id: 1_000,
            history: Vec::new(),
            oldest_history_id: 0,
            history_page: 500,
            refuse: None,
            rewrite: None,
            meanwhile: None,
            hides_labels: false,
            requests: Vec::new(),
            modified: Vec::new(),
            uploads: Vec::new(),
            parts: Vec::new(),
            completed: HashMap::new(),
            forgets_uploads: false,
            keeps: usize::MAX,
            drafts: Vec::new(),
            created_drafts: 0,
            drafted: 0,
            draft_page: 500,
            replaces_message_ids: false,
            sent: Vec::new(),
            whole: Vec::new(),
            attachment_ids: 0,
            attachments: Vec::new(),
        })));
        for prefix in [PREFIX, UPLOADS] {
            Mock::given(path_regex(format!("^{prefix}")))
                .respond_with(gmail.clone())
                .mount(server)
                .await;
        }
        gmail
    }

    pub(crate) fn mailbox(&self) -> MutexGuard<'_, Mailbox> {
        self.0.lock().unwrap()
    }

    /// Legt eine Mail ins Postfach, neuer als alle bisherigen.
    pub(crate) fn add(&self, id: &str, labels: &[&str]) {
        self.add_to(&format!("t-{id}"), id, labels);
    }

    /// Wie [`Self::add`], als Antwort auf die Mail `to`.
    pub(crate) fn reply(&self, to: &str, id: &str, labels: &[&str]) {
        let thread_id = self.mailbox().thread_of(to);
        self.add_to(&thread_id, id, labels);
    }

    fn add_to(&self, thread_id: &str, id: &str, labels: &[&str]) {
        self.mailbox().arrive(thread_id, id, labels, Vec::new());
    }

    /// Jemand schreibt im Browser einen Entwurf, als Antwort auf `to` oder neu. Liefert seine ID.
    pub(crate) fn write_draft(&self, to: Option<&str>, raw: &[u8]) -> String {
        let mut mailbox = self.mailbox();
        let thread_id = to.map(|to| mailbox.thread_of(to));
        mailbox.store_draft(None, thread_id, raw.to_vec())
    }

    /// Jemand schreibt im Browser an einem Entwurf weiter.
    pub(crate) fn edit_draft(&self, id: &str, raw: &[u8]) {
        self.mailbox().edit_draft(id, raw);
    }

    /// Jemand sendet einen Entwurf im Browser.
    pub(crate) fn send_draft(&self, id: &str) {
        self.mailbox().send_draft(id);
    }

    /// Jemand löscht einen Entwurf im Browser.
    pub(crate) fn delete_draft(&self, id: &str) {
        assert!(self.mailbox().remove_draft(id));
    }

    pub(crate) fn drafts(&self) -> Vec<Draft> {
        self.mailbox().drafts.clone()
    }

    /// Die Mail in einem Entwurf, am Stück.
    pub(crate) fn raw_draft(&self, id: &str) -> Vec<u8> {
        self.mailbox().raw_draft(id)
    }

    /// Alle Mails, die es am Stück gibt, auch gesendete.
    pub(crate) fn raw_mails(&self) -> Vec<Vec<u8>> {
        let mailbox = self.mailbox();
        let raw = mailbox.mails.iter().map(|m| m.raw.clone());
        raw.filter(|raw| !raw.is_empty()).collect()
    }

    /// Alle gesendeten Mails am Stück.
    pub(crate) fn raw_sent(&self) -> Vec<Vec<u8>> {
        let mailbox = self.mailbox();
        let sent = mailbox.mails.iter().filter(|m| m.has("SENT"));
        sent.map(|m| m.raw.clone()).collect()
    }

    pub(crate) fn thread_of(&self, id: &str) -> String {
        self.mailbox().thread_of(id)
    }

    /// Gibt einer Mail Labels.
    pub(crate) fn label(&self, id: &str, labels: &[&str]) {
        self.mailbox().change(id, labels, &[]);
    }

    /// Nimmt einer Mail Labels.
    pub(crate) fn unlabel(&self, id: &str, labels: &[&str]) {
        self.mailbox().change(id, &[], labels);
    }

    /// Die Labels einer Mail; `None`, wenn es sie nicht mehr gibt.
    pub(crate) fn labels_of(&self, id: &str) -> Option<Vec<String>> {
        let mailbox = self.mailbox();
        let mail = mailbox.mails.iter().find(|m| m.id == id)?;
        let mut labels = mail.labels.clone();
        labels.sort();
        Some(labels)
    }

    /// Löscht eine Mail endgültig.
    pub(crate) fn delete(&self, id: &str) {
        self.mailbox().remove(id);
    }

    /// Vergisst alle bisherigen Änderungen.
    pub(crate) fn expire(&self) {
        let mut mailbox = self.mailbox();
        // Auch der letzte Stand gilt danach nicht mehr.
        mailbox.history_id += 1;
        mailbox.oldest_history_id = mailbox.history_id;
    }

    /// `count` Mails mit den IDs `{prefix}-1` bis `{prefix}-{count}`, die letzte die neueste.
    pub(crate) fn fill(&self, prefix: &str, count: usize, labels: &[&str]) {
        for n in 1..=count {
            self.add(&format!("{prefix}-{n}"), labels);
        }
    }

    pub(crate) fn attach_to(&self, id: &str) {
        let mut mailbox = self.mailbox();
        let mail = mailbox.mails.iter_mut().find(|m| m.id == id).unwrap();
        mail.has_attachments = true;
    }

    /// Gibt einer Mail ein anderes Datum, als hätte sie jemand importiert.
    pub(crate) fn date(&self, id: &str, at: i64) {
        let mut mailbox = self.mailbox();
        let mail = mailbox.mails.iter_mut().find(|m| m.id == id).unwrap();
        mail.at = at;
        mailbox.mails.sort_by_key(|m| m.at);
    }

    /// Legt fest, was die Suche außer Absender und Betreff in einer Mail findet.
    pub(crate) fn write(&self, id: &str, text: &str) {
        let mut mailbox = self.mailbox();
        let mail = mailbox.mails.iter_mut().find(|m| m.id == id).unwrap();
        mail.text = text.to_owned();
    }

    /// Gibt einer Mail einen Aufbau, siehe [`part`].
    pub(crate) fn fill_in(&self, id: &str, payload: Value) {
        let mut mailbox = self.mailbox();
        let mail = mailbox.mails.iter_mut().find(|m| m.id == id).unwrap();
        mail.payload = Some(payload);
    }

    /// Gibt einer Mail genau diesen Inhalt, am Stück und als Aufbau.
    pub(crate) fn set_whole(&self, id: &str, raw: &[u8]) {
        let message = MessageParser::new().parse(raw).unwrap();
        self.fill_in(id, payload_of(&message.root().root_part(), String::new()));
        self.set_raw(id, raw);
    }

    /// Was `format=raw` liefert.
    pub(crate) fn set_raw(&self, id: &str, raw: &[u8]) {
        let mut mailbox = self.mailbox();
        let mail = mailbox.mails.iter_mut().find(|m| m.id == id).unwrap();
        mail.raw = raw.to_vec();
    }

    /// Die IDs der Mails, die seit dem letzten Aufruf ganz geholt wurden.
    pub(crate) fn take_whole(&self) -> Vec<String> {
        std::mem::take(&mut self.mailbox().whole)
    }

    /// Was seit dem letzten Aufruf hochgeladen wurde, auch Abgelehntes.
    pub(crate) fn take_uploads(&self) -> Vec<Upload> {
        std::mem::take(&mut self.mailbox().uploads)
    }

    /// Was seit dem letzten Aufruf gefragt wurde.
    pub(crate) fn take_requests(&self) -> Vec<String> {
        std::mem::take(&mut self.mailbox().requests)
    }

    /// Die Änderungen an Mails seit dem letzten Aufruf, auch abgelehnte.
    pub(crate) fn take_modified(&self) -> Vec<(String, Value)> {
        std::mem::take(&mut self.mailbox().modified)
    }

    /// Die Änderungen an Labels seit dem letzten Aufruf, etwa `PATCH Label_1 {"name":"Chor"}`.
    pub(crate) fn take_label_changes(&self) -> Vec<String> {
        let changes = std::mem::take(&mut self.mailbox().label_changes);
        let changes = changes.into_iter().map(|(method, id, body)| {
            let body = if body.is_null() {
                String::new()
            } else {
                body.to_string()
            };
            [method, id, body]
                .into_iter()
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join(" ")
        });
        changes.collect()
    }

    /// Namen und IDs der eigenen Labels, nach Name.
    pub(crate) fn own_labels(&self) -> Vec<String> {
        let mailbox = self.mailbox();
        let labels = mailbox.labels.iter();
        let mut labels: Vec<_> = labels.map(|(id, name)| format!("{name} {id}")).collect();
        labels.sort();
        labels
    }

    /// Löscht ein Label, wie es auch im Browser geht.
    pub(crate) fn delete_label(&self, id: &str) {
        self.mailbox().remove_label(id);
    }

    /// Wie `take_requests`, aber nur die IDs der geholten Mails.
    pub(crate) fn take_fetched(&self) -> Vec<String> {
        let requests = self.take_requests();
        let mails = requests.iter().filter_map(|r| r.strip_prefix("messages/"));
        mails.map(str::to_owned).collect()
    }
}

impl Respond for Gmail {
    fn respond(&self, request: &Request) -> ResponseTemplate {
        let auth = request.headers["authorization"].to_str().unwrap();
        assert!(auth.starts_with("Bearer "), "{auth}");
        if let Some(path) = request.url.path().strip_prefix(UPLOADS) {
            return self.mailbox().receive(path, request);
        }
        let path = request.url.path().strip_prefix(PREFIX).unwrap();
        let query: Vec<(String, String)> = request.url.query_pairs().into_owned().collect();
        let mut mailbox = self.mailbox();
        let method = request.method.as_str();
        let noted = match request.url.query() {
            // Nur an Labels und Entwürfe geht dieselbe Adresse mit verschiedenen Methoden.
            _ if path.starts_with("labels") && method != "GET" => format!("{method} {path}"),
            _ if method == "DELETE" => format!("{method} {path}"),
            Some(query) if matches!(path, "messages" | "history" | "drafts") => {
                format!("{path}?{query}")
            }
            _ => path.to_owned(),
        };
        let refused = mailbox.refuse.as_ref().and_then(|refuse| refuse(&noted));
        mailbox.requests.push(noted.clone());
        let modified = path
            .strip_prefix("messages/")
            .and_then(|path| path.strip_suffix("/modify"));
        let label_change = (method != "GET").then(|| path.strip_prefix("labels"));
        let label_change = label_change.flatten().map(|id| {
            let id = id.trim_start_matches('/').to_owned();
            let body = request.body_json().unwrap_or_default();
            (method.to_owned(), id, body)
        });
        let deleted = path.strip_prefix("drafts/").filter(|_| method == "DELETE");
        let sent = (path == "drafts/send").then(|| request.body_json::<Value>().unwrap());
        if label_change.is_none() && deleted.is_none() {
            let changes = modified.is_some() || sent.is_some();
            let expected = if changes { "POST" } else { "GET" };
            assert_eq!(method, expected, "{path}");
        }
        mailbox.label_changes.extend(label_change.clone());
        let change: Option<Value> = modified.map(|_| request.body_json().unwrap());
        if let (Some(id), Some(change)) = (modified, &change) {
            mailbox.modified.push((id.to_owned(), change.clone()));
        }
        if let Some(refused) = refused {
            return refused;
        }
        let answer = match (modified, &change) {
            (Some(id), Some(change)) => mailbox.modify(id, change),
            _ if let Some((method, id, body)) = &label_change => {
                mailbox.change_label(method, id, body)
            }
            _ if let Some(sent) = &sent => mailbox.send(sent),
            _ if let Some(id) = deleted => match mailbox.remove_draft(id) {
                true => ResponseTemplate::new(204),
                false => refusal(404, "notFound"),
            },
            _ => mailbox.answer(path, &query),
        };
        match &mailbox.rewrite {
            Some(rewrite) => rewrite(&noted, answer),
            None => answer,
        }
    }
}

impl Mailbox {
    /// Legt eine Mail ins Postfach, neuer als alle bisherigen.
    fn arrive(&mut self, thread_id: &str, id: &str, labels: &[&str], raw: Vec<u8>) {
        let at = FIRST + 60 * self.arrived;
        self.arrived += 1;
        self.mails.push(Mail {
            id: id.to_owned(),
            thread_id: thread_id.to_owned(),
            at,
            labels: labels.iter().map(|l| (*l).to_owned()).collect(),
            has_attachments: false,
            text: String::new(),
            payload: None,
            raw,
        });
        self.note("messagesAdded", id, None);
    }

    /// So viele Mails tragen ein Label.
    pub(crate) fn count(&self, label: &str) -> usize {
        self.mails.iter().filter(|mail| mail.has(label)).count()
    }

    pub(crate) fn has_draft(&self, id: &str) -> bool {
        self.draft(id).is_some()
    }

    fn draft(&self, id: &str) -> Option<&Draft> {
        self.drafts.iter().find(|draft| draft.id == id)
    }

    /// Legt eine Mail als Entwurf ab. Die bisherige Mail des Entwurfs `id` verschwindet.
    fn store_draft(&mut self, id: Option<&str>, thread_id: Option<String>, raw: Vec<u8>) -> String {
        self.drafted += 1;
        let message_id = format!("d-{}", self.drafted);
        let thread_id = thread_id.unwrap_or_else(|| format!("t-{message_id}"));
        self.arrive(&thread_id, &message_id, &["DRAFT"], raw);
        let Some(id) = id else {
            self.created_drafts += 1;
            let id = format!("r-{}", self.created_drafts);
            let draft = Draft {
                id: id.clone(),
                message_id,
            };
            self.drafts.push(draft);
            return id;
        };
        let draft = self.drafts.iter_mut().find(|draft| draft.id == id).unwrap();
        let former = std::mem::replace(&mut draft.message_id, message_id);
        self.remove(&former);
        id.to_owned()
    }

    pub(crate) fn raw_draft(&self, id: &str) -> Vec<u8> {
        let message_id = &self.draft(id).unwrap().message_id;
        let mail = self.mails.iter().find(|m| m.id == *message_id);
        mail.unwrap().raw.clone()
    }

    /// Der Entwurf, den der jüngste Upload in Teilen ersetzen soll.
    pub(crate) fn replacing(&self) -> Option<String> {
        let parts = self.parts.last()?.as_ref()?;
        let draft = parts.upload.request.strip_prefix("PUT drafts/")?;
        Some(draft.to_owned())
    }

    pub(crate) fn edit_draft(&mut self, id: &str, raw: &[u8]) {
        let message_id = self.draft(id).unwrap().message_id.clone();
        let thread_id = self.thread_of(&message_id);
        self.store_draft(Some(id), Some(thread_id), raw.to_vec());
    }

    /// Gesendet ist es eine neue Mail. Liefert ihre ID.
    pub(crate) fn send_draft(&mut self, id: &str) -> String {
        let message_id = self.draft(id).unwrap().message_id.clone();
        let mail = self.mails.iter().find(|m| m.id == message_id).unwrap();
        let (thread_id, raw) = (mail.thread_id.clone(), mail.raw.clone());
        let header = MessageParser::new().parse_headers(&raw[..]).unwrap();
        let own = "jana@example.org";
        let is_to_self = [header.to(), header.cc(), header.bcc()]
            .into_iter()
            .flatten()
            .any(|to| to.contains(own));
        let labels: &[&str] = if is_to_self {
            &["SENT", "INBOX", "UNREAD"]
        } else {
            &["SENT"]
        };
        self.remove_draft(id);
        let id = format!("sent-{message_id}");
        self.arrive(&thread_id, &id, labels, raw);
        let mail = self.mails.last_mut().unwrap();
        mail.at = mail.at.max(now_seconds());
        id
    }

    /// Was `drafts.send` tut. Die Anfrage nennt nur den Entwurf.
    fn send(&mut self, request: &Value) -> ResponseTemplate {
        let id = request["id"].as_str().unwrap();
        assert_eq!(request.as_object().unwrap().len(), 1, "{request}");
        if self.draft(id).is_none() {
            return refusal(404, "notFound");
        }
        let id = self.send_draft(id);
        self.sent.push(id.clone());
        let mail = self.mails.last().unwrap();
        ResponseTemplate::new(200).set_body_json(json!({
            "id": id, "threadId": mail.thread_id, "labelIds": mail.labels,
        }))
    }

    pub(crate) fn remove_draft(&mut self, id: &str) -> bool {
        let Some(draft) = self.draft(id).cloned() else {
            return false;
        };
        self.drafts.retain(|draft| draft.id != id);
        self.remove(&draft.message_id);
        true
    }

    fn remove(&mut self, id: &str) {
        let thread_id = self.thread_of(id);
        self.mails.retain(|m| m.id != id);
        self.attachments.retain(|(mail, ..)| mail != id);
        self.note_in(&thread_id, "messagesDeleted", id, None);
    }

    /// Was `drafts.create` und `drafts.update` tun. Ohne `threadId` beginnt eine neue
    /// Unterhaltung.
    fn take_draft(&mut self, path: &str) -> ResponseTemplate {
        let Upload {
            request,
            about,
            mail,
        } = self.uploads.last().unwrap();
        let thread_id = about["message"]["threadId"].as_str().map(str::to_owned);
        let (is_new, mut raw) = (request.starts_with("POST "), mail.clone());
        let id = path.strip_prefix("drafts/");
        assert_eq!(is_new, id.is_none(), "{request}");
        let knows = |thread: &String| self.mails.iter().any(|m| m.thread_id == *thread);
        if id.is_some_and(|id| self.draft(id).is_none())
            || thread_id.as_ref().is_some_and(|thread| !knows(thread))
        {
            return refusal(404, "notFound");
        }
        if self.replaces_message_ids {
            raw = with_message_id(&raw, &format!("eigene-{}@gmail.example", self.drafted + 1));
        }
        let id = self.store_draft(id, thread_id, raw);
        let draft = self.named_draft(&id).unwrap();
        ResponseTemplate::new(200).set_body_json(draft)
    }

    fn named_draft(&self, id: &str) -> Option<Value> {
        let draft = self.draft(id)?;
        let mail = self.mails.iter().find(|m| m.id == draft.message_id)?;
        Some(json!({ "id": id, "message": {
            "id": mail.id, "threadId": mail.thread_id, "labelIds": mail.labels,
        }}))
    }

    fn list_drafts(&self, query: &[(String, String)]) -> Value {
        let value = |key: &str| query.iter().find(|(k, _)| k == key).map(|(_, v)| &**v);
        let start: usize = value("pageToken").map_or(0, |token| token.parse().unwrap());
        let size: usize = value("maxResults").unwrap().parse().unwrap();
        let size = size.min(self.draft_page);
        let page = self.drafts.iter().rev().skip(start).take(size);
        let page: Vec<Value> = page
            .map(|draft| {
                let mut named = self.named_draft(&draft.id).unwrap();
                // In der Liste stehen nur die IDs.
                named["message"].as_object_mut().unwrap().remove("labelIds");
                named
            })
            .collect();
        let mut answer = json!({ "resultSizeEstimate": self.drafts.len() });
        if !page.is_empty() {
            answer["drafts"] = json!(page);
        }
        if start + size < self.drafts.len() {
            answer["nextPageToken"] = json!((start + size).to_string());
        }
        answer
    }

    fn receive(&mut self, path: &str, request: &Request) -> ResponseTemplate {
        let query: HashMap<_, _> = request.url.query_pairs().into_owned().collect();
        let upload = match (&*query["uploadType"], query.get("upload_id")) {
            ("multipart", None) => Upload::read(path, request),
            ("resumable", None) => return self.begin_parts(path, request),
            ("resumable", Some(id)) => match self.receive_part(id, request) {
                Ok(upload) => upload,
                Err(answer) => return answer,
            },
            _ => panic!("{query:?}"),
        };
        self.uploads.push(upload);
        let noted = format!("upload/{path}");
        if let Some(refused) = self.refuse.as_ref().and_then(|refuse| refuse(&noted)) {
            return refused;
        }
        let answer = self.take_draft(path);
        if let Some(id) = query.get("upload_id")
            && !self.forgets_uploads
        {
            self.completed.insert(id.clone(), answer.clone());
        }
        match &self.rewrite {
            Some(rewrite) => rewrite(&noted, answer),
            None => answer,
        }
    }

    /// Die Anmeldung eines Uploads in Teilen. Ob es den Entwurf gibt, zeigt sich erst am Ende.
    fn begin_parts(&mut self, path: &str, request: &Request) -> ResponseTemplate {
        let header = |name: &str| request.headers[name].to_str().unwrap();
        assert_eq!(header("x-upload-content-type"), "message/rfc822");
        assert_eq!(header("content-type"), "application/json; charset=UTF-8");
        let refused = self.refuse.as_ref().and_then(|refuse| refuse("parts/new"));
        if let Some(refused) = refused {
            return refused;
        }
        let upload = Upload {
            request: format!("{} {path}", request.method),
            about: request.body_json().unwrap(),
            mail: Vec::new(),
        };
        let size = header("x-upload-content-length").parse().unwrap();
        self.parts.push(Some(Parts { upload, size }));
        // So steht es in der Anleitung von Google, mit einem anderen Namen als dem des Servers.
        let location = format!(
            "https://www.googleapis.com{UPLOADS}{path}?uploadType=resumable&upload_id={}",
            self.parts.len() - 1
        );
        ResponseTemplate::new(200).insert_header("location", location)
    }

    /// Ein Teil oder die Frage, was schon da ist. Liefert den Upload, sobald er vollständig ist.
    /// Abgelehnt wird ein Teil als `parts/<erstes Byte>`, die Frage als `parts/?`.
    fn receive_part(&mut self, id: &str, request: &Request) -> Result<Upload, ResponseTemplate> {
        assert_eq!(request.method.as_str(), "PUT");
        let range = request.headers["content-range"].to_str().unwrap();
        let (range, size) = range
            .strip_prefix("bytes ")
            .unwrap()
            .split_once('/')
            .unwrap();
        let range = range.split_once('-').map(|(start, end)| {
            let [start, end] = [start, end].map(|at| at.parse::<usize>().unwrap());
            start..end + 1
        });
        let noted = range
            .as_ref()
            .map_or("?".into(), |part| part.start.to_string());
        let noted = format!("parts/{noted}");
        self.requests.push(noted.clone());
        if let Some(meanwhile) = self.meanwhile.take() {
            meanwhile(&noted, self);
            self.meanwhile = Some(meanwhile);
        }
        if let Some(refused) = self.refuse.as_ref().and_then(|refuse| refuse(&noted)) {
            return Err(refused);
        }
        if let Some(answer) = self.completed.get(id) {
            return Err(answer.clone());
        }
        let id: usize = id.parse().unwrap();
        let Some(parts) = &mut self.parts[id] else {
            return Err(refusal(404, "notFound"));
        };
        assert_eq!(size, parts.size.to_string());
        let mail = &mut parts.upload.mail;
        if let Some(part) = range {
            assert_eq!((part.start, part.len()), (mail.len(), request.body.len()));
            let is_last = part.end == parts.size;
            assert!(is_last || part.len().is_multiple_of(256 * 1024), "{part:?}");
            let kept = request.body.len().min(self.keeps);
            mail.extend(&request.body[..kept]);
        } else {
            assert_eq!(request.body, b"");
        }
        if mail.len() == parts.size {
            return Ok(self.parts[id].take().unwrap().upload);
        }
        let mut answer = ResponseTemplate::new(308);
        if !mail.is_empty() {
            answer = answer.insert_header("range", format!("bytes=0-{}", mail.len() - 1));
        }
        Err(match &self.rewrite {
            Some(rewrite) => rewrite(&noted, answer),
            None => answer,
        })
    }

    /// Nimmt einer Mail ein Label, ohne dass es unter den Änderungen steht, wie beim Löschen
    /// des Labels.
    pub(crate) fn forget_label(&mut self, id: &str, label: &str) {
        let mail = self.mails.iter_mut().find(|m| m.id == id).unwrap();
        mail.labels.retain(|l| l != label);
    }

    /// Gibt und nimmt einer Mail Labels. Unter den Änderungen steht nur, was sich wirklich ändert.
    fn change(&mut self, id: &str, add: &[&str], remove: &[&str]) {
        let mail = self.mails.iter_mut().find(|m| m.id == id).unwrap();
        let added: Vec<&str> = add.iter().copied().filter(|l| !mail.has(l)).collect();
        let removed: Vec<&str> = remove.iter().copied().filter(|l| mail.has(l)).collect();
        mail.labels.extend(added.iter().map(|l| (*l).to_owned()));
        mail.labels.retain(|l| !removed.contains(&l.as_str()));
        for (kind, labels) in [("labelsAdded", added), ("labelsRemoved", removed)] {
            if !labels.is_empty() {
                self.note(kind, id, Some(&labels));
            }
        }
    }

    /// Löscht ein Label. Dass die Mails es verlieren, steht nicht unter den Änderungen.
    fn remove_label(&mut self, id: &str) {
        self.labels.retain(|(known, _)| known != id);
        self.label_fields.remove(id);
        for mail in &mut self.mails {
            mail.labels.retain(|label| label != id);
        }
    }

    fn change_label(&mut self, method: &str, id: &str, body: &Value) -> ResponseTemplate {
        let is_known = self.labels.iter().any(|(known, _)| known == id);
        if method != "POST" && !is_known {
            return refusal(404, "notFound");
        }
        if method == "DELETE" {
            self.remove_label(id);
            return ResponseTemplate::new(204);
        }
        if let Some(name) = body.get("name").map(|name| name.as_str().unwrap()) {
            let is = |known: &str| known.to_lowercase() == name.to_lowercase();
            if self
                .labels
                .iter()
                .any(|(other, known)| other != id && is(known))
            {
                return refusal(409, "aborted");
            }
            // „Chats“ steht in keiner Liste, und doch lehnt Gmail es ab.
            if ["INBOX", "SPAM", "Chats"].into_iter().any(is) || name.chars().count() > 225 {
                return refusal(400, "invalidArgument");
            }
        }
        let id = if method == "POST" {
            assert!(
                body.get("labelListVisibility").is_some()
                    && body.get("messageListVisibility").is_some(),
                "Beim Anlegen verlangt Gmail beides: {body}"
            );
            self.created_labels += 1;
            let id = format!("Label_neu_{}", self.created_labels);
            self.labels.push((id.clone(), String::new()));
            let uncolored = json!({ "color": null });
            self.label_fields.insert(id.clone(), uncolored);
            id
        } else {
            id.to_owned()
        };
        for (field, value) in body.as_object().unwrap() {
            if field != "name" {
                let fields = self.label_fields.entry(id.clone()).or_insert(json!({}));
                fields[field] = value.clone();
                continue;
            }
            let label = self.labels.iter_mut().find(|(known, _)| *known == id);
            let name = value.as_str().unwrap().to_owned();
            let former = std::mem::replace(&mut label.unwrap().1, name.clone());
            if self.renames_below && !former.is_empty() {
                for (_, below) in &mut self.labels {
                    if let Some(rest) = below.strip_prefix(&format!("{former}/")) {
                        *below = format!("{name}/{rest}");
                    }
                }
            }
        }
        let list = self.label_list();
        let labels = list["labels"].as_array().unwrap();
        let mut answer = labels.iter().find(|l| l["id"] == *id).unwrap().clone();
        // Die Art nennt Gmail hier nicht.
        answer.as_object_mut().unwrap().remove("type");
        ResponseTemplate::new(200).set_body_json(answer)
    }

    /// Lehnt ab, was auch Gmail ablehnt: `SENT` und `DRAFT` vergibt niemand, und an Entwürfen
    /// ändert sich nichts.
    fn modify(&mut self, id: &str, change: &Value) -> ResponseTemplate {
        let Some(mail) = self.mails.iter().find(|m| m.id == id) else {
            return refusal(404, "notFound");
        };
        let labels = |key: &str| -> Vec<&str> {
            let labels = change.get(key).and_then(Value::as_array);
            labels
                .into_iter()
                .flatten()
                .map(|l| l.as_str().unwrap())
                .collect()
        };
        let (add, remove) = (labels("addLabelIds"), labels("removeLabelIds"));
        let given = ["INBOX", "SPAM", "TRASH", "UNREAD", "STARRED"];
        let knows = |id: &&str| given.contains(id) || self.labels.iter().any(|(own, _)| own == id);
        if mail.has("DRAFT") || !add.iter().chain(&remove).all(knows) {
            return refusal(400, "invalidArgument");
        }
        self.change(id, &add, &remove);
        let mail = self.mails.iter().find(|m| m.id == id).unwrap();
        let mut answer = json!({ "id": id, "threadId": mail.thread_id });
        if !self.hides_labels && !mail.labels.is_empty() {
            answer["labelIds"] = json!(mail.labels);
        }
        ResponseTemplate::new(200).set_body_json(answer)
    }

    fn answer(&mut self, path: &str, query: &[(String, String)]) -> ResponseTemplate {
        let knows =
            |id: &str| id.to_uppercase() == id || self.labels.iter().any(|(known, _)| known == id);
        if path == "messages" && query.iter().any(|(k, id)| k == "labelIds" && !knows(id)) {
            return refusal(400, "invalidArgument");
        }
        let body = match path.split_once('/') {
            None if path == "profile" => Some(json!({
                "emailAddress": "jana@example.org",
                "messagesTotal": self.mails.len(),
                "historyId": self.history_id.to_string(),
            })),
            None if path == "labels" => Some(self.label_list()),
            None if path == "messages" => Some(self.list(query)),
            None if path == "history" => self.changes(query),
            None if path == "drafts" => Some(self.list_drafts(query)),
            Some(("drafts", id)) => {
                assert!(query.contains(&("format".to_owned(), "minimal".to_owned())));
                self.named_draft(id)
            }
            Some(("labels", id)) => Some(self.label(id)),
            Some(("messages", id)) => match id.split_once("/attachments/") {
                Some((id, attachment)) => self.attachment(id, attachment),
                None => self.mail(id, query),
            },
            _ => panic!("Anfrage an {path}"),
        };
        match body {
            Some(body) => ResponseTemplate::new(200).set_body_json(body),
            None => refusal(404, "notFound"),
        }
    }

    fn thread_of(&self, id: &str) -> String {
        let mail = self.mails.iter().find(|m| m.id == id);
        // Endgültig gelöscht ist sie schon weg.
        mail.map_or_else(|| format!("t-{id}"), |m| m.thread_id.clone())
    }

    /// An den Mails stehen nur ihre IDs, wie laut Google üblich.
    fn note(&mut self, kind: &str, id: &str, labels: Option<&[&str]>) {
        let thread_id = self.thread_of(id);
        self.note_in(&thread_id, kind, id, labels);
    }

    fn note_in(&mut self, thread_id: &str, kind: &str, id: &str, labels: Option<&[&str]>) {
        let message = json!({ "id": id, "threadId": thread_id });
        let mut entry = json!({ "message": message });
        if let Some(labels) = labels {
            entry["labelIds"] = json!(labels);
        }
        self.history_id += 1;
        let record =
            json!({ "id": self.history_id.to_string(), "messages": [message], kind: [entry] });
        self.history.push((self.history_id, record));
    }

    fn changes(&self, query: &[(String, String)]) -> Option<Value> {
        let value = |key: &str| query.iter().find(|(k, _)| k == key).map(|(_, v)| &**v);
        let since: u64 = value("startHistoryId").unwrap().parse().unwrap();
        if since < self.oldest_history_id {
            return None;
        }
        let start: usize = value("pageToken").map_or(0, |token| token.parse().unwrap());
        let found = self.history.iter().filter(|(id, _)| *id > since);
        let found: Vec<&Value> = found.map(|(_, record)| record).collect();
        let end = found.len().min(start + self.history_page);
        let mut answer = json!({ "historyId": self.history_id.to_string() });
        if start < end {
            answer["history"] = json!(found[start..end]);
        }
        if end < found.len() {
            answer["nextPageToken"] = json!(end.to_string());
        }
        Some(answer)
    }

    fn label_list(&self) -> Value {
        let own = self.labels.iter().map(|(id, name)| {
            let mut label = json!({ "id": id, "name": name, "type": "user",
                "color": { "textColor": "#ffffff", "backgroundColor": "#16a765" } });
            let fields = self.label_fields.get(id).and_then(Value::as_object);
            for (field, value) in fields.into_iter().flatten() {
                label[field] = value.clone();
            }
            label
        });
        let system = [
            "INBOX", "SENT", "DRAFT", "SPAM", "TRASH", "UNREAD", "STARRED",
        ]
        .into_iter()
        .map(|id| json!({ "id": id, "name": id, "type": "system" }));
        json!({ "labels": system.chain(own).collect::<Vec<_>>() })
    }

    fn label(&self, id: &str) -> Value {
        let mails = self.mails.iter().filter(|m| m.has(id));
        json!({ "id": id, "name": id, "type": "system",
            "messagesTotal": mails.clone().count(),
            "messagesUnread": mails.filter(|m| m.has("UNREAD")).count() })
    }

    fn list(&self, query: &[(String, String)]) -> Value {
        let value = |key: &str| query.iter().find(|(k, _)| k == key).map(|(_, v)| &**v);
        let matches = |mail: &&Mail| {
            let shows_all = value("includeSpamTrash") == Some("true");
            let labels = query.iter().filter(|(key, _)| key == "labelIds");
            let terms = terms(value("q").unwrap_or_default());
            (shows_all || !(mail.has("SPAM") || mail.has("TRASH")))
                && labels.into_iter().all(|(_, label)| mail.has(label))
                && terms.into_iter().all(|term| match term {
                    term if term.starts_with('"') => mail.says(term),
                    "-in:inbox" => !mail.has("INBOX"),
                    "-in:sent" => !mail.has("SENT"),
                    "-in:drafts" => !mail.has("DRAFT"),
                    "has:attachment" => mail.has_attachments,
                    term if let Some(at) = term.strip_prefix("after:") => {
                        mail.at > at.parse::<i64>().unwrap()
                    }
                    _ => panic!("Suche nach {term}"),
                })
        };
        let start: usize = value("pageToken").map_or(0, |token| token.parse().unwrap());
        let size: usize = value("maxResults").unwrap().parse().unwrap();
        let found: Vec<&Mail> = self.mails.iter().rev().filter(matches).collect();
        let page: Vec<Value> = found
            .iter()
            .skip(start)
            .take(size)
            .map(|m| json!({ "id": m.id, "threadId": m.thread_id }))
            .collect();
        // Leere Angaben lässt Gmail weg.
        let mut answer = json!({ "resultSizeEstimate": found.len() });
        if !page.is_empty() {
            answer["messages"] = json!(page);
        }
        if start + size < found.len() {
            answer["nextPageToken"] = json!((start + size).to_string());
        }
        answer
    }

    fn attachment(&self, id: &str, attachment: &str) -> Option<Value> {
        let mut known = self.attachments.iter();
        let (_, _, content) = known.find(|(mail, known, _)| mail == id && known == attachment)?;
        // Anders als am Teil einer Mail steht hier keine `attachmentId`.
        Some(json!({ "size": content.len(), "data": URL_SAFE.encode(content) }))
    }

    /// Ersetzt die Inhalte aus [`file`] durch neue `attachmentId`s.
    fn hide_files(&mut self, id: &str, part: &mut Value) {
        if let Some(content) = part["body"].as_object_mut().unwrap().remove("file") {
            self.attachment_ids += 1;
            let attachment = format!("ANGjdJ-{}", self.attachment_ids);
            let content = serde_json::from_value(content).unwrap();
            part["body"]["attachmentId"] = json!(attachment);
            self.attachments.push((id.to_owned(), attachment, content));
        }
        let parts = part.get_mut("parts").and_then(Value::as_array_mut);
        for part in parts.into_iter().flatten() {
            self.hide_files(id, part);
        }
    }

    fn whole(&mut self, id: &str, mut answer: Value) -> Value {
        let mail = self.mails.iter().find(|m| m.id == id).unwrap();
        let mut payload = mail.payload().unwrap_or_else(|| {
            let text = part(
                "0",
                "text/plain; charset=UTF-8",
                format!("Text von {id}").as_bytes(),
            );
            let mut parts = vec![text];
            if mail.has_attachments {
                let pdf = file("1", "application/pdf; name=\"Rechnung.pdf\"", b"%PDF");
                parts.push(with_header(pdf, "Content-Disposition", "attachment"));
            }
            multipart("", "mixed", &parts)
        });
        self.attachments.retain(|(mail, ..)| mail != id);
        self.hide_files(id, &mut payload);
        self.whole.push(id.to_owned());
        if !names_sender(&payload) {
            let headers = payload["headers"].as_array_mut().unwrap();
            headers.append(answer["payload"]["headers"].as_array_mut().unwrap());
        }
        answer["payload"] = payload;
        answer
    }

    fn mail(&mut self, id: &str, query: &[(String, String)]) -> Option<Value> {
        let format = query.iter().find(|(key, _)| key == "format");
        let format = format.map(|(_, format)| format.as_str());
        let mail = self.mails.iter().find(|m| m.id == id)?;
        if format == Some("raw") {
            return Some(json!({
                "id": id,
                "threadId": mail.thread_id,
                "labelIds": mail.labels,
                "raw": URL_SAFE.encode(&mail.raw),
            }));
        }
        if format == Some("minimal") {
            return Some(json!({ "id": id, "threadId": mail.thread_id, "labelIds": mail.labels }));
        }
        let mut answer = json!({
            "id": id,
            "threadId": mail.thread_id,
            "labelIds": mail.labels,
            "snippet": format!("Anfang von {id}"),
            "internalDate": format!("{}000", mail.at),
            "payload": { "mimeType": "text/plain", "headers": [
                { "name": "From", "value": "Jana Beispiel <jana@example.org>" },
                { "name": "Subject", "value": format!("Rechnung {id}") },
            ]},
        });
        if let Some(payload) = mail.payload().filter(names_sender) {
            answer["payload"]["headers"] = payload["headers"].clone();
        }
        match format {
            Some("full") => Some(self.whole(id, answer)),
            Some("metadata") => Some(answer),
            _ => panic!("Format {format:?}"),
        }
    }
}

impl Mail {
    fn payload(&self) -> Option<Value> {
        let read = || {
            let message = MessageParser::new().parse(&self.raw)?;
            Some(payload_of(&message.root().root_part(), String::new()))
        };
        self.payload.clone().or_else(read)
    }

    fn has(&self, label: &str) -> bool {
        self.labels.iter().any(|l| l == label)
    }

    /// Ob die Wörter aus `phrase` so hintereinander in der Mail stehen, als ganze Wörter.
    fn says(&self, phrase: &str) -> bool {
        let words = |text: &str| {
            let text = text.to_lowercase();
            let words = text.split(|c: char| !c.is_alphanumeric());
            let words = words.filter(|word| !word.is_empty()).map(str::to_owned);
            words.collect::<Vec<_>>()
        };
        let phrase = words(phrase);
        let Self { id, text, .. } = self;
        let all = words(&format!(
            "Jana Beispiel jana@example.org Rechnung {id} {text}"
        ));
        all.windows(phrase.len()).any(|found| found == phrase)
    }
}

/// Dieselbe Mail mit einer anderen Message-ID.
fn with_message_id(raw: &[u8], id: &str) -> Vec<u8> {
    let end = raw.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    let header = String::from_utf8_lossy(&raw[..end]);
    let header = header.lines();
    let mut header: Vec<&str> = header
        .filter(|line| !line.to_lowercase().starts_with("message-id:"))
        .collect();
    let own = format!("Message-ID: <{id}>");
    header.push(&own);
    [header.join("\r\n").as_bytes(), &raw[end..]].concat()
}

/// Zerlegt eine Suche. Was in Anführungszeichen steht, bleibt samt ihnen beisammen.
fn terms(query: &str) -> Vec<&str> {
    let mut is_quoted = false;
    let terms = query.split(move |c: char| {
        is_quoted ^= c == '"';
        c.is_whitespace() && !is_quoted
    });
    terms.filter(|term| !term.is_empty()).collect()
}

/// Eine Fehlerantwort von Google mit diesem Grund.
pub(crate) fn refusal(status: u16, reason: &str) -> ResponseTemplate {
    ResponseTemplate::new(status).set_body_json(json!({ "error": {
        "code": status,
        "message": reason,
        "errors": [{ "domain": "global", "reason": reason, "message": reason }],
    }}))
}
