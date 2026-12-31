//! Ein nachgebautes Gmail für Tests, mit erfundenen Mails. Es antwortet wie das echte auf
//! die Anfragen, die Daylane stellt, und merkt sie sich.

use std::sync::{Arc, Mutex, MutexGuard};

use serde_json::{Value, json};
use wiremock::matchers::path_regex;
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

const PREFIX: &str = "/gmail/v1/users/me/";
/// 2026-12-25T09:00:00Z; jede weitere Mail kam eine Minute später.
const FIRST: i64 = 1_798_189_200;

#[derive(Clone)]
pub(crate) struct Gmail(Arc<Mutex<Mailbox>>);

/// Antwort, die an die Stelle der eigentlichen tritt.
type Refusal = Box<dyn Fn(&str) -> Option<ResponseTemplate> + Send>;

pub(crate) struct Mailbox {
    /// ID und Name der eigenen Labels.
    pub(crate) labels: Vec<(String, String)>,
    /// Die älteste zuerst.
    mails: Vec<Mail>,
    pub(crate) history_id: u64,
    /// Bekommt den Pfad hinter `users/me/`.
    pub(crate) refuse: Option<Refusal>,
    /// Pfade, bei Listen mit ihrer Abfrage.
    requests: Vec<String>,
}

struct Mail {
    id: String,
    labels: Vec<String>,
    has_attachments: bool,
}

impl Gmail {
    /// Ein leeres Postfach auf `server`.
    pub(crate) async fn start(server: &MockServer) -> Self {
        let gmail = Self(Arc::new(Mutex::new(Mailbox {
            labels: Vec::new(),
            mails: Vec::new(),
            history_id: 1_000,
            refuse: None,
            requests: Vec::new(),
        })));
        Mock::given(path_regex(format!("^{PREFIX}")))
            .respond_with(gmail.clone())
            .mount(server)
            .await;
        gmail
    }

    pub(crate) fn mailbox(&self) -> MutexGuard<'_, Mailbox> {
        self.0.lock().unwrap()
    }

    /// Legt eine Mail ins Postfach, neuer als alle bisherigen.
    pub(crate) fn add(&self, id: &str, labels: &[&str]) {
        self.mailbox().mails.push(Mail {
            id: id.to_owned(),
            labels: labels.iter().map(|l| (*l).to_owned()).collect(),
            has_attachments: false,
        });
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

    /// Was seit dem letzten Aufruf gefragt wurde.
    pub(crate) fn take_requests(&self) -> Vec<String> {
        std::mem::take(&mut self.mailbox().requests)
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
        assert_eq!(request.method.as_str(), "GET", "Daylane liest nur");
        let auth = request.headers["authorization"].to_str().unwrap();
        assert!(auth.starts_with("Bearer "), "{auth}");
        let path = request.url.path().strip_prefix(PREFIX).unwrap();
        let query: Vec<(String, String)> = request.url.query_pairs().into_owned().collect();
        let mut mailbox = self.mailbox();
        let noted = match request.url.query() {
            Some(query) if path == "messages" => format!("{path}?{query}"),
            _ => path.to_owned(),
        };
        mailbox.requests.push(noted);
        let refused = mailbox.refuse.as_ref().and_then(|refuse| refuse(path));
        refused.unwrap_or_else(|| mailbox.answer(path, &query))
    }
}

impl Mailbox {
    fn answer(&self, path: &str, query: &[(String, String)]) -> ResponseTemplate {
        let body = match path.split_once('/') {
            None if path == "profile" => Some(json!({
                "emailAddress": "jana@example.org",
                "historyId": self.history_id.to_string(),
            })),
            None if path == "labels" => Some(self.label_list()),
            None if path == "messages" => Some(self.list(query)),
            Some(("labels", id)) => Some(self.label(id)),
            Some(("messages", id)) => self.metadata(id, query),
            _ => panic!("Anfrage an {path}"),
        };
        match body {
            Some(body) => ResponseTemplate::new(200).set_body_json(body),
            None => refusal(404, "notFound"),
        }
    }

    fn label_list(&self) -> Value {
        let own = self.labels.iter().map(|(id, name)| {
            json!({ "id": id, "name": name, "type": "user",
                "color": { "textColor": "#ffffff", "backgroundColor": "#16a765" } })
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
            let terms = value("q").unwrap_or_default().split_whitespace();
            (shows_all || !(mail.has("SPAM") || mail.has("TRASH")))
                && labels.into_iter().all(|(_, label)| mail.has(label))
                && terms.into_iter().all(|term| match term {
                    "-in:inbox" => !mail.has("INBOX"),
                    "-in:sent" => !mail.has("SENT"),
                    "-in:drafts" => !mail.has("DRAFT"),
                    "has:attachment" => mail.has_attachments,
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
            .map(|m| json!({ "id": m.id, "threadId": format!("t-{}", m.id) }))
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

    fn metadata(&self, id: &str, query: &[(String, String)]) -> Option<Value> {
        assert!(query.contains(&("format".into(), "metadata".into())));
        let position = self.mails.iter().position(|m| m.id == id)?;
        let at = FIRST + 60 * i64::try_from(position).unwrap();
        Some(json!({
            "id": id,
            "threadId": format!("t-{id}"),
            "labelIds": self.mails[position].labels,
            "snippet": format!("Anfang von {id}"),
            "internalDate": format!("{at}000"),
            "payload": { "mimeType": "text/plain", "headers": [
                { "name": "From", "value": "Jana Beispiel <jana@example.org>" },
                { "name": "Subject", "value": format!("Rechnung {id}") },
            ]},
        }))
    }
}

impl Mail {
    fn has(&self, label: &str) -> bool {
        self.labels.iter().any(|l| l == label)
    }
}

/// Eine Fehlerantwort von Google mit diesem Grund.
pub(crate) fn refusal(status: u16, reason: &str) -> ResponseTemplate {
    ResponseTemplate::new(status).set_body_json(json!({ "error": {
        "code": status,
        "message": reason,
        "errors": [{ "domain": "global", "reason": reason, "message": reason }],
    }}))
}
