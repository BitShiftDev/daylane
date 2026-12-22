//! Regeln vorschlagen: Wer Mails eines Absenders immer wieder gleich
//! wegräumt, bekommt dafür eine Regel angeboten.
//!
//! Grundlage ist nur, was jemand in Daylane von Hand aus dem Posteingang
//! wegräumt; das bleibt in der lokalen Datenbank. Jede Aktion zählt je
//! Absender einmal, auch bei einer ganzen Konversation. Was Regeln selbst
//! tun, geht nicht über diesen Weg.

use std::collections::{HashMap, HashSet};

use serde::Serialize;

use super::rules::rule_targets;
use crate::db::{self, Db, Filing};
use crate::model::{MailAction, Message, Recipient};
use crate::rules::{Rule, Targets};
use crate::senders::looks_like_person;

/// So oft hintereinander muss ein Absender im selben eigenen Ordner landen.
const FILED: usize = 3;
/// So oft hintereinander ungelesen im Archiv oder Papierkorb. Dorthin kommt
/// fast alles irgendwann, deshalb zählt es strenger.
const CLEARED: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Place {
    Move,
    Archive,
    Trash,
}

/// Eine Regel, die sich lohnen könnte.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion {
    pub address: String,
    pub name: Option<String>,
    pub place: Place,
    /// Zielordner, auch bei Archiv und Papierkorb.
    pub folder_id: String,
    /// So oft hintereinander kam das zuletzt vor.
    pub count: usize,
}

/// Merkt sich, was eine von Hand ausgelöste Aktion wegräumt. `messages` sind
/// die Mails, wie sie davor waren. Zurück in den Posteingang nimmt den
/// letzten Eintrag des Absenders weg; so zählt „Rückgängig“ nicht mit.
pub async fn remember(
    db: &Db,
    account_id: &str,
    own_address: &str,
    messages: &[Message],
    action: &MailAction,
) -> sqlx::Result<()> {
    let entries = db::list_folder_entries(db, account_id).await?;
    let role = |name: &str| {
        entries
            .iter()
            .find(|e| e.well_known_name.as_deref() == Some(name))
            .map(|e| e.folder.id.as_str())
    };
    let destination = match action {
        MailAction::Archive => role("archive"),
        MailAction::Delete => role("deleteditems"),
        MailAction::Move { folder_id } => Some(folder_id.as_str()),
        _ => None,
    };
    let (Some(destination), Some(inbox)) = (destination, role("inbox")) else {
        return Ok(());
    };
    let mut seen = HashSet::new();
    let mut filings = Vec::new();
    for message in messages {
        let Some(address) = sender_address(message).filter(|a| *a != own_address.to_lowercase())
        else {
            continue;
        };
        let returns = destination == inbox && message.folder_id != inbox;
        let leaves = destination != inbox && message.folder_id == inbox;
        if !(returns || leaves) || !seen.insert(address.clone()) {
            continue;
        }
        if returns {
            db::forget_last_filing(db, account_id, &address).await?;
            continue;
        }
        filings.push(Filing {
            unread: messages
                .iter()
                .filter(|m| sender_address(m).as_ref() == Some(&address))
                .all(|m| m.is_read == Some(false)),
            name: message.from.as_ref().and_then(|f| f.name.clone()),
            folder_id: destination.to_owned(),
            address,
        });
    }
    if filings.is_empty() {
        return Ok(());
    }
    db::insert_filings(db, account_id, &filings).await
}

fn sender_address(message: &Message) -> Option<String> {
    let address = message.from.as_ref()?.address.as_deref()?;
    let address = address.trim().to_lowercase();
    (!address.is_empty()).then_some(address)
}

/// Der Vorschlag zu dem, was zuletzt weggeräumt wurde; höchstens einer.
pub async fn suggest(db: &Db, account_id: &str) -> sqlx::Result<Option<Suggestion>> {
    let filings = db::filings(db, account_id).await?;
    if filings.is_empty() {
        return Ok(None);
    }
    let people = db::sender_groups(db, account_id)
        .await?
        .into_iter()
        .map(|s| (s.address, s.is_person))
        .collect::<HashMap<_, _>>();
    let entries = db::list_folder_entries(db, account_id).await?;
    let unwanted = entries
        .iter()
        .filter(|e| {
            e.well_known_name
                .as_deref()
                .is_some_and(|role| !["archive", "deleteditems"].contains(&role))
        })
        .map(|e| e.folder.id.clone())
        .collect();
    Ok(choose(
        &filings,
        &Habits {
            targets: rule_targets(db, account_id).await?,
            unwanted,
            done_folder: db::done_folder(db, account_id).await?,
            people,
            rules: db::mail_rules(db, account_id).await?,
        },
    ))
}

/// Was die Auswahl außer dem Weggeräumten kennen muss.
struct Habits {
    targets: Targets,
    /// Dorthin schlägt Daylane nichts vor, etwa Junk.
    unwanted: HashSet<String>,
    /// Ordner für Erledigtes in Postfächern ohne Archiv; zählt wie das Archiv.
    done_folder: Option<String>,
    /// Von Hand sortierte Absender.
    people: HashMap<String, bool>,
    rules: Vec<Rule>,
}

/// `filings` neuestes zuerst.
fn choose(filings: &[Filing], habits: &Habits) -> Option<Suggestion> {
    let mut seen = HashSet::new();
    filings
        .iter()
        .filter(|f| seen.insert(f.address.as_str()))
        .find_map(|latest| {
            let own = filings.iter().filter(|f| f.address == latest.address);
            let streak: Vec<&Filing> = own
                .take_while(|f| f.folder_id == latest.folder_id)
                .collect();
            propose(&streak, habits)
        })
}

/// Vorschlag aus gleichen Einträgen desselben Absenders, neuester zuerst.
fn propose(streak: &[&Filing], habits: &Habits) -> Option<Suggestion> {
    let latest = *streak.first()?;
    let folder = Some(&latest.folder_id);
    let place = if folder == habits.targets.archive.as_ref() {
        Place::Archive
    } else if folder == habits.targets.trash.as_ref() {
        Place::Trash
    } else {
        Place::Move
    };
    let cleared = place != Place::Move || folder == habits.done_folder.as_ref();
    let person = habits
        .people
        .get(&latest.address)
        .copied()
        .unwrap_or_else(|| looks_like_person(&latest.address));
    let habit = if cleared {
        // Was jemand liest und dann archiviert, soll weiter ankommen.
        !person && streak.len() >= CLEARED && streak[..CLEARED].iter().all(|f| f.unread)
    } else {
        streak.len() >= FILED
    };
    let sender = Recipient {
        name: latest.name.clone(),
        address: Some(latest.address.clone()),
    };
    let covered = habits.rules.iter().any(|r| {
        r.definition
            .as_ref()
            .is_some_and(|d| d.moves() && d.names_sender(&sender))
    });
    if !habit
        || covered
        || !habits.targets.folders.contains(&latest.folder_id)
        || habits.unwanted.contains(&latest.folder_id)
    {
        return None;
    }
    Some(Suggestion {
        address: latest.address.clone(),
        name: latest.name.clone(),
        place,
        folder_id: latest.folder_id.clone(),
        count: streak.len(),
    })
}

/// Eine gelöschte Regel soll nicht gleich wieder vorgeschlagen werden: Was
/// bisher zu ihren Absendern zählte, zählt nicht mehr.
pub async fn forget_rule(db: &Db, account_id: &str, rule_id: &str) -> sqlx::Result<()> {
    let rules = db::mail_rules(db, account_id).await?;
    let Some(definition) = rules
        .into_iter()
        .find(|r| r.id == rule_id)
        .and_then(|r| r.definition)
    else {
        return Ok(());
    };
    let filings = db::filings(db, account_id).await?;
    let named: Vec<&str> = filings
        .iter()
        .filter(|f| {
            definition.names_sender(&Recipient {
                name: f.name.clone(),
                address: Some(f.address.clone()),
            })
        })
        .map(|f| f.address.as_str())
        .collect();
    db::forget_filings(db, account_id, &named).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::MailFolder;
    use crate::rules::{Condition, Definition, RuleAction, TextMatch};

    const ACCOUNT: &str = "acc-1";
    const ME: &str = "Alex.Neumann@example.org";
    const SHOP: &str = "bestellung@shop.example";
    const NEWS: &str = "newsletter@shop.example";

    async fn setup() -> Db {
        let db = db::open_in_memory().await;
        db::upsert_account(&db, ACCOUNT, ME, None).await.unwrap();
        let mut conn = db.acquire().await.unwrap();
        for id in ["inbox", "archive", "deleteditems", "junkemail", "f-shop"] {
            let folder = MailFolder {
                id: id.into(),
                display_name: Some(id.into()),
                ..MailFolder::default()
            };
            db::upsert_folder(&mut conn, ACCOUNT, &folder)
                .await
                .unwrap();
        }
        drop(conn);
        for role in ["inbox", "archive", "deleteditems", "junkemail"] {
            db::set_well_known_folder(&db, ACCOUNT, role, role)
                .await
                .unwrap();
        }
        db
    }

    fn mail(address: &str, folder: &str, is_read: bool) -> Message {
        Message {
            id: format!("{address}-{folder}"),
            folder_id: folder.into(),
            from: Some(Recipient {
                name: Some("Shop".into()),
                address: Some(address.into()),
            }),
            is_read: Some(is_read),
            ..Message::default()
        }
    }

    fn to(folder: &str) -> MailAction {
        MailAction::Move {
            folder_id: folder.into(),
        }
    }

    async fn file(db: &Db, address: &str, times: usize, action: &MailAction, is_read: bool) {
        for _ in 0..times {
            let mails = [mail(address, "inbox", is_read)];
            remember(db, ACCOUNT, ME, &mails, action).await.unwrap();
        }
    }

    async fn suggested(db: &Db) -> Option<(String, Place, usize)> {
        suggest(db, ACCOUNT)
            .await
            .unwrap()
            .map(|s| (s.address, s.place, s.count))
    }

    fn from_rule(matching: TextMatch, value: &str) -> Definition {
        Definition {
            version: 1,
            when: Condition::From {
                matching,
                values: vec![value.into()],
            },
            actions: vec![RuleAction::Move {
                folder_id: "f-shop".into(),
            }],
            stop: false,
            wait: None,
        }
    }

    #[tokio::test]
    async fn suggests_after_three_moves_to_the_same_folder() {
        let db = setup().await;
        file(&db, SHOP, 2, &to("f-shop"), true).await;
        assert_eq!(suggested(&db).await, None);
        // Groß und klein geschrieben ist es derselbe Absender.
        file(&db, "Bestellung@Shop.example", 1, &to("f-shop"), true).await;
        assert_eq!(suggested(&db).await, Some((SHOP.into(), Place::Move, 3)));
    }

    #[tokio::test]
    async fn one_action_counts_once_per_sender() {
        let db = setup().await;
        let thread = [
            mail(SHOP, "inbox", true),
            mail(SHOP, "inbox", true),
            mail(SHOP, "inbox", true),
            mail("alex.neumann@example.org", "inbox", true),
        ];
        remember(&db, ACCOUNT, ME, &thread, &to("f-shop"))
            .await
            .unwrap();
        let filings = db::filings(&db, ACCOUNT).await.unwrap();
        assert_eq!(filings.len(), 1);
        assert_eq!(filings[0].address, SHOP);
    }

    #[tokio::test]
    async fn another_folder_breaks_the_habit() {
        let db = setup().await;
        file(&db, SHOP, 3, &to("f-shop"), true).await;
        file(&db, SHOP, 1, &MailAction::Archive, true).await;
        assert_eq!(suggested(&db).await, None);
    }

    #[tokio::test]
    async fn undo_and_mails_outside_the_inbox_do_not_count() {
        let db = setup().await;
        file(&db, SHOP, 3, &to("f-shop"), true).await;
        remember(
            &db,
            ACCOUNT,
            ME,
            &[mail(SHOP, "f-shop", true)],
            &to("inbox"),
        )
        .await
        .unwrap();
        assert_eq!(suggested(&db).await, None);
        remember(
            &db,
            ACCOUNT,
            ME,
            &[mail(SHOP, "archive", true)],
            &to("f-shop"),
        )
        .await
        .unwrap();
        assert_eq!(suggested(&db).await, None);
    }

    #[tokio::test]
    async fn clearing_away_counts_only_for_unread_automatic_mail() {
        let db = setup().await;
        file(&db, "anna@example.org", 5, &MailAction::Delete, false).await;
        file(&db, "news@example.org", 5, &MailAction::Archive, true).await;
        file(&db, NEWS, 4, &MailAction::Delete, false).await;
        assert_eq!(suggested(&db).await, None);
        file(&db, NEWS, 1, &MailAction::Delete, false).await;
        assert_eq!(suggested(&db).await, Some((NEWS.into(), Place::Trash, 5)));
        // Von Hand zu den Menschen sortiert.
        db::set_sender_group(&db, ACCOUNT, NEWS, true)
            .await
            .unwrap();
        assert_eq!(suggested(&db).await, None);
    }

    #[tokio::test]
    async fn never_suggests_junk_or_vanished_folders() {
        let db = setup().await;
        file(&db, SHOP, 3, &to("junkemail"), true).await;
        file(&db, NEWS, 3, &to("f-weg"), true).await;
        assert_eq!(suggested(&db).await, None);
    }

    #[tokio::test]
    async fn existing_rules_and_declined_senders_are_left_alone() {
        let db = setup().await;
        file(&db, SHOP, 3, &to("f-shop"), true).await;
        file(&db, NEWS, 3, &to("f-shop"), true).await;
        let named = from_rule(TextMatch::Equals, NEWS);
        db::insert_mail_rule(&db, ACCOUNT, "r-1", "Newsletter", &named)
            .await
            .unwrap();
        assert_eq!(suggested(&db).await, Some((SHOP.into(), Place::Move, 3)));
        db::decline_suggestion(&db, ACCOUNT, "Bestellung@shop.example")
            .await
            .unwrap();
        assert_eq!(suggested(&db).await, None);
        // Auch später nicht wieder.
        file(&db, SHOP, 3, &to("f-shop"), true).await;
        assert_eq!(suggested(&db).await, None);
    }

    #[tokio::test]
    async fn a_deleted_rule_starts_over() {
        let db = setup().await;
        file(&db, SHOP, 3, &to("f-shop"), true).await;
        let domain = from_rule(TextMatch::Domain, "shop.example");
        db::insert_mail_rule(&db, ACCOUNT, "r-1", "Shop", &domain)
            .await
            .unwrap();
        forget_rule(&db, ACCOUNT, "r-1").await.unwrap();
        db::delete_mail_rule(&db, ACCOUNT, "r-1").await.unwrap();
        assert_eq!(suggested(&db).await, None);
        file(&db, SHOP, 3, &to("f-shop"), true).await;
        assert!(suggested(&db).await.is_some());
    }

    #[tokio::test]
    async fn finds_the_folder_a_sender_usually_ends_up_in() {
        let db = setup().await;
        let mut conn = db.acquire().await.unwrap();
        for (n, folder) in ["archive", "archive", "f-shop", "inbox"].iter().enumerate() {
            let mail = Message {
                id: format!("m-{n}"),
                ..mail("Bestellung@Shop.example", folder, true)
            };
            db::upsert_message(&mut conn, ACCOUNT, &mail).await.unwrap();
        }
        drop(conn);
        let usual = async |address| db::usual_folder(&db, ACCOUNT, address).await.unwrap();
        assert_eq!(usual(SHOP).await.as_deref(), Some("f-shop"));
        assert_eq!(usual(NEWS).await, None);
    }

    #[tokio::test]
    async fn clearing_forgets_everything_filed() {
        let db = setup().await;
        file(&db, SHOP, 3, &to("f-shop"), true).await;
        db::clear_filings(&db).await.unwrap();
        assert_eq!(suggested(&db).await, None);
    }
}
