//! Adressvorschläge für die Empfängerfelder: aus Kontakten und aus den
//! Mails, die das Konto geschrieben und bekommen hat, auf Wunsch auch aus
//! `/me/people` beim Anbieter.
//!
//! Lokal entscheidet der Volltextindex, welche Kontakte und Mails in Frage
//! kommen; welche Adresse wirklich passt, prüft `Matcher`: Jedes getippte
//! Wort muss ein Wort aus Name oder Adresse beginnen, ohne Rücksicht auf
//! Groß- und Kleinschreibung und Akzente. Die Reihenfolge ergibt sich aus
//! `score`: Wem man oft schreibt, der steht oben, Kontakte vor bloßen
//! Absendern.

use std::collections::HashMap;
use std::sync::atomic::Ordering;

use serde::Serialize;
use tauri::State;

use super::contacts::contact_name;
use super::{AppState, CommandResult};
use crate::db::{self, AddressUse};
use crate::model::{Contact, Recipient};
use crate::provider::{ContactsProvider, Provider, ProviderError};
use crate::sync::outbox::is_plausible_address;
use crate::text::fold;

/// So viele Vorschläge, wenn die Oberfläche nichts anderes verlangt.
const DEFAULT_LIMIT: usize = 8;
const MAX_LIMIT: usize = 20;
/// So viele Kontakte bzw. Mails liest eine Abfrage höchstens.
const CONTACT_CANDIDATES: i64 = 50;
const MESSAGE_CANDIDATES: i64 = 1000;
/// Mehr Mails an oder von einer Adresse zählen nicht mehr extra.
const MAX_COUNTED: u32 = 20;

/// Woher ein Vorschlag kommt; die Oberfläche zeigt es als kleines Symbol.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SuggestionSource {
    /// Ein gespeicherter Kontakt, ob man ihm schon geschrieben hat oder nicht.
    Contact,
    /// Kein Kontakt, aber jemand aus den eigenen Mails.
    Recent,
    /// Vom Anbieter (`/me/people`).
    Directory,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecipientSuggestion {
    /// Anzeigename; `None`, wenn keiner bekannt ist.
    name: Option<String>,
    address: String,
    source: SuggestionSource,
}

/// Vorschläge aus Kontakten und Mails für das, was gerade getippt wird,
/// beste zuerst. In einem geteilten Postfach sind es die Kontakte des Kontos
/// und die Mails des Postfachs. Ohne Netz; leer, wenn `query` kein Wort enthält.
#[tauri::command]
pub async fn suggest_recipients(
    state: State<'_, AppState>,
    account_id: String,
    query: String,
    limit: Option<usize>,
) -> CommandResult<Vec<RecipientSuggestion>> {
    let account = state.account(&account_id)?;
    let account_id = account.id();
    let (Some(fts), Some(matcher)) = (db::fts_query(&query), Matcher::new(&query)) else {
        return Ok(Vec::new());
    };
    let own = db::own_address(&state.db, account_id).await?;
    let contacts =
        db::suggest_contacts(&state.db, account.person_id(), &fts, CONTACT_CANDIDATES).await?;
    let uses = db::address_uses(&state.db, account_id, &own, &fts, MESSAGE_CANDIDATES).await?;
    Ok(rank(&matcher, &own, &contacts, &uses, clamp(limit)))
}

/// Vorschläge vom Anbieter (`/me/people`). Leer, solange `people` in
/// `config.json` nicht eingeschaltet ist oder der Anbieter den Zugriff
/// verweigert; das merkt sich die App bis zum nächsten Start.
#[tauri::command]
pub async fn suggest_people(
    state: State<'_, AppState>,
    account_id: String,
    query: String,
    limit: Option<usize>,
) -> CommandResult<Vec<RecipientSuggestion>> {
    // Ein geteiltes Postfach hat kein eigenes Verzeichnis; es fragt das Konto.
    let account = state.account(&account_id)?;
    let account = state.person(account.person_id())?;
    if !account.session()?.config().people || account.people_denied.load(Ordering::Relaxed) {
        return Ok(Vec::new());
    }
    if Matcher::new(&query).is_none() {
        return Ok(Vec::new());
    }
    let client = account.graph()?;
    let Some(contacts) = client.contacts() else {
        return Ok(Vec::new());
    };
    let found = match contacts.search_people(&query).await {
        Ok(found) => found,
        // Ohne `People.Read` (nicht zugestimmt, von der IT gesperrt) oder
        // ohne Postfach beim Anbieter: nicht bei jedem Tastendruck erneut fragen.
        Err(ProviderError::Unauthorized(_) | ProviderError::Forbidden(_)) => {
            account.people_denied.store(true, Ordering::Relaxed);
            return Ok(Vec::new());
        }
        Err(e) => return Err(e.into()),
    };
    let own = fold(&db::own_address(&state.db, account.id()).await?);
    Ok(directory(found, &own, clamp(limit)))
}

fn clamp(limit: Option<usize>) -> usize {
    limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT)
}

/// Prüft, ob Name oder Adresse zu den getippten Wörtern passen.
struct Matcher {
    /// Getippte Wörter, gefaltet (siehe `fold`).
    words: Vec<String>,
    /// Die ganze Eingabe, gefaltet; passt auch als Anfang einer Adresse.
    whole: String,
}

impl Matcher {
    /// `None`, wenn `query` kein Wort enthält.
    fn new(query: &str) -> Option<Self> {
        let whole = fold(query.trim());
        let words: Vec<String> = words(&whole).map(str::to_owned).collect();
        (!words.is_empty()).then_some(Self { words, whole })
    }

    fn matches(&self, texts: &[Option<&str>]) -> bool {
        let folded: Vec<String> = texts.iter().flatten().map(|t| fold(t)).collect();
        folded.iter().any(|t| t.starts_with(&self.whole))
            || self.words.iter().all(|typed| {
                folded
                    .iter()
                    .flat_map(|t| words(t))
                    .any(|w| w.starts_with(typed.as_str()))
            })
    }
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
}

/// Adressen, von denen keine Antwort zu erwarten ist. Sie werden nur
/// vorgeschlagen, wenn man ihnen selbst geschrieben hat oder sie Kontakte sind.
fn is_automated(address: &str) -> bool {
    let local: String = address
        .split('@')
        .next()
        .unwrap_or_default()
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_ascii_lowercase();
    local.starts_with("noreply")
        || local.starts_with("donotreply")
        || matches!(
            local.as_str(),
            "mailerdaemon" | "postmaster" | "bounce" | "bounces" | "notification" | "notifications"
        )
}

#[derive(Debug, Default)]
struct Candidate {
    address: String,
    name: Option<String>,
    contact: bool,
    sent: u32,
    received: u32,
    last_at: Option<String>,
}

impl Candidate {
    fn score(&self) -> u32 {
        u32::from(self.contact) * 20
            + 10 * self.sent.min(MAX_COUNTED)
            + self.received.min(MAX_COUNTED)
    }
}

/// Führt Kontakte und Adressen aus Mails zu Vorschlägen zusammen, eine je
/// Adresse (ohne Rücksicht auf Groß- und Kleinschreibung), beste zuerst.
/// `uses` ist nach Datum absteigend sortiert; der neueste Name gilt.
fn rank(
    matcher: &Matcher,
    own_address: &str,
    contacts: &[Contact],
    uses: &[AddressUse],
    limit: usize,
) -> Vec<RecipientSuggestion> {
    let own = fold(own_address);
    let mut found: HashMap<String, Candidate> = HashMap::new();

    for contact in contacts {
        let name = contact_name(contact);
        for email in contact.email_addresses.iter().flatten() {
            let Some(address) = email.address.as_deref().map(str::trim) else {
                continue;
            };
            let key = fold(address);
            if key == own || !is_plausible_address(Some(address)) {
                continue;
            }
            let texts = [
                name.as_deref(),
                contact.given_name.as_deref(),
                contact.middle_name.as_deref(),
                contact.surname.as_deref(),
                contact.nick_name.as_deref(),
                contact.file_as.as_deref(),
                email.name.as_deref(),
                Some(address),
            ];
            if !matcher.matches(&texts) {
                continue;
            }
            let candidate = found.entry(key).or_insert_with(|| Candidate {
                address: address.to_owned(),
                ..Candidate::default()
            });
            candidate.contact = true;
            candidate.name = candidate
                .name
                .take()
                .or_else(|| name.clone())
                .or_else(|| email.name.clone());
        }
    }

    for usage in uses {
        let key = fold(&usage.address);
        if key == own
            || !is_plausible_address(Some(&usage.address))
            || !matcher.matches(&[usage.name.as_deref(), Some(&usage.address)])
        {
            continue;
        }
        let candidate = found.entry(key).or_insert_with(|| Candidate {
            address: usage.address.clone(),
            ..Candidate::default()
        });
        if usage.sent {
            candidate.sent += 1;
        } else {
            candidate.received += 1;
        }
        if candidate.name.is_none() {
            candidate.name = usage.name.clone();
        }
        if candidate.last_at < usage.at {
            candidate.last_at = usage.at.clone();
        }
    }

    let mut ranked: Vec<Candidate> = found
        .into_values()
        .filter(|c| c.contact || c.sent > 0 || !is_automated(&c.address))
        .collect();
    ranked.sort_by(|a, b| {
        b.score()
            .cmp(&a.score())
            .then_with(|| b.last_at.cmp(&a.last_at))
            .then_with(|| sort_name(a).cmp(&sort_name(b)))
    });
    ranked
        .into_iter()
        .take(limit)
        .map(|c| RecipientSuggestion {
            source: if c.contact {
                SuggestionSource::Contact
            } else {
                SuggestionSource::Recent
            },
            name: c
                .name
                .filter(|n| !n.trim().is_empty() && !n.trim().eq_ignore_ascii_case(&c.address)),
            address: c.address,
        })
        .collect()
}

fn sort_name(c: &Candidate) -> String {
    fold(c.name.as_deref().unwrap_or(&c.address))
}

/// Vorschläge vom Anbieter ohne Doppelte, ohne die eigene und ohne
/// unbrauchbare Adressen, in der Reihenfolge des Anbieters.
fn directory(found: Vec<Recipient>, own: &str, limit: usize) -> Vec<RecipientSuggestion> {
    let mut seen = std::collections::HashSet::new();
    found
        .into_iter()
        .filter_map(|r| {
            let address = r.address?.trim().to_owned();
            let key = fold(&address);
            (key != own && is_plausible_address(Some(&address)) && seen.insert(key)).then(|| {
                RecipientSuggestion {
                    name: r.name.filter(|n| !n.eq_ignore_ascii_case(&address)),
                    address,
                    source: SuggestionSource::Directory,
                }
            })
        })
        .take(limit)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ME: &str = "alex@example.org";

    fn matcher(query: &str) -> Matcher {
        Matcher::new(query).unwrap()
    }

    fn email(name: Option<&str>, address: &str) -> Recipient {
        Recipient {
            name: name.map(str::to_owned),
            address: Some(address.into()),
        }
    }

    fn contact(id: &str, name: &str, emails: &[&str]) -> Contact {
        Contact {
            id: id.into(),
            display_name: Some(name.into()),
            email_addresses: Some(emails.iter().map(|a| email(None, a)).collect()),
            ..Contact::default()
        }
    }

    fn used(address: &str, name: Option<&str>, at: &str, sent: bool) -> AddressUse {
        AddressUse {
            address: address.into(),
            name: name.map(str::to_owned),
            at: Some(at.into()),
            sent,
        }
    }

    fn addresses(list: &[RecipientSuggestion]) -> Vec<&str> {
        list.iter().map(|s| s.address.as_str()).collect()
    }

    #[test]
    fn matcher_needs_every_word_as_word_start() {
        let m = matcher("ann ber");
        assert!(m.matches(&[Some("Anna Berger"), Some("a.berger@firma.example")]));
        assert!(!m.matches(&[Some("Anna Schmidt"), Some("anna@firma.example")]));
        // Mitten im Wort zählt nicht.
        assert!(!matcher("erger").matches(&[Some("Anna Berger")]));
        // Akzente und Großschreibung sind egal, in beide Richtungen.
        assert!(matcher("rene mul").matches(&[Some("Renée Müller")]));
        assert!(matcher("Renée").matches(&[Some("RENEE")]));
        // Der Anfang einer Adresse passt auch mit Punkt und @.
        assert!(matcher("a.berger@fi").matches(&[None, Some("a.berger@firma.example")]));
        assert!(Matcher::new(" .,@ ").is_none());
    }

    #[test]
    fn frequent_recipients_come_first_then_contacts_then_senders() {
        let contacts = [contact("ct-1", "Anna Berger", &["anna@firma.example"])];
        let uses = [
            used(
                "andreas@kunde.example",
                Some("Andreas Vogt"),
                "2026-12-05T10:00:00Z",
                true,
            ),
            used(
                "andreas@kunde.example",
                Some("Andreas Vogt"),
                "2026-12-01T10:00:00Z",
                true,
            ),
            used(
                "anke@verein.example",
                Some("Anke Roth"),
                "2026-12-06T10:00:00Z",
                false,
            ),
            used(
                "anna@firma.example",
                Some("A. Berger"),
                "2026-11-20T10:00:00Z",
                true,
            ),
        ];
        let ranked = rank(&matcher("an"), ME, &contacts, &uses, 8);
        // Anna: Kontakt (20) + einmal geschrieben (10); Andreas: zweimal
        // geschrieben (20); Anke: einmal bekommen (1).
        assert_eq!(
            addresses(&ranked),
            [
                "anna@firma.example",
                "andreas@kunde.example",
                "anke@verein.example"
            ]
        );
        assert_eq!(ranked[0].name.as_deref(), Some("Anna Berger"));
        assert_eq!(ranked[0].source, SuggestionSource::Contact);
        assert_eq!(ranked[1].source, SuggestionSource::Recent);
        assert_eq!(rank(&matcher("an"), ME, &contacts, &uses, 2).len(), 2);
    }

    #[test]
    fn ties_go_to_the_more_recent_then_by_name() {
        let uses = [
            used("ben@b.example", Some("Ben"), "2026-12-02T00:00:00Z", false),
            used("bea@b.example", Some("Bea"), "2026-12-01T00:00:00Z", false),
            used("bob@b.example", Some("Bob"), "2026-12-01T00:00:00Z", false),
        ];
        let ranked = rank(&matcher("b"), ME, &[], &uses, 8);
        assert_eq!(
            addresses(&ranked),
            ["ben@b.example", "bea@b.example", "bob@b.example"]
        );
    }

    #[test]
    fn only_the_matching_address_of_a_contact() {
        let mut c = contact(
            "ct-1",
            "Jana Weiß",
            &["jana@privat.example", "j.weiss@firma.example"],
        );
        c.given_name = Some("Jana".into());
        c.surname = Some("Weiß".into());
        let by_name = rank(&matcher("jana"), ME, std::slice::from_ref(&c), &[], 8);
        assert_eq!(by_name.len(), 2);
        let by_address = rank(&matcher("firma"), ME, &[c], &[], 8);
        assert_eq!(addresses(&by_address), ["j.weiss@firma.example"]);
    }

    #[test]
    fn skips_own_address_automated_senders_and_bad_addresses() {
        let uses = [
            used(
                "Alex@Example.org",
                Some("Alex"),
                "2026-12-05T00:00:00Z",
                true,
            ),
            used(
                "no-reply@shop.example",
                Some("Nora Shop"),
                "2026-12-05T00:00:00Z",
                false,
            ),
            used(
                "noreply@ticket.example",
                Some("Nora Tickets"),
                "2026-12-04T00:00:00Z",
                true,
            ),
            used("nora kein mail", Some("Nora"), "2026-12-03T00:00:00Z", true),
            used(
                "nora@verein.example",
                Some("nora@verein.example"),
                "2026-12-02T00:00:00Z",
                false,
            ),
        ];
        let ranked = rank(&matcher("no"), ME, &[], &uses, 8);
        // Wem man selbst geschrieben hat, der bleibt, auch ohne Antwort.
        assert_eq!(
            addresses(&ranked),
            ["noreply@ticket.example", "nora@verein.example"]
        );
        // Ein Name, der nur die Adresse wiederholt, ist keiner.
        assert_eq!(ranked[1].name, None);
        assert!(rank(&matcher("alex"), ME, &[], &uses, 8).is_empty());
    }

    #[test]
    fn same_address_in_other_case_is_one_suggestion() {
        let uses = [
            used(
                "Lea.Brandt@Example.com",
                Some("Lea Brandt"),
                "2026-12-05T00:00:00Z",
                true,
            ),
            used(
                "lea.brandt@example.com",
                None,
                "2026-12-01T00:00:00Z",
                false,
            ),
        ];
        let ranked = rank(&matcher("lea"), ME, &[], &uses, 8);
        assert_eq!(ranked.len(), 1);
        assert_eq!(ranked[0].address, "Lea.Brandt@Example.com");
        assert_eq!(ranked[0].name.as_deref(), Some("Lea Brandt"));
    }

    #[test]
    fn directory_drops_duplicates_own_and_bad_addresses() {
        let found = vec![
            email(Some("Lea Brandt"), "lea.brandt@example.com"),
            email(Some("Lea Brandt"), "LEA.BRANDT@example.com"),
            email(Some("Alex"), "alex@example.org"),
            email(Some("Raum 3"), "kein-mail"),
            email(None, "leo@example.com"),
        ];
        let list = directory(found, &fold(ME), 8);
        assert_eq!(
            addresses(&list),
            ["lea.brandt@example.com", "leo@example.com"]
        );
        assert!(list.iter().all(|s| s.source == SuggestionSource::Directory));
    }

    #[test]
    fn automated_addresses() {
        for a in [
            "noreply@x.de",
            "no-reply@x.de",
            "do_not_reply@x.de",
            "MAILER-DAEMON@x.de",
        ] {
            assert!(is_automated(a), "{a}");
        }
        for a in ["nora@x.de", "info@x.de", "notifications-team@x.de"] {
            assert!(!is_automated(a), "{a}");
        }
    }
}
