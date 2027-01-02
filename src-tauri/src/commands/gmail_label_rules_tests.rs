//! Mail-Regeln, die in einem Gmail-Postfach Labels vergeben oder nach ihnen fragen: Jede passende
//! trägt ihre bei, es geht eine Anfrage hinaus, und „Rückgängig“ nimmt nur, was die Regel selbst
//! gegeben hat. Fehlt ein Label, räumt niemand die Mail weg. Gmail ist nachgebaut (`google::test_server`), die Mails sind erfunden.

use serde_json::json;

use super::gmail_actions_tests::{
    Dice, act, assert_settled, label, own_labels_of, place, refuse_changes, retry, sent, to,
};
use super::gmail_rules_tests::{always, rule, with_rules_on};
use super::gmail_tests::ids;
use super::google_tests::Setup;
use super::*;
use crate::auth::pkce::random_token;
use crate::civil::now_seconds;
use crate::google::test_server::refusal;
use crate::rules::{Condition, Definition, Effect, GroupMode, RuleAction, Step, TextMatch, Wait};
use crate::sync;

fn gives(ids: &[&str]) -> RuleAction {
    RuleAction::Label {
        label_ids: ids.iter().map(|id| (*id).to_owned()).collect(),
    }
}

/// Trifft Mails, deren Betreff und ID das enthalten.
fn about(subject: &str) -> Condition {
    Condition::Subject {
        matching: TextMatch::Contains,
        values: vec![subject.into()],
    }
}

fn has(ids: &[&str]) -> Condition {
    Condition::Label {
        label_ids: ids.iter().map(|id| (*id).to_owned()).collect(),
    }
}

/// Trifft zu, wenn `when` zutrifft und die Mail keines der Labels trägt.
fn unless(when: Condition, ids: &[&str]) -> Condition {
    let without = Condition::Group {
        mode: GroupMode::None,
        items: vec![has(ids)],
    };
    Condition::Group {
        mode: GroupMode::All,
        items: vec![when, without],
    }
}

/// Regel und Labels je Schritt im Verlauf einer Mail; `None` ohne Eintrag.
type Told = Option<Vec<(String, Vec<String>)>>;

fn told(steps: &[(&str, &[&str])]) -> Told {
    let owned = |ids: &[&str]| ids.iter().map(|id| (*id).to_owned()).collect();
    let steps = steps.iter().map(|(rule, ids)| ((*rule).into(), owned(ids)));
    Some(steps.collect())
}

impl Setup {
    /// Ein Postfach mit den Labels `Label_1` bis `Label_<count>` und einer alten Mail.
    async fn with_labels(test: &str, count: usize) -> Self {
        let setup = Self::new(test).await;
        setup.gmail.mailbox().labels = (1..=count)
            .map(|n| (format!("Label_{n}"), format!("Eigenes {n}")))
            .collect();
        setup.gmail.add("alt", &["INBOX"]);
        setup
    }

    /// Der jüngste Eintrag einer Mail, auch wenn es nichts mehr zurückzunehmen gibt.
    async fn last_entry(&self, id: &str) -> Option<(i64, Vec<Step>)> {
        let entry: Option<(i64, String)> = sqlx::query_as(
            "SELECT id, steps FROM rule_log WHERE account_id = ? AND message_id = ?
             ORDER BY id DESC LIMIT 1",
        )
        .bind(&self.id)
        .bind(id)
        .fetch_optional(self.db())
        .await
        .unwrap();
        entry.map(|(id, steps)| (id, serde_json::from_str(&steps).unwrap()))
    }

    async fn told(&self, id: &str) -> Told {
        let (_, steps) = self.last_entry(id).await?;
        Some(steps.into_iter().map(|s| (s.rule_id, s.labels)).collect())
    }

    /// Nimmt zurück, was die Regeln zuletzt mit diesen Mails taten; wie viele es betraf.
    async fn undo(&self, ids: &[&str]) -> usize {
        let mut entries = Vec::new();
        for id in ids {
            entries.push(self.last_entry(id).await.expect(id).0);
        }
        sync::rules::undo(self.db(), &self.id, &entries, random_token)
            .await
            .unwrap()
    }

    /// Lässt alle Regeln über einen Ordner laufen; wie viele Mails sie änderten.
    async fn tidy(&self, run: &str, folder: &str) -> usize {
        let (db, now) = (self.db(), now_seconds());
        let sorter = sync::rules::Sorter::load(db, &self.id, "jana@example.org").await;
        let sorter = sorter.unwrap();
        let found = sync::rules::find_candidates(db, &sorter, folder, now).await;
        let found = found.unwrap().found;
        let ids: Vec<String> = found.into_iter().map(|c| c.message.id).collect();
        db::insert_rule_run(db, &self.id, run, None, folder)
            .await
            .unwrap();
        sync::rules::sort_existing(db, &sorter, folder, run, &ids, now, random_token)
            .await
            .unwrap()
    }
}

// ---------- Vergeben ----------

#[tokio::test]
async fn every_matching_rule_adds_its_labels_in_one_request() {
    let setup = Setup::with_labels("gmail-labelregeln", 3).await;
    let gmail = &setup.gmail;
    let account = setup
        .with_rule(&rule(about("neu"), vec![gives(&["Label_2", "Label_1"])]))
        .await;
    let files = rule(
        about("weg"),
        vec![gives(&["Label_1", "Label_3"]), RuleAction::Archive],
    );
    setup.add_rule("r-2", &files).await;

    gmail.add("neu", &["INBOX", "UNREAD"]);
    // Von einem Filter bei Gmail beschriftet.
    gmail.add("neu-gefiltert", &["INBOX", "Label_1"]);
    gmail.add("neu-fertig", &["INBOX", "Label_1", "Label_2"]);
    gmail.add("neu-weg", &["INBOX", "Label_2"]);
    gmail.add("weg-an-mich", &["INBOX", "SENT"]);
    gmail.add("sonst", &["INBOX"]);
    assert_eq!(account.sync_mail_now().await.unwrap().sorted, 4);

    // Zu sehen ist es sofort.
    assert_eq!(own_labels_of(&setup, "neu").await, ["Label_1", "Label_2"]);
    let (first, second) = ("r-1", "r-2");
    for (id, place_now, expected) in [
        ("neu", "INBOX", told(&[(first, &["Label_2", "Label_1"])])),
        ("neu-gefiltert", "INBOX", told(&[(first, &["Label_2"])])),
        ("neu-fertig", "INBOX", None),
        (
            "neu-weg",
            "#archive",
            told(&[(second, &["Label_3"]), (first, &["Label_1"])]),
        ),
        (
            "weg-an-mich",
            "SENT",
            told(&[(second, &["Label_1", "Label_3"])]),
        ),
        ("sonst", "INBOX", None),
    ] {
        assert_eq!(setup.told(id).await, expected, "{id}");
        assert!(place(&setup, id).await.starts_with(place_now), "{id}");
    }
    let entry = setup.log_of("neu-weg").await.unwrap();
    assert_eq!(entry.steps[0].effects, [Effect::Move, Effect::Label]);

    gmail.take_modified();
    assert_eq!(sent(&account).await, 4);
    let mut requests = gmail.take_modified();
    requests.sort_by(|a, b| a.0.cmp(&b.0));
    let request = |id: &str, add: &[&str], remove: &[&str]| {
        let mut change = json!({});
        for (field, labels) in [("addLabelIds", add), ("removeLabelIds", remove)] {
            if !labels.is_empty() {
                change[field] = json!(labels);
            }
        }
        (id.to_owned(), change)
    };
    assert_eq!(
        requests,
        [
            request("neu", &["Label_2", "Label_1"], &[]),
            request("neu-gefiltert", &["Label_2"], &[]),
            request("neu-weg", &["Label_1", "Label_3"], &["INBOX"]),
            request("weg-an-mich", &["Label_1", "Label_3"], &["INBOX"]),
        ]
    );
    let all = ["neu", "neu-gefiltert", "neu-fertig", "neu-weg", "sonst"];
    assert_settled(&setup, &account, &all).await;
    setup.pair.close().await;
}

#[tokio::test]
async fn a_hundred_labels_fit_into_one_request() {
    let setup = Setup::with_labels("gmail-labelregeln-hundert", 101).await;
    let gmail = &setup.gmail;
    let (first, second): (Vec<_>, Vec<_>) = (1..=101)
        .map(|n| format!("Label_{n}"))
        .partition(|id| id != "Label_101");
    let files = vec![RuleAction::Label { label_ids: first }, RuleAction::Archive];
    let account = setup.with_rule(&always(files)).await;
    for (id, requests) in [("m-1", 1), ("m-2", 2)] {
        gmail.add(id, &["INBOX", "UNREAD"]);
        assert_eq!(account.sync_mail_now().await.unwrap().sorted, 1);
        gmail.take_modified();
        sent(&account).await;
        assert_eq!(gmail.take_modified().len(), requests);
        assert_settled(&setup, &account, &[id]).await;
        // Mit einer zweiten Regel sind es zu viele für eine.
        let label_ids = second.clone();
        let more = always(vec![RuleAction::Label { label_ids }]);
        if id == "m-1" {
            setup.add_rule("r-2", &more).await;
        }
    }
    assert_eq!(own_labels_of(&setup, "m-1").await.len(), 100);
    assert_eq!(own_labels_of(&setup, "m-2").await.len(), 101);
    assert!(place(&setup, "m-2").await.starts_with("#archive"));
    setup.pair.close().await;
}

/// Auch das Aufräumen des Bestands holt eine Mail, die jemand hier gerade erst zurückgelegt hat,
/// bei Gmail aus dem Papierkorb.
#[tokio::test]
async fn filing_mail_that_was_just_taken_out_of_the_trash_works() {
    let setup = Setup::with_labels("gmail-labelregeln-zurueck", 1).await;
    let gmail = &setup.gmail;
    for id in ["m-1", "m-2"] {
        gmail.add(id, &["TRASH"]);
    }
    let account = setup.with_rule(&rule(about("sonst"), vec![])).await;
    account.sync_folder_locked("TRASH").await.unwrap();
    act(&account, "TRASH", &["m-1"], &to("INBOX"))
        .await
        .unwrap();
    let with_label = label(&["Label_1"], &[], Some("INBOX"));
    act(&account, "TRASH", &["m-2"], &with_label).await.unwrap();
    let files = vec![gives(&["Label_1"]), RuleAction::Archive];
    setup.add_rule("r-2", &rule(about("m"), files)).await;
    assert_eq!(setup.tidy("lauf", "INBOX").await, 2);
    sent(&account).await;
    for id in ["m-1", "m-2"] {
        assert_eq!(gmail.labels_of(id).unwrap(), ["Label_1"], "{id}");
    }
    assert_settled(&setup, &account, &["m-1", "m-2"]).await;
    setup.pair.close().await;
}

// ---------- Nach Labels fragen ----------

#[tokio::test]
async fn conditions_see_what_a_mail_carries_before_the_rules() {
    let setup = Setup::with_labels("gmail-labelregeln-fragen", 3).await;
    let gmail = &setup.gmail;
    gmail.mailbox().labels[2].1 = "Eigenes 1/Darunter".to_owned();
    for (id, labels) in [
        ("alt-gibt", &["INBOX"][..]),
        ("alt-nimmt", &["INBOX", "Label_1"]),
    ] {
        gmail.add(id, labels);
    }
    let account = setup
        .with_rule(&rule(has(&["Label_1"]), vec![gives(&["Label_2"])]))
        .await;
    setup
        .add_rule("r-2", &rule(has(&["Label_2"]), vec![RuleAction::Flag]))
        .await;
    let files = rule(unless(about("m-"), &["Label_1"]), vec![RuleAction::Archive]);
    setup.add_rule("r-3", &files).await;

    // Gmails Filter vergeben ihre Labels, bevor Daylane die Mail sieht.
    gmail.add("m-filter", &["INBOX", "Label_1"]);
    gmail.add("m-darunter", &["INBOX", "Label_3"]);
    gmail.add("m-zwei", &["INBOX", "Label_2"]);
    gmail.add("sonst", &["INBOX"]);
    assert_eq!(account.sync_mail_now().await.unwrap().sorted, 3);
    sent(&account).await;
    for (id, labels) in [
        ("m-filter", &["INBOX", "Label_1", "Label_2"][..]),
        ("m-darunter", &["Label_3"]),
        ("m-zwei", &["Label_2", "STARRED"]),
        ("sonst", &["INBOX"]),
    ] {
        assert_eq!(gmail.labels_of(id).unwrap(), labels, "{id}");
    }

    // Von Hand vergeben und genommen zählt, auch wenn Gmail es noch nicht weiß.
    let (add, remove) = (
        label(&["Label_1"], &[], None),
        label(&[], &["Label_1"], None),
    );
    act(&account, "INBOX", &["alt-gibt"], &add).await.unwrap();
    act(&account, "INBOX", &["alt-nimmt"], &remove)
        .await
        .unwrap();
    let asks = rule(has(&["Label_1"]), vec![gives(&["Label_2"])]);
    let preview = account.preview_rule(Some("r-1"), &asks).await.unwrap();
    let preview = serde_json::to_value(preview).unwrap();
    let hits = preview["hits"].as_array().unwrap().iter();
    let hits = hits.map(|hit| hit["message"]["id"].as_str().unwrap());
    let mut hits: Vec<_> = hits.collect();
    hits.sort_unstable();
    assert_eq!(preview["matched"], 2);
    assert_eq!(hits, ["alt-gibt", "m-filter"]);
    assert_eq!(setup.tidy("lauf", "INBOX").await, 2);
    assert_eq!(setup.told("alt-gibt").await, told(&[("r-1", &["Label_2"])]));
    assert_eq!(setup.told("alt-nimmt").await, None);
    // Erst jetzt trägt sie das Label, das eine frühere Regel ihr gab.
    assert!(place(&setup, "m-filter").await.ends_with(" flagged"));
    assert!(place(&setup, "alt-gibt").await.ends_with(" notFlagged"));
    sent(&account).await;
    let all = ["m-filter", "m-darunter", "m-zwei", "alt-gibt", "alt-nimmt"];
    assert_settled(&setup, &account, &all).await;
    setup.pair.close().await;
}

#[tokio::test]
async fn after_waiting_the_labels_of_that_moment_count() {
    let setup = Setup::with_labels("gmail-labelregeln-warten", 1).await;
    let gmail = &setup.gmail;
    let wait = Some(Wait {
        days: 2,
        only_read: false,
    });
    let account = setup
        .with_rule(&Definition {
            wait,
            ..rule(has(&["Label_1"]), vec![RuleAction::Archive])
        })
        .await;
    let now = now_seconds();
    for (id, labels) in [
        ("bekommt", &["INBOX"][..]),
        ("verliert", &["INBOX", "Label_1"]),
        ("behaelt", &["INBOX", "Label_1"]),
    ] {
        gmail.add(id, labels);
        gmail.date(id, now - 60);
    }
    assert_eq!(account.sync_mail_now().await.unwrap().sorted, 0);
    gmail.label("bekommt", &["Label_1"]);
    gmail.unlabel("verliert", &["Label_1"]);
    account.sync_mail_now().await.unwrap();
    let day = 24 * 60 * 60;
    assert_eq!(setup.run_rules_at(&account, now + day).await, 0);
    assert_eq!(setup.run_rules_at(&account, now + 2 * day).await, 2);
    sent(&account).await;
    for (id, labels) in [
        ("bekommt", &["Label_1"][..]),
        ("verliert", &["INBOX"]),
        ("behaelt", &["Label_1"]),
    ] {
        assert_eq!(gmail.labels_of(id).unwrap(), labels, "{id}");
    }
    assert_settled(&setup, &account, &["bekommt", "verliert", "behaelt"]).await;
    setup.pair.close().await;
}

/// Ein gelöschtes Label trägt keine Mail mehr. „Ohne dieses Label“ träfe sonst jede.
#[tokio::test]
async fn a_rule_that_asks_for_a_deleted_label_rests_and_keeps_the_mail() {
    let setup = Setup::with_labels("gmail-labelregeln-frage-fehlt", 2).await;
    let gmail = &setup.gmail;
    let exception = rule(unless(about("m"), &["Label_1"]), vec![RuleAction::Archive]);
    let account = setup.with_rule(&exception).await;
    let asks = rule(has(&["Label_2"]), vec![RuleAction::MarkRead]);
    setup.add_rule("r-2", &asks).await;
    let trash = rule(about("weg"), vec![RuleAction::Trash]);
    setup.add_rule("r-3", &trash).await;

    for label in &mut gmail.mailbox().labels {
        label.1.push_str(" (neu)");
    }
    gmail.add("m-1-weg", &["INBOX", "UNREAD", "Label_2"]);
    gmail.add("m-2", &["INBOX", "UNREAD", "Label_1"]);
    account.sync_mail_now().await.unwrap();
    sent(&account).await;
    assert_eq!(gmail.labels_of("m-1-weg").unwrap(), ["Label_2"]);
    assert_eq!(
        gmail.labels_of("m-2").unwrap(),
        ["INBOX", "Label_1", "UNREAD"]
    );

    // Die Mail kommt an, während das Label verschwindet.
    for n in [1, 2] {
        gmail.delete_label(&format!("Label_{n}"));
        let again = (format!("Label_neu_{n}"), format!("Eigenes {n} (neu)"));
        gmail.mailbox().labels.push(again);
    }
    gmail.add(
        "m-3-weg",
        &["INBOX", "UNREAD", "Label_neu_1", "Label_neu_2"],
    );
    gmail.add("nur-weg", &["INBOX", "UNREAD"]);
    assert_eq!(account.sync_mail_now().await.unwrap().sorted, 1);
    assert_eq!(setup.tidy("lauf", "INBOX").await, 0);
    sent(&account).await;
    assert_eq!(
        gmail.labels_of("m-3-weg").unwrap(),
        ["INBOX", "Label_neu_1", "Label_neu_2", "UNREAD"]
    );
    assert_eq!(gmail.labels_of("nur-weg").unwrap(), ["TRASH", "UNREAD"]);
    let gone = crate::texts::folders::label_gone();
    let targets = sync::rules::rule_targets(setup.db(), &setup.id).await;
    let targets = targets.unwrap();
    for definition in [&exception, &asks] {
        assert_eq!(definition.problem(&targets).as_deref(), Some(gone));
        let preview = account.preview_rule(None, definition).await;
        assert_eq!(preview.unwrap_err().message, gone);
    }
    assert!(account.preview_rule(None, &trash).await.is_ok());

    // Mit dem neuen Label gewählt, geht es weiter.
    let again = rule(
        unless(about("m"), &["Label_neu_1"]),
        vec![RuleAction::Archive],
    );
    let changed = db::update_mail_rule(setup.db(), &setup.id, "r-1", "r-1", &again).await;
    assert!(changed.unwrap());
    gmail.add("m-4", &["INBOX"]);
    assert_eq!(account.sync_mail_now().await.unwrap().sorted, 1);
    sent(&account).await;
    assert!(gmail.labels_of("m-4").unwrap().is_empty());
    assert_settled(&setup, &account, &["m-1-weg", "m-2", "m-3-weg", "m-4"]).await;
    setup.pair.close().await;
}

// ---------- Was im Browser geschieht ----------

#[tokio::test]
async fn trash_and_spam_in_the_browser_win_over_a_waiting_rule() {
    let setup = Setup::with_labels("gmail-labelregeln-papierkorb", 1).await;
    let gmail = &setup.gmail;
    let account = setup
        .with_rule(&rule(about("ohne"), vec![RuleAction::Archive]))
        .await;
    let both = vec![gives(&["Label_1"]), RuleAction::Archive];
    setup.add_rule("r-2", &rule(about("mit"), both)).await;
    let cases = [
        ("ohne-1", "TRASH", &[][..]),
        ("ohne-2", "SPAM", &[]),
        ("mit-1", "TRASH", &["Label_1"]),
        ("mit-2", "SPAM", &["Label_1"]),
    ];
    for (id, ..) in cases {
        gmail.add(id, &["INBOX"]);
    }
    assert_eq!(account.sync_mail_now().await.unwrap().sorted, 4);
    for (id, place, _) in cases {
        gmail.label(id, &[place]);
        gmail.unlabel(id, &["INBOX"]);
    }
    // Ob Daylane davon vor oder nach dem Senden erfährt, ist gleich.
    for (id, folder, _) in cases {
        if id.ends_with('1') {
            account.sync_mail_now().await.unwrap();
            assert!(place(&setup, id).await.starts_with(folder), "{id}");
        }
    }
    sent(&account).await;
    account.sync_mail_now().await.unwrap();
    for (id, folder, own) in cases {
        let mut expected = vec![folder.to_owned()];
        expected.extend(own.iter().map(|&label| label.to_owned()));
        expected.sort();
        assert_eq!(gmail.labels_of(id).unwrap(), expected, "{id}");
        assert!(place(&setup, id).await.starts_with(folder), "{id}");
        // Sie liegt woanders: Dann bleibt auch das Label.
        assert_eq!(setup.undo(&[id]).await, 0, "{id}");
    }
    assert_settled(&setup, &account, &cases.map(|(id, ..)| id)).await;
    setup.pair.close().await;
}

/// Die Regeln laufen mit dem, was noch da ist: Umbenannt ist es dasselbe Label, gleich benannt
/// ein anderes.
#[tokio::test]
async fn a_rule_without_its_label_does_nothing_and_keeps_the_mail() {
    let setup = Setup::with_labels("gmail-labelregeln-fehlt", 2).await;
    let gmail = &setup.gmail;
    let files = vec![
        RuleAction::MarkRead,
        gives(&["Label_1", "Label_2"]),
        RuleAction::Archive,
    ];
    let account = setup.with_rule(&always(files)).await;
    setup
        .add_rule("r-2", &always(vec![RuleAction::Flag, RuleAction::Trash]))
        .await;

    gmail.mailbox().labels[1].1 = "Umbenannt".to_owned();
    gmail.add("m-1", &["INBOX", "UNREAD"]);
    account.sync_mail_now().await.unwrap();
    sent(&account).await;
    assert_eq!(
        gmail.labels_of("m-1").unwrap(),
        ["Label_1", "Label_2", "STARRED"]
    );

    gmail.delete_label("Label_2");
    gmail.add("m-2", &["INBOX", "UNREAD"]);
    account.sync_mail_now().await.unwrap();
    let again = ("Label_3".to_owned(), "Umbenannt".to_owned());
    gmail.mailbox().labels.push(again);
    gmail.add("m-3", &["INBOX", "UNREAD"]);
    account.sync_mail_now().await.unwrap();
    sent(&account).await;
    for id in ["m-2", "m-3"] {
        // Die spätere Regel räumt sie nicht weg, tut aber sonst, was sie soll.
        let labels = gmail.labels_of(id).unwrap();
        assert_eq!(labels, ["INBOX", "STARRED", "UNREAD"], "{id}");
        assert_eq!(setup.told(id).await, told(&[("r-2", &[])]), "{id}");
    }
    let rules = db::mail_rules(setup.db(), &setup.id).await.unwrap();
    let targets = sync::rules::rule_targets(setup.db(), &setup.id)
        .await
        .unwrap();
    let problem = |n: usize| rules[n].definition.as_ref().unwrap().problem(&targets);
    assert_eq!(
        problem(0).as_deref(),
        Some(crate::texts::folders::label_gone())
    );
    assert_eq!(problem(1), None);
    // Vergeben war das Label; was davon heute noch da ist, lässt sich zurücknehmen.
    assert_eq!(
        setup.told("m-1").await,
        told(&[("r-1", &["Label_1", "Label_2"]), ("r-2", &[])])
    );
    assert_eq!(setup.undo(&["m-1"]).await, 1);
    sent(&account).await;
    assert_eq!(gmail.labels_of("m-1").unwrap(), ["INBOX", "UNREAD"]);
    assert_settled(&setup, &account, &["m-1", "m-2", "m-3"]).await;
    setup.pair.close().await;
}

#[tokio::test]
async fn a_label_deleted_before_it_arrived_was_never_given() {
    for knows_first in [true, false] {
        let setup = Setup::with_labels(&format!("gmail-labelregeln-weg-{knows_first}"), 2).await;
        let gmail = &setup.gmail;
        let account = setup
            .with_rule(&rule(about("nur"), vec![gives(&["Label_1"])]))
            .await;
        for (id, subject, actions) in [
            ("r-2", "zwei", vec![gives(&["Label_1", "Label_2"])]),
            ("r-3", "weg", vec![gives(&["Label_1"]), RuleAction::Archive]),
        ] {
            setup.add_rule(id, &rule(about(subject), actions)).await;
        }
        let all = ["nur", "zwei", "weg"];
        for id in all {
            gmail.add(id, &["INBOX"]);
        }
        assert_eq!(account.sync_mail_now().await.unwrap().sorted, 3);
        gmail.delete_label("Label_1");
        if knows_first {
            account.sync_mail_now().await.unwrap();
        }
        // Lehnt Gmail es ab, geht der Rest hinaus, sobald Daylane davon weiß.
        account.process_pending_now().await.unwrap();
        account.sync_mail_now().await.unwrap();
        retry(&account).await;
        sent(&account).await;
        assert_eq!(gmail.labels_of("nur").unwrap(), ["INBOX"]);
        assert_eq!(gmail.labels_of("zwei").unwrap(), ["INBOX", "Label_2"]);
        assert!(gmail.labels_of("weg").unwrap().is_empty());
        assert_eq!(setup.told("nur").await, None);
        assert_eq!(setup.told("zwei").await, told(&[("r-2", &["Label_2"])]));
        assert_eq!(setup.told("weg").await, told(&[("r-3", &[])]));
        let entry = setup.log_of("weg").await.unwrap();
        assert_eq!(entry.steps[0].effects, [Effect::Move]);
        assert_settled(&setup, &account, &all).await;

        assert_eq!(setup.undo(&["zwei", "weg"]).await, 2);
        sent(&account).await;
        for id in all {
            assert_eq!(gmail.labels_of(id).unwrap(), ["INBOX"], "{id}");
        }
        setup.pair.close().await;
    }
}

// ---------- Zurücknehmen ----------

#[tokio::test]
async fn undo_takes_only_what_the_rule_gave() {
    let setup = Setup::with_labels("gmail-labelregeln-undo", 3).await;
    let gmail = &setup.gmail;
    let account = setup
        .with_rule(&rule(about("bleibt"), vec![gives(&["Label_1", "Label_2"])]))
        .await;
    let files = vec![gives(&["Label_1"]), RuleAction::Archive];
    setup.add_rule("r-2", &rule(about("weg"), files)).await;
    let all = [
        "bleibt-1", "bleibt-2", "bleibt-3", "bleibt-4", "weg-1", "weg-2", "weg-3",
    ];
    for id in all {
        gmail.add(id, &["INBOX", "Label_2"]);
    }
    assert_eq!(account.sync_mail_now().await.unwrap().sorted, 7);
    // Diese nimmt jemand zurück, bevor Gmail davon erfährt.
    assert_eq!(setup.undo(&["bleibt-1", "weg-1"]).await, 2);
    assert_eq!(setup.undo(&["bleibt-1"]).await, 0);
    sent(&account).await;
    account.sync_mail_now().await.unwrap();

    // Hier und im Browser weggenommen: Es ist nichts mehr zurückzunehmen.
    act(
        &account,
        "INBOX",
        &["bleibt-2"],
        &label(&[], &["Label_1"], None),
    )
    .await
    .unwrap();
    gmail.unlabel("bleibt-3", &["Label_1"]);
    gmail.label("bleibt-4", &["Label_3"]);
    gmail.label("weg-2", &["INBOX"]);
    gmail.unlabel("weg-3", &["Label_1"]);
    account.sync_mail_now().await.unwrap();
    for (id, undoable) in [
        ("bleibt-2", false),
        ("bleibt-3", false),
        ("bleibt-4", true),
        ("weg-2", false),
        ("weg-3", true),
    ] {
        assert_eq!(setup.log_of(id).await.is_some(), undoable, "{id}");
        assert_eq!(setup.undo(&[id]).await, usize::from(undoable), "{id}");
    }
    sent(&account).await;
    for (id, labels) in [
        ("bleibt-1", &["INBOX", "Label_2"][..]),
        ("bleibt-2", &["INBOX", "Label_2"]),
        ("bleibt-3", &["INBOX", "Label_2"]),
        ("bleibt-4", &["INBOX", "Label_2", "Label_3"]),
        ("weg-1", &["INBOX", "Label_2"]),
        ("weg-2", &["INBOX", "Label_1", "Label_2"]),
        ("weg-3", &["INBOX", "Label_2"]),
    ] {
        assert_eq!(gmail.labels_of(id).unwrap(), labels, "{id}");
    }
    assert_settled(&setup, &account, &all).await;
    setup.pair.close().await;
}

#[tokio::test]
async fn a_whole_run_is_taken_back_except_what_changed_since() {
    let setup = Setup::with_labels("gmail-labelregeln-lauf", 2).await;
    let gmail = &setup.gmail;
    gmail.fill("m", 5, &["INBOX", "UNREAD"]);
    gmail.label("m-1", &["Label_1"]);
    let files = vec![gives(&["Label_1"]), RuleAction::Archive];
    let account = setup.with_rule(&rule(about("m"), files)).await;
    // Von Hand vergeben und noch nicht bei Gmail: Auch das gab nicht die Regel.
    act(&account, "INBOX", &["m-2"], &label(&["Label_1"], &[], None))
        .await
        .unwrap();
    assert_eq!(setup.tidy("lauf", "INBOX").await, 6 - 1);
    assert_eq!(setup.tidy("noch-einer", "INBOX").await, 0);
    sent(&account).await;
    gmail.label("m-5", &["TRASH"]);
    account.sync_mail_now().await.unwrap();

    let runs = db::rule_runs(setup.db(), &setup.id, None, 10)
        .await
        .unwrap();
    let run = runs.iter().find(|r| r.id == "lauf").unwrap();
    assert_eq!((run.total, run.undoable), (5, 4));
    let all = ids("m", 5, 1);
    let all: Vec<&str> = all.iter().map(String::as_str).collect();
    assert_eq!(setup.undo(&all).await, 4);
    sent(&account).await;
    for (id, labels) in [
        ("m-1", &["INBOX", "Label_1", "UNREAD"][..]),
        ("m-2", &["INBOX", "Label_1", "UNREAD"]),
        ("m-3", &["INBOX", "UNREAD"]),
        ("m-5", &["Label_1", "TRASH", "UNREAD"]),
    ] {
        assert_eq!(gmail.labels_of(id).unwrap(), labels, "{id}");
    }
    assert_settled(&setup, &account, &all).await;
    setup.pair.close().await;
}

// ---------- Beliebige Folgen ----------

/// Mails kommen an, Regeln sortieren, jemand greift im Browser ein oder nimmt zurück, und
/// Antworten gehen verloren. Am Ende sind sich beide Seiten einig, und jede neue Mail kam genau
/// einmal an die Reihe.
#[tokio::test]
async fn both_sides_agree_whatever_happens_around_the_rules() {
    for seed in 1..=8_u64 {
        let setup = Setup::with_labels(&format!("gmail-labelregeln-zufall-{seed}"), 3).await;
        let gmail = &setup.gmail;
        gmail.mailbox().hides_labels = seed % 2 == 0;
        let account = setup
            .with_rule(&always(vec![RuleAction::MarkRead, gives(&["Label_1"])]))
            .await;
        let asks = rule(has(&["Label_3", "Label_2"]), vec![RuleAction::Flag]);
        setup.add_rule("r-0", &asks).await;
        let without = unless(about("4"), &["Label_3"]);
        let without = rule(without, vec![RuleAction::Trash]);
        setup.add_rule("r-00", &without).await;
        let other: [(&str, &str, Vec<RuleAction>); 3] = [
            (
                "r-2",
                "1",
                vec![gives(&["Label_1", "Label_2"]), RuleAction::Archive],
            ),
            ("r-3", "2", vec![gives(&["Label_3"])]),
            ("r-4", "3", vec![RuleAction::Archive]),
        ];
        for (id, subject, actions) in other {
            setup.add_rule(id, &rule(about(subject), actions)).await;
        }
        let mut dice = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let mut history = Vec::new();
        let mut arrived = 0;
        for _ in 0..40 {
            let id = format!("m-{}", dice.roll(arrived.max(1)) + 1);
            match dice.roll(8) {
                0..=1 => {
                    arrived += 1;
                    let id = format!("m-{arrived}");
                    let filtered = ["UNREAD", "Label_1", "Label_3"][dice.roll(3)];
                    history.push(format!("Neu: {id} {filtered}"));
                    gmail.add(&id, &["INBOX", filtered]);
                }
                2..=3 if gmail.labels_of(&id).is_some() => {
                    let places = ["INBOX", "SPAM", "TRASH", "UNREAD", "Label_1", "Label_2"];
                    let label = dice.pick(&places);
                    let gives = dice.roll(2) == 0;
                    history.push(format!("Gmail: {id} {label} {gives}"));
                    if gives {
                        gmail.label(&id, &[label]);
                    } else {
                        gmail.unlabel(&id, &[label]);
                    }
                }
                4 => {
                    if setup.last_entry(&id).await.is_some() {
                        let offered = setup.log_of(&id).await.is_some();
                        let undone = setup.undo(&[&id]).await;
                        assert_eq!(undone, usize::from(offered), "{history:#?}");
                        history.push(format!("Zurück: {id} {undone}"));
                    }
                }
                5 => {
                    let is_lost = dice.roll(2) == 0;
                    history.push(format!("Senden, verloren: {is_lost}"));
                    if is_lost {
                        // Gmail übernimmt die Änderung, die Antwort kommt nicht an.
                        gmail.mailbox().rewrite = Some(Box::new(|path, answer| {
                            if path.ends_with("/modify") {
                                refusal(503, "backendError")
                            } else {
                                answer
                            }
                        }));
                    } else {
                        refuse_changes(gmail, dice.roll(2), || refusal(503, "backendError"));
                    }
                    account.process_pending_now().await.unwrap();
                    let mut mailbox = gmail.mailbox();
                    (mailbox.rewrite, mailbox.refuse) = (None, None);
                }
                _ => {
                    history.push("Abgleich".to_owned());
                    account.sync_mail_now().await.unwrap();
                }
            }
        }
        account.sync_mail_now().await.unwrap();
        retry(&account).await;
        sent(&account).await;
        account.sync_mail_now().await.unwrap();
        setup.load_older(&account).await;
        assert_eq!(setup.count("pending_op").await, 0, "{history:#?}");
        let mut all = vec!["alt".to_owned()];
        all.extend((1..=arrived).map(|n| format!("m-{n}")));
        for id in &all {
            let here = db::message_labels(setup.db(), &setup.id, id).await;
            assert_eq!(
                gmail.labels_of(id).unwrap(),
                here,
                "{seed} {id}: {history:#?}"
            );
        }
        let sorted = setup.sorted_by_rules().await;
        let mut once = sorted.clone();
        once.dedup();
        assert!(!sorted.is_empty());
        assert_eq!(sorted, once, "{seed}: {history:#?}");
        setup.pair.close().await;
    }
}

// ---------- Speichern ----------

#[tokio::test]
async fn other_accounts_say_that_they_have_no_labels() {
    let setup = Setup::with_labels("gmail-labelregeln-speichern", 1).await;
    let account = with_rules_on(setup.added().await);
    account.sync_mail_now().await.unwrap();
    let google = account.capabilities();
    let other = Capabilities {
        labels: false,
        ..google
    };
    for definition in [
        always(vec![gives(&["Label_1"])]),
        rule(unless(about("m"), &["Label_1"]), vec![RuleAction::Flag]),
    ] {
        assert_eq!(rules::supported(&definition, google), Ok(()));
        assert_eq!(
            rules::supported(&definition, other),
            Err(crate::texts::rules::no_labels().to_owned())
        );
    }
    setup.pair.close().await;
}
