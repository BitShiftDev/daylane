//! Mails eines Ordners holen, in Abschnitten und die neuesten zuerst.
//!
//! Gmail erlaubt etwa 300 Mails in der Minute. Der erste Abgleich eines großen Postfachs
//! dauert deshalb lange, und jeder Abschnitt ist ein eigener Lauf (`Next::Later`):
//!
//! 1. Der erste holt die neuesten Mails, damit schnell etwas zu sehen ist.
//! 2. Der zweite liest die Liste zu Ende und vermerkt, was fehlt (`gmail_missing`). Daran
//!    halten sich alle weiteren, auch nach einem Neustart; Gmails Seitenmarken gelten dafür
//!    vielleicht nicht lange genug.
//! 3. Jeder sieht zuerst nach, was inzwischen neu ist, und holt das vor den älteren.
//!
//! Was die Datenbank schon kennt, holt kein Abschnitt noch einmal, auch nicht, wenn es an
//! einem anderen Platz liegt: Eine Mail an sich selbst steht in zwei Listen. Änderungen an
//! bekannten Mails zeigen die Listen nicht.

use std::collections::HashSet;

use serde::Deserialize;
use tokio::task::JoinSet;

use super::http::cost;
use super::places::Place;
use super::{GoogleClient, stored};
use crate::civil::format_utc;
use crate::db::{self, MissingMail};
use crate::mail_header::Header;
use crate::model::{Change, Message, Next, Page};
use crate::provider::ProviderError;
use crate::text::{collapse_whitespace, decode_entities};
use crate::texts;

/// So viele Mails holt ein Abschnitt. Solange er läuft, wartet jeder andere Abgleich.
pub(super) const SECTION: u32 = 50;
/// So viele IDs liefert Gmail höchstens auf einer Seite.
const LIST_PAGE: &str = "500";
/// So viele Anfragen laufen gleichzeitig; zu viele bremst Google.
const PARALLEL: usize = 5;

/// Kosten eines Abschnitts: die Mails und die Suche nach neuen, mit und ohne Anhang.
pub(super) const SECTION_COST: u32 = SECTION * cost::METADATA + 2 * cost::LIST;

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

/// Stand eines Ordners: Bisher sind nur seine neuesten Mails bekannt.
const BEGUN: &str = "begun";
/// Stand eines Ordners: Jede Mail ist gespeichert oder als fehlend vermerkt.
const LISTED: &str = "listed";

/// Der nächste Abschnitt eines Ordners.
pub(super) async fn delta(
    client: &GoogleClient,
    folder_id: &str,
    cursor: Option<&str>,
) -> Result<Page<Message>, ProviderError> {
    let (db, account_id) = (&client.db, client.account_id.as_str());
    let place = Place::of_folder(folder_id)
        .ok_or_else(|| ProviderError::NotFound(texts::folders::gone().to_owned()))?;
    remember_state(client).await?;
    db::tidy_missing_mail(db, account_id, folder_id)
        .await
        .map_err(stored)?;

    let extent = match cursor {
        None => Extent::Newest,
        Some(LISTED) => Extent::UntilKnown,
        Some(_) => Extent::Everything,
    };
    let is_listed = list(client, place, extent).await? || cursor == Some(LISTED);

    let mut wanted = db::next_missing_mail(db, account_id, folder_id, SECTION)
        .await
        .map_err(stored)?;
    // Ältere haben Zeit, bis sie niemanden aufhalten; beim ersten Mal wartet jemand darauf.
    let is_older = wanted.first().is_some_and(|mail| !mail.is_new);
    if is_older && cursor.is_some() && !client.budget.has_spare(SECTION_COST) {
        wanted.clear();
    }
    let changes = fetch(client, wanted).await?;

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

/// Merkt sich vor der ersten Mailliste den Stand des Postfachs. Ab ihm lässt sich später
/// nachholen, was sich während des ersten Abgleichs geändert hat.
async fn remember_state(client: &GoogleClient) -> Result<(), ProviderError> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Profile {
        history_id: String,
    }
    let (db, account_id) = (&client.db, client.account_id.as_str());
    let known = db::gmail_history_id(db, account_id).await.map_err(stored)?;
    if known.is_none() {
        let profile: Profile = client.get(cost::PROFILE, &["profile"], &[]).await?;
        db::set_first_gmail_history_id(db, account_id, &profile.history_id)
            .await
            .map_err(stored)?;
    }
    Ok(())
}

// ---------- Listen ----------

/// Wie weit eine Liste zu lesen ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Extent {
    /// Nur die erste Seite.
    Newest,
    /// Bis zu einer Seite mit bekannten Mails: Darunter ist alles bekannt.
    UntilKnown,
    Everything,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListPage {
    #[serde(default)]
    messages: Vec<Listed>,
    next_page_token: Option<String>,
}

#[derive(Deserialize)]
struct Listed {
    id: String,
}

/// Vermerkt Mails, die in der Liste stehen und noch niemand kennt. Gibt zurück, ob die Liste
/// zu Ende ist.
async fn list(client: &GoogleClient, place: Place, extent: Extent) -> Result<bool, ProviderError> {
    let (db, account_id) = (&client.db, client.account_id.as_str());
    let mut missing: Vec<MissingMail> = Vec::new();
    // Was über der ersten bekannten Mail steht, kam nach dem vorigen Abgleich.
    let mut is_new = extent != Extent::Newest;
    let mut pages = 0;
    let mut token = None;
    loop {
        let page = list_page(client, place, false, token.as_deref()).await?;
        pages += 1;
        let ids: Vec<String> = page.messages.into_iter().map(|m| m.id).collect();
        let known = db::known_gmail_messages(db, account_id, place.id(), &ids)
            .await
            .map_err(stored)?;
        for id in ids {
            if known.contains(&id) {
                is_new = false;
            } else {
                missing.push(MissingMail {
                    id,
                    has_attachments: false,
                    is_new,
                });
            }
        }
        token = page.next_page_token;
        let is_enough = match extent {
            Extent::Newest => true,
            Extent::UntilKnown => !known.is_empty(),
            Extent::Everything => false,
        };
        if token.is_none() || is_enough {
            break;
        }
    }
    if !missing.is_empty() {
        let with_attachments = with_attachments(client, place, pages).await?;
        for mail in &mut missing {
            mail.has_attachments = with_attachments.contains(&mail.id);
        }
        db::add_missing_mail(db, account_id, place.id(), &missing)
            .await
            .map_err(stored)?;
    }
    Ok(token.is_none())
}

/// Mails mit Anhang. An der einzelnen Mail stünde das nur, wenn man sie ganz holte. So viele
/// Seiten wie bei der Liste aller Mails reichen immer ebenso weit zurück.
async fn with_attachments(
    client: &GoogleClient,
    place: Place,
    pages: usize,
) -> Result<HashSet<String>, ProviderError> {
    let mut found = HashSet::new();
    let mut token = None;
    for _ in 0..pages {
        let page = list_page(client, place, true, token.as_deref()).await?;
        found.extend(page.messages.into_iter().map(|m| m.id));
        token = page.next_page_token;
        if token.is_none() {
            break;
        }
    }
    Ok(found)
}

async fn list_page(
    client: &GoogleClient,
    place: Place,
    only_with_attachments: bool,
    token: Option<&str>,
) -> Result<ListPage, ProviderError> {
    let mut query = place.list_query();
    let mut search = String::new();
    if only_with_attachments {
        let base = query.iter().position(|(key, _)| *key == "q");
        search = base.map_or(String::new(), |at| format!("{} ", query.remove(at).1));
        search.push_str("has:attachment");
    }
    let mut query: Vec<(&str, &str)> = query;
    if !search.is_empty() {
        query.push(("q", &search));
    }
    query.push(("maxResults", LIST_PAGE));
    query.extend(token.map(|token| ("pageToken", token)));
    client.get(cost::LIST, &["messages"], &query).await
}

// ---------- Mails ----------

/// Holt die Mails, in dieser Reihenfolge. Scheitert es mittendrin, bleibt, was schon da ist;
/// der nächste Abschnitt trifft wieder auf den Fehler, falls es ihn noch gibt.
async fn fetch(
    client: &GoogleClient,
    wanted: Vec<MissingMail>,
) -> Result<Vec<Change<Message>>, ProviderError> {
    let mut waiting = wanted.into_iter().enumerate();
    let mut running = JoinSet::new();
    let mut found: Vec<(usize, Change<Message>)> = Vec::new();
    let mut failure = None;
    loop {
        while failure.is_none()
            && running.len() < PARALLEL
            && let Some((position, mail)) = waiting.next()
        {
            let client = client.clone();
            running.spawn(async move {
                let answer = metadata(&client, &mail.id).await;
                (position, mail, answer)
            });
        }
        let Some(done) = running.join_next().await else {
            break;
        };
        let (position, mail, answer) = done.expect("Anfrage nicht abgebrochen");
        let (db, account_id) = (&client.db, client.account_id.as_str());
        match answer {
            Ok(answer) => {
                let message = answer.into_message(&mail);
                let change = if mail.is_new {
                    Change::Upsert(message)
                } else {
                    Change::Older(message)
                };
                found.push((position, change));
            }
            // Seit der Liste gelöscht.
            Err(ProviderError::NotFound(_)) => db::forget_missing_mail(db, account_id, &mail.id)
                .await
                .map_err(stored)?,
            Err(ProviderError::InvalidResponse(e)) => {
                eprintln!("Daylane: Mail bei Gmail nicht lesbar: {e}");
                db::skip_missing_mail(db, account_id, &mail.id)
                    .await
                    .map_err(stored)?;
            }
            Err(e) => failure = Some(e),
        }
    }
    if let Some(e) = failure
        && found.is_empty()
    {
        return Err(e);
    }
    found.sort_by_key(|(position, _)| *position);
    Ok(found.into_iter().map(|(_, change)| change).collect())
}

async fn metadata(client: &GoogleClient, id: &str) -> Result<Metadata, ProviderError> {
    let mut query = vec![("format", "metadata")];
    query.extend(HEADERS.map(|name| ("metadataHeaders", name)));
    client.get(cost::METADATA, &["messages", id], &query).await
}

/// Eine Mail ohne ihren Text. Gmail lässt leere Angaben weg.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Metadata {
    thread_id: Option<String>,
    #[serde(default)]
    label_ids: Vec<String>,
    #[serde(default)]
    snippet: String,
    /// Millisekunden seit 1970, als Text.
    internal_date: Option<String>,
    #[serde(default)]
    payload: Payload,
}

#[derive(Debug, Default, Deserialize)]
struct Payload {
    #[serde(default)]
    headers: Vec<HeaderLine>,
}

#[derive(Debug, Deserialize)]
struct HeaderLine {
    name: String,
    #[serde(default)]
    value: String,
}

impl Metadata {
    fn into_message(self, mail: &MissingMail) -> Message {
        let has = |label: &str| self.label_ids.iter().any(|l| l == label);
        let received_at = self.internal_date.as_deref().and_then(|ms| {
            let ms: i64 = ms.parse().ok()?;
            Some(format_utc(ms.div_euclid(1000)))
        });
        let mut message = Message {
            id: mail.id.clone(),
            folder_id: Place::of_mail(&self.label_ids).id().to_owned(),
            conversation_id: self.thread_id,
            body_preview: Some(collapse_whitespace(&decode_entities(&self.snippet))),
            received_at,
            is_read: Some(!has("UNREAD")),
            is_draft: Some(has("DRAFT")),
            has_attachments: Some(mail.has_attachments),
            flag_status: Some(
                if has("STARRED") {
                    "flagged"
                } else {
                    "notFlagged"
                }
                .to_owned(),
            ),
            categories: Some(Vec::new()),
            ..Message::default()
        };
        Header::read(raw_headers(&self.payload.headers).as_bytes()).fill(&mut message);
        message.labels = Some(self.label_ids);
        message
    }
}

/// Die Kopfzeilen, wie sie in der Mail stehen. Gmail liefert sie zerlegt.
fn raw_headers(headers: &[HeaderLine]) -> String {
    let mut raw = String::new();
    for HeaderLine { name, value } in headers {
        // Ein Umbruch im Wert begänne sonst eine neue Kopfzeile.
        let value = value.replace(['\r', '\n'], " ");
        raw.push_str(&format!("{name}: {value}\r\n"));
    }
    raw.push_str("\r\n");
    raw
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::model::Recipient;

    fn message(value: serde_json::Value, has_attachments: bool) -> Message {
        let mail = MissingMail {
            id: "m-1".into(),
            has_attachments,
            is_new: false,
        };
        let metadata: Metadata = serde_json::from_value(value).unwrap();
        metadata.into_message(&mail)
    }

    fn person(name: Option<&str>, address: &str) -> Recipient {
        Recipient {
            name: name.map(str::to_owned),
            address: Some(address.to_owned()),
        }
    }

    #[test]
    fn every_field_comes_from_gmail() {
        let labels = ["INBOX", "UNREAD", "STARRED", "IMPORTANT", "Label_3"];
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
