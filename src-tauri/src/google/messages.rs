//! Mails eines Ordners oder eines eigenen Labels holen, in Abschnitten und die neuesten zuerst.
//!
//! Gmail erlaubt etwa 300 Mails in der Minute. Der erste Abgleich eines großen Postfachs
//! dauert deshalb lange, und jeder Abschnitt ist ein eigener Lauf (`Next::Later`):
//!
//! 1. Jeder liest eine Seite der Liste, bis sie zu Ende ist, und vermerkt, was fehlt
//!    (`gmail_missing`). Eine Seite nennt zehnmal so viele Mails, wie ein Abschnitt holt.
//! 2. Danach holt er die nächsten Mails, die vermerkt sind.
//!
//! Die Vermerke überstehen einen Neustart. Wo die Liste gerade steht, weiß nur der Speicher
//! ([`MailList`]), denn Gmails Seitenmarken gelten vielleicht nicht lange. Nach einem Neustart
//! beginnt sie von vorn, und was schon vermerkt ist, zählt nicht noch einmal.
//!
//! Danach fragt niemand mehr nach der Liste: Was neu kommt oder sich ändert, bringt
//! [`super::changes`], und zwar vor jedem Abschnitt. Es achtet auch auf Mails, die in einen
//! Ordner ziehen oder ein Label bekommen, dessen Liste an ihrer Stelle schon vorbei ist.
//!
//! Was die Datenbank schon kennt, holt kein Abschnitt noch einmal, auch nicht, wenn es an
//! einem anderen Platz liegt: Eine Mail an sich selbst steht in zwei Listen.
//!
//! Ein Label ist hier eine Liste wie die eines Ordners. Gespeichert ist eine Mail trotzdem nur
//! einmal, an ihrem Platz; was das Label zeigt, ergibt sich aus `message_label`.

use std::collections::{BTreeSet, HashSet};

use serde::Deserialize;
use tokio::task::JoinSet;

use super::content::{Mail, Payload, raw_headers};
use super::http::cost;
use super::places::{self, Place, set_labels};
use super::{GoogleClient, stored};
use crate::civil::format_utc;
use crate::db::{self, MissingMail};
use crate::mail_header::Header;
use crate::model::{Change, Message, MessageBody, Next, Page};
use crate::provider::ProviderError;
use crate::text::{collapse_whitespace, decode_entities};
use crate::texts;

/// So viele Mails holt ein Abschnitt. Solange er läuft, wartet jeder andere Abgleich.
pub(super) const SECTION: u32 = 50;
/// So viele IDs liefert Gmail höchstens auf einer Seite.
pub(super) const LIST_PAGE: &str = "500";
pub(super) const LIST_PAGE_SIZE: usize = 500;
/// So viele Anfragen laufen gleichzeitig; zu viele bremst Google.
pub(super) const PARALLEL: usize = 5;

/// Kosten eines Abschnitts: die Änderungen, eine Seite der Liste, mit und ohne Anhang, und
/// die Mails.
pub(super) const SECTION_COST: u32 = cost::HISTORY + 2 * cost::LIST + SECTION * cost::METADATA;

/// Kopfzeilen, aus denen der Eintrag in der Liste entsteht.
const HEADERS: [&str; 9] = [
    "Date",
    "From",
    "Sender",
    "To",
    "Cc",
    "Subject",
    "Message-ID",
    "Importance",
    "X-Priority",
];

/// Stand eines Ordners oder Labels: Seine Liste ist noch nicht zu Ende gelesen.
pub(super) const BEGUN: &str = "begun";
/// Stand eines Ordners oder Labels: Jede Mail ist gespeichert oder als fehlend vermerkt.
const LISTED: &str = "listed";

/// Der nächste Abschnitt eines Ordners oder eines eigenen Labels.
pub(super) async fn delta(
    client: &GoogleClient,
    folder_id: &str,
    cursor: Option<&str>,
) -> Result<Page<Message>, ProviderError> {
    let (db, account_id) = (&client.db, client.account_id.as_str());
    let is_label = Place::of_folder(folder_id).is_none();
    if is_label
        && !db::own_label_exists(db, account_id, folder_id)
            .await
            .map_err(stored)?
    {
        return Err(label_gone());
    }
    db::tidy_missing_mail(db, account_id, folder_id)
        .await
        .map_err(stored)?;

    let is_listed = match cursor {
        Some(LISTED) => true,
        _ => {
            if cursor.is_none() {
                client.progress().lists.remove(folder_id);
            }
            match read_on(client, folder_id).await {
                // Vielleicht hat es gerade jemand gelöscht.
                Err(ProviderError::Rejected(_) | ProviderError::NotFound(_))
                    if is_label && !is_at_gmail(client, folder_id).await? =>
                {
                    return Err(label_gone());
                }
                result => result?,
            }
        }
    };

    // Beim ersten Mal wartet jemand darauf. Danach haben ältere Mails Zeit, bis sie niemanden
    // aufhalten.
    let wanted = if cursor.is_none() || client.budget.has_spare(SECTION_COST) {
        db::next_missing_mail(db, account_id, folder_id, SECTION)
            .await
            .map_err(stored)?
    } else {
        Vec::new()
    };
    // Als neu gelten sie nie; das entscheidet [`super::changes`].
    let changes: Vec<_> = fetch(client, wanted)
        .await?
        .into_iter()
        .map(|mail| Change::Older(mail.message))
        .collect();

    let missing = db::count_missing_mail(db, account_id, folder_id)
        .await
        .map_err(stored)?;
    let state = if is_listed { LISTED } else { BEGUN }.to_owned();
    // Gespeichert werden die Mails erst nach dieser Seite; bis dahin gelten sie als fehlend.
    let is_complete = is_listed && missing <= changes.len();
    Ok(Page {
        changes,
        next: if is_complete {
            Next::Done(state)
        } else {
            Next::Later(state)
        },
    })
}

fn label_gone() -> ProviderError {
    ProviderError::NotFound(texts::folders::label_gone().to_owned())
}

/// Ob es das Label bei Gmail noch gibt. Wenn nicht, verschwindet dabei auch hier alles dazu.
async fn is_at_gmail(client: &GoogleClient, label_id: &str) -> Result<bool, ProviderError> {
    let labels = places::fetch_labels(client).await?;
    Ok(labels.iter().any(|label| label.id == label_id))
}

// ---------- Listen ----------

/// Wie weit die Liste eines Ordners oder Labels gelesen ist.
#[derive(Default)]
pub(super) struct MailList {
    /// Marke der nächsten Seite; `None`: die erste.
    next: Option<String>,
    /// Bisher gefundene Mails mit Anhang. An der einzelnen Mail stünde das nur, wenn man sie
    /// ganz holte. Gleich viele Seiten dieser Liste reichen immer mindestens so weit zurück
    /// wie die aller Mails.
    with_attachments: HashSet<String>,
    next_with_attachments: Option<String>,
    has_all_attachments: bool,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ListPage {
    #[serde(default)]
    pub messages: Vec<Listed>,
    pub next_page_token: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Listed {
    pub id: String,
    pub thread_id: Option<String>,
}

/// Liest die nächste Seite einer Liste und vermerkt die Mails darauf, die noch niemand kennt.
/// Gibt zurück, ob die Liste zu Ende ist.
async fn read_on(client: &GoogleClient, folder_id: &str) -> Result<bool, ProviderError> {
    let known = client.progress().lists.remove(folder_id);
    let mut list = known.unwrap_or_default();
    let mut result = list.read_page(client, folder_id).await;
    if list.next.is_some() && matches!(result, Err(ProviderError::Rejected(_))) {
        // Die Marke gilt nicht mehr.
        list = MailList::default();
        result = list.read_page(client, folder_id).await;
    }
    if !matches!(result, Ok(true)) {
        client.progress().lists.insert(folder_id.to_owned(), list);
    }
    result
}

impl MailList {
    /// Scheitert es, steht die Liste danach, wo sie war.
    async fn read_page(
        &mut self,
        client: &GoogleClient,
        folder_id: &str,
    ) -> Result<bool, ProviderError> {
        let (db, account_id) = (&client.db, client.account_id.as_str());
        let query = places::list_query(folder_id);
        let attached = async {
            if self.has_all_attachments {
                return Ok(ListPage::default());
            }
            list_page(client, &query, true, self.next_with_attachments.as_deref()).await
        };
        let listed = list_page(client, &query, false, self.next.as_deref());
        let (page, attached) = tokio::try_join!(listed, attached)?;

        let ids: Vec<String> = page.messages.into_iter().map(|m| m.id).collect();
        let known = db::known_gmail_messages(db, account_id, folder_id, &ids)
            .await
            .map_err(stored)?;
        let attached_ids = attached.messages.into_iter().map(|m| m.id);
        self.with_attachments.extend(attached_ids);
        let missing: Vec<MissingMail> = ids
            .into_iter()
            .filter(|id| !known.contains(id))
            .map(|id| MissingMail {
                has_attachments: Some(self.with_attachments.contains(&id)),
                id,
                is_new: false,
            })
            .collect();
        db::add_missing_mail(db, account_id, folder_id, &missing)
            .await
            .map_err(stored)?;
        self.has_all_attachments |= attached.next_page_token.is_none();
        self.next_with_attachments = attached.next_page_token;
        self.next = page.next_page_token;
        Ok(self.next.is_none())
    }
}

/// Mails mit Anhang auf den ersten `pages` Seiten der Liste, die `query` ergibt.
pub(super) async fn with_attachments(
    client: &GoogleClient,
    query: &[(&str, &str)],
    pages: usize,
) -> Result<HashSet<String>, ProviderError> {
    let mut found = HashSet::new();
    let mut token = None;
    for _ in 0..pages {
        let page = list_page(client, query, true, token.as_deref()).await?;
        found.extend(page.messages.into_iter().map(|m| m.id));
        token = page.next_page_token;
        if token.is_none() {
            break;
        }
    }
    Ok(found)
}

pub(super) async fn list_page(
    client: &GoogleClient,
    query: &[(&str, &str)],
    only_with_attachments: bool,
    token: Option<&str>,
) -> Result<ListPage, ProviderError> {
    let mut query = query.to_vec();
    let mut search = String::new();
    if only_with_attachments {
        let base = query.iter().position(|(key, _)| *key == "q");
        search = base.map_or(String::new(), |at| format!("{} ", query.remove(at).1));
        search.push_str("has:attachment");
    }
    if !search.is_empty() {
        query.push(("q", &search));
    }
    query.push(("maxResults", LIST_PAGE));
    query.extend(token.map(|token| ("pageToken", token)));
    client.get(cost::LIST, &["messages"], &query).await
}

// ---------- Mails ----------

/// Eine geholte Mail.
pub(super) struct Fetched {
    pub message: Message,
    /// Sie kam gerade erst an.
    pub is_new: bool,
    /// Nur, wenn die Mail ganz kam und ihr Text gleich darin stand.
    pub body: Option<MessageBody>,
}

/// Was es kostet, eine Mail zu holen.
pub(super) fn fetch_cost(mail: &MissingMail) -> u32 {
    match mail.has_attachments {
        Some(_) => cost::METADATA,
        None => cost::FULL,
    }
}

/// Holt die Mails, in dieser Reihenfolge. Scheitert es mittendrin, bleibt, was schon da ist;
/// der nächste Abschnitt trifft wieder auf den Fehler, falls es ihn noch gibt.
pub(super) async fn fetch(
    client: &GoogleClient,
    wanted: Vec<MissingMail>,
) -> Result<Vec<Fetched>, ProviderError> {
    match fetch_until_failure(client, wanted).await? {
        (found, Some(e)) if found.is_empty() => Err(e),
        (found, _) => Ok(found),
    }
}

/// Wie [`fetch`], nennt aber auch den Fehler, an dem es mittendrin scheiterte.
pub(super) async fn fetch_until_failure(
    client: &GoogleClient,
    wanted: Vec<MissingMail>,
) -> Result<(Vec<Fetched>, Option<ProviderError>), ProviderError> {
    let mut waiting = wanted.into_iter().enumerate();
    let mut running = JoinSet::new();
    let mut found: Vec<(usize, Fetched)> = Vec::new();
    let mut failure = None;
    loop {
        while failure.is_none()
            && running.len() < PARALLEL
            && let Some((position, mail)) = waiting.next()
        {
            let client = client.clone();
            running.spawn(async move {
                let answer = fetch_one(&client, &mail).await;
                (position, mail, answer)
            });
        }
        let Some(done) = running.join_next().await else {
            break;
        };
        let (position, mail, answer) = done.expect("Anfrage nicht abgebrochen");
        let (db, account_id) = (&client.db, client.account_id.as_str());
        match answer {
            Ok(mail) => found.push((position, mail)),
            // Seit der Liste gelöscht.
            Err(ProviderError::NotFound(_)) => {
                let mut conn = db.acquire().await.map_err(stored)?;
                db::forget_missing_mail(&mut conn, account_id, &mail.id)
                    .await
                    .map_err(stored)?;
            }
            Err(ProviderError::InvalidResponse(e)) => {
                eprintln!("Daylane: Mail bei Gmail nicht lesbar: {e}");
                db::skip_missing_mail(db, account_id, &mail.id)
                    .await
                    .map_err(stored)?;
            }
            Err(e) => failure = Some(e),
        }
    }
    found.sort_by_key(|(position, _)| *position);
    let found = found.into_iter().map(|(_, mail)| mail).collect();
    Ok((found, failure))
}

/// Holt eine Mail: nur ihre Kopfzeilen, wenn schon feststeht, ob sie Anhänge hat, sonst ganz.
async fn fetch_one(client: &GoogleClient, mail: &MissingMail) -> Result<Fetched, ProviderError> {
    let path = ["messages", mail.id.as_str()];
    if mail.has_attachments.is_none() {
        let answer: Result<Answer, _> = client.get(cost::FULL, &path, &[("format", "full")]).await;
        match answer {
            Ok(mut answer) => {
                let payload = std::mem::take(&mut answer.payload);
                let headers = raw_headers(&payload.headers);
                let whole = Mail::new(mail.id.clone(), payload);
                return Ok(Fetched {
                    message: answer.into_message(&mail.id, &headers, whole.has_attachments()),
                    is_new: mail.is_new,
                    body: whole.body_at_hand(),
                });
            }
            // Vielleicht ist nur ihr Aufbau zu verschachtelt. In die Liste gehört sie trotzdem.
            Err(ProviderError::InvalidResponse(_)) => {}
            Err(e) => return Err(e),
        }
    }
    let mut query = vec![("format", "metadata")];
    query.extend(HEADERS.map(|name| ("metadataHeaders", name)));
    let answer: Answer = client.get(cost::METADATA, &path, &query).await?;
    let headers = raw_headers(&answer.payload.headers);
    let has_attachments = mail.has_attachments.unwrap_or_default();
    Ok(Fetched {
        message: answer.into_message(&mail.id, &headers, has_attachments),
        is_new: mail.is_new,
        body: None,
    })
}

/// Eine Mail in der Antwort von Gmail. Leere Angaben lässt es weg.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Answer {
    thread_id: Option<String>,
    #[serde(default)]
    label_ids: BTreeSet<String>,
    #[serde(default)]
    snippet: String,
    /// Millisekunden seit 1970, als Text.
    internal_date: Option<String>,
    #[serde(default)]
    payload: Payload,
}

impl Answer {
    fn into_message(self, id: &str, headers: &str, has_attachments: bool) -> Message {
        let received_at = self.internal_date.as_deref().and_then(|ms| {
            let ms: i64 = ms.parse().ok()?;
            Some(format_utc(ms.div_euclid(1000)))
        });
        let mut message = Message {
            id: id.to_owned(),
            conversation_id: self.thread_id,
            body_preview: Some(collapse_whitespace(&decode_entities(&self.snippet))),
            received_at,
            has_attachments: Some(has_attachments),
            categories: Some(Vec::new()),
            ..Message::default()
        };
        Header::read(headers.as_bytes()).fill(&mut message);
        set_labels(&mut message, self.label_ids);
        message
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::model::Recipient;

    fn message(value: serde_json::Value, has_attachments: bool) -> Message {
        let answer: Answer = serde_json::from_value(value).unwrap();
        let headers = raw_headers(&answer.payload.headers);
        answer.into_message("m-1", &headers, has_attachments)
    }

    fn person(name: Option<&str>, address: &str) -> Recipient {
        Recipient {
            name: name.map(str::to_owned),
            address: Some(address.to_owned()),
        }
    }

    #[test]
    fn every_field_comes_from_gmail() {
        let labels = ["IMPORTANT", "INBOX", "Label_3", "STARRED", "UNREAD"];
        let value = json!({
            "id": "m-1",
            "threadId": "t-1",
            "labelIds": labels,
            "snippet": "Bis  morgen &amp; gr&#252;&#39;ß &lt;dich&gt;",
            "internalDate": "1798189200999",
            "payload": { "headers": [
                { "name": "From", "value": "Jürgen Groß <juergen@example.org>" },
                { "name": "To", "value": "=?utf-8?q?J=C3=B6rg?= <joerg@example.org>,\r\n a@example.org" },
                { "name": "CC", "value": "\"Berg, Anna\" <anna@example.org>" },
                { "name": "Subject", "value": "=?utf-8?q?Gr=C3=BC=C3=9Fe?= aus Köln" },
                { "name": "Date", "value": "Thu, 24 Dec 2026 10:00:00 +0100" },
                { "name": "Message-Id", "value": "<1@example.org>" },
                { "name": "Importance", "value": "High" },
            ]},
        });
        assert_eq!(
            message(value, true),
            Message {
                id: "m-1".into(),
                folder_id: "INBOX".into(),
                conversation_id: Some("t-1".into()),
                internet_message_id: Some("<1@example.org>".into()),
                subject: Some("Grüße aus Köln".into()),
                body_preview: Some("Bis morgen & grü'ß <dich>".into()),
                from: Some(person(Some("Jürgen Groß"), "juergen@example.org")),
                to_recipients: Some(vec![
                    person(Some("Jörg"), "joerg@example.org"),
                    person(None, "a@example.org"),
                ]),
                cc_recipients: Some(vec![person(Some("Berg, Anna"), "anna@example.org")]),
                received_at: Some("2026-12-25T09:00:00Z".into()),
                sent_at: Some("2026-12-24T09:00:00Z".into()),
                is_read: Some(false),
                is_draft: Some(false),
                has_attachments: Some(true),
                importance: Some("high".into()),
                flag_status: Some("flagged".into()),
                categories: Some(vec![]),
                labels: Some(labels.map(str::to_owned).into()),
            }
        );
    }

    #[test]
    fn missing_details_do_not_hurt() {
        let empty = message(json!({ "id": "m-1" }), false);
        assert_eq!(empty.folder_id, "#archive");
        assert_eq!((empty.subject.as_deref(), empty.from), (Some(""), None));
        assert_eq!((empty.is_read, empty.received_at), (Some(true), None));
        assert_eq!(empty.importance.as_deref(), Some("normal"));

        // Gmails eigenes „wichtig“ zählt nicht, und ohne `internalDate` gilt `Date`.
        let draft = json!({
            "labelIds": ["DRAFT", "IMPORTANT"],
            "payload": { "headers": [
                { "name": "Date", "value": "Thu, 24 Dec 2026 10:00:00 +0100" },
            ]},
        });
        let draft = message(draft, false);
        assert_eq!(
            (draft.is_draft, draft.folder_id.as_str()),
            (Some(true), "DRAFT")
        );
        assert_eq!(draft.received_at.as_deref(), Some("2026-12-24T09:00:00Z"));
        assert_eq!(draft.importance.as_deref(), Some("normal"));
        assert_eq!(draft.flag_status.as_deref(), Some("notFlagged"));
    }
}
