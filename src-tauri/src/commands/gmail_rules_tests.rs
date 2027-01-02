//! Mail-Regeln in einem Gmail-Postfach: Jede neue Mail wird genau einmal sortiert, der Bestand
//! bleibt, wie er ist, und beide Seiten sind sich danach einig. Gmail ist nachgebaut
//! (`google::test_server`), die Mails sind erfunden.

use std::collections::HashSet;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::time::Duration;

use super::gmail_actions_tests::{assert_settled, place, sent};
use super::gmail_changes_tests::{marked_for_rules, new};
use super::gmail_comparison_tests::synced;
use super::gmail_search_tests::found;
use super::gmail_tests::{ids, sorted};
use super::google_tests::Setup;
use super::*;
use crate::auth::pkce::random_token;
use crate::civil::{format_utc, now_seconds};
use crate::db::RuleLogEntry;
use crate::google::test_server::{Gmail, refusal};
use crate::imap;
use crate::model::{Message, Recipient};
use crate::rules::{Condition, Definition, GroupMode, RuleAction, TextMatch, Wait};
use crate::sync;

const DAY: i64 = 24 * 60 * 60;

pub(super) fn rule(when: Condition, actions: Vec<RuleAction>) -> Definition {
    Definition {
        version: 1,
        when,
        actions,
        stop: false,
        wait: None,
    }
}

fn from(domain: &str) -> Condition {
    Condition::From {
        matching: TextMatch::Domain,
        values: vec![domain.into()],
    }
}

fn says(text: &str) -> Condition {
    Condition::Body {
        matching: TextMatch::Contains,
        values: vec![text.into()],
    }
}

/// Trifft auf jede Mail im nachgebauten Postfach zu, die nichts anderes sagt.
pub(super) fn always(actions: Vec<RuleAction>) -> Definition {
    rule(from("example.org"), actions)
}

/// Schaltet Regeln für das Google-Konto ein; nach einem Neustart noch einmal nötig.
pub(super) fn with_rules_on(account: Arc<AccountState>) -> Arc<AccountState> {
    account.google_rules.store(true, Relaxed);
    account
}

/// Anfragen nach Mails, deren Pfad so beginnt, scheitern.
fn refuse_mail(gmail: &Gmail, start: &'static str) {
    gmail.mailbox().refuse = Some(Box::new(move |path| {
        path.starts_with(start)
            .then(|| refusal(503, "backendError"))
    }));
}

fn refuse_nothing(gmail: &Gmail) {
    gmail.mailbox().refuse = None;
}

impl Setup {
    /// Das Konto nach dem ersten Abgleich mit eingeschalteten Regeln und dieser einen.
    pub(super) async fn with_rule(&self, definition: &Definition) -> Arc<AccountState> {
        let account = with_rules_on(self.added().await);
        account.sync_mail_now().await.unwrap();
        assert!(self.load_older(&account).await.is_empty());
        self.add_rule("r-1", definition).await;
        account
    }

    pub(super) async fn add_rule(&self, id: &str, definition: &Definition) {
        db::insert_mail_rule(self.db(), &self.id, id, id, definition)
            .await
            .unwrap();
    }

    /// Was die Regeln schon sortiert haben, je Mal einmal.
    pub(super) async fn sorted_by_rules(&self) -> Vec<String> {
        sqlx::query_scalar("SELECT message_id FROM rule_log WHERE account_id = ? ORDER BY 1")
            .bind(&self.id)
            .fetch_all(self.db())
            .await
            .unwrap()
    }

    /// Was die Regeln mit einer Mail getan haben.
    pub(super) async fn log_of(&self, id: &str) -> Option<RuleLogEntry> {
        db::rule_log_of_message(self.db(), &self.id, id)
            .await
            .unwrap()
    }

    /// Ab wann eine Mail für die Regeln neu ist.
    async fn rules_since(&self) -> Option<String> {
        sqlx::query_scalar("SELECT rules_since FROM account WHERE id = ?")
            .bind(&self.id)
            .fetch_one(self.db())
            .await
            .unwrap()
    }

    /// Weder Regeln noch Vormerkungen.
    async fn assert_untouched(&self) {
        assert!(self.sorted_by_rules().await.is_empty());
        assert!(marked_for_rules(self).await.is_empty());
    }

    /// Lässt die Regeln so laufen, als wäre es schon `now`.
    pub(super) async fn run_rules_at(&self, account: &AccountState, now: i64) -> usize {
        let client = account.client().unwrap();
        let address = "jana@example.org";
        sync::rules::run_rules(self.db(), &client, &self.id, address, now, random_token)
            .await
            .unwrap()
    }
}

// ---------- Keine neue Mail auslassen ----------

#[tokio::test]
async fn after_a_night_every_new_mail_is_sorted_once() {
    let setup = Setup::new("gmail-regeln-nacht").await;
    let gmail = &setup.gmail;
    gmail.fill("alt", 3, &["INBOX", "UNREAD"]);
    let account = setup.with_rule(&always(vec![RuleAction::MarkRead])).await;
    let before = setup.rules_since().await;

    gmail.fill("neu", 100, &["INBOX", "UNREAD"]);
    let sync = account.sync_mail_now().await.unwrap();
    assert_eq!(sync.sorted, 50);
    assert_eq!(setup.rules_since().await, before, "es fehlen noch welche");
    let mut told = new(&sync).to_vec();
    told.extend(setup.load_older(&account).await);
    assert_eq!(sorted(told), sorted(ids("neu", 100, 1)));
    assert_eq!(setup.sorted_by_rules().await, sorted(ids("neu", 100, 1)));
    let newest = db::get_message(setup.db(), &setup.id, "neu-100").await;
    let newest = newest.unwrap().unwrap().received_at;
    assert!(setup.rules_since().await > before);
    assert_eq!(setup.rules_since().await, newest);

    // Danach geht es weiter wie gewohnt.
    gmail.add("noch-eine", &["INBOX", "UNREAD"]);
    assert_eq!(account.sync_mail_now().await.unwrap().sorted, 1);
    assert_eq!(sent(&account).await, 101);
    account.sync_mail_now().await.unwrap();
    assert_settled(
        &setup,
        &account,
        &["alt-1", "neu-1", "neu-100", "noch-eine"],
    )
    .await;
    setup.pair.close().await;
}

/// Ältere Mails brauchen das Limit auf, das Holen scheitert mittendrin, und Daylane startet neu.
#[tokio::test]
async fn neither_the_limit_nor_a_failure_nor_a_restart_loses_new_mail() {
    let setup = Setup::new("gmail-regeln-knapp").await;
    let gmail = &setup.gmail;
    gmail.fill("alt", 300, &["INBOX", "UNREAD"]);
    let account = with_rules_on(setup.added().await);
    account.sync_mail_now().await.unwrap();
    setup
        .add_rule("r-1", &always(vec![RuleAction::MarkRead]))
        .await;
    for _ in 0..3 {
        account.next_older_section(&mut Vec::new()).await.unwrap();
    }

    gmail.fill("neu", 100, &["INBOX", "UNREAD"]);
    assert_eq!(account.sync_mail_now().await.unwrap().sorted, 10);
    refuse_mail(gmail, "messages/");
    assert!(account.sync_mail_now().await.is_err());
    // Eine übernommene Änderung bringt den Abgleich trotzdem ans Ende.
    gmail.label("alt-300", &["STARRED"]);
    assert_eq!(account.sync_mail_now().await.unwrap().sorted, 0);
    refuse_nothing(gmail);
    assert_eq!(account.sync_mail_now().await.unwrap().sorted, 10);
    assert_eq!(setup.sorted_by_rules().await, sorted(ids("neu", 100, 81)));

    let account = with_rules_on(setup.after_restart().await);
    account.sync_mail_now().await.unwrap();
    setup.load_older(&account).await;
    assert_eq!(setup.mails("INBOX").await.len(), 400);
    assert_eq!(setup.sorted_by_rules().await, sorted(ids("neu", 100, 1)));
    setup.pair.close().await;
}

#[tokio::test]
async fn the_newest_mail_found_first_leaves_the_others_new() {
    let setup = Setup::new("gmail-regeln-suche").await;
    let gmail = &setup.gmail;
    gmail.add("archiviert", &[]);
    gmail.fill("alt", 2, &["INBOX", "UNREAD"]);
    let account = setup.with_rule(&always(vec![RuleAction::MarkRead])).await;

    // Die Suche kennt sie vor dem Abgleich.
    gmail.add("zuerst", &["INBOX", "UNREAD"]);
    assert_eq!(found(&account, "zuerst").await, ["zuerst"]);
    setup.assert_untouched().await;
    assert_eq!(new(&account.sync_mail_now().await.unwrap()), ["zuerst"]);
    assert_eq!(setup.sorted_by_rules().await, ["zuerst"]);

    // Der Abgleich kennt sie, kann sie aber noch nicht holen.
    gmail.fill("neu", 70, &["INBOX", "UNREAD"]);
    refuse_mail(gmail, "messages/");
    assert!(account.sync_mail_now().await.is_err());
    refuse_nothing(gmail);
    assert_eq!(found(&account, "neu 70").await, ["neu-70"]);
    refuse_mail(gmail, "messages/");
    assert_eq!(new(&account.sync_mail_now().await.unwrap()), ["neu-70"]);
    refuse_nothing(gmail);
    account.sync_mail_now().await.unwrap();
    setup.load_older(&account).await;
    let mut expected = ids("neu", 70, 1);
    expected.push("zuerst".into());
    assert_eq!(setup.sorted_by_rules().await, sorted(expected));

    // Was die Suche aus dem Bestand holt, ist nicht neu.
    assert_eq!(found(&account, "archiviert").await, ["archiviert"]);
    assert_eq!(account.sync_mail_now().await.unwrap().sorted, 0);
    setup.pair.close().await;
}

/// Nach einer langen Pause nennt Gmail die Änderungen nicht mehr. Was neu ist, zeigt dann nur das
/// Alter der Mails.
#[tokio::test]
async fn after_an_expired_history_mail_from_the_pause_is_sorted_once() {
    let setup = Setup::new("gmail-regeln-verfallen").await;
    let gmail = &setup.gmail;
    gmail.add("zurueckgelegt", &["UNREAD"]);
    gmail.fill("alt", 60, &["INBOX", "UNREAD"]);
    let account = setup.with_rule(&always(vec![RuleAction::MarkRead])).await;
    let before = setup.rules_since().await;

    gmail.label("zurueckgelegt", &["INBOX"]);
    gmail.fill("neu", 110, &["INBOX", "UNREAD"]);
    gmail.expire();
    let sync = account.sync_mail_now().await.unwrap();
    assert!(new(&sync).is_empty());
    assert_eq!(sync.sorted, 50);

    // Was währenddessen ankommt, nennen auch wieder die Änderungen.
    gmail.add("danach", &["INBOX", "UNREAD"]);
    let account = with_rules_on(setup.after_restart().await);
    assert_eq!(new(&account.sync_mail_now().await.unwrap()), ["danach"]);
    assert_eq!(setup.rules_since().await, before);
    assert!(setup.load_older(&account).await.is_empty());
    let mut expected = ids("neu", 110, 1);
    expected.push("danach".into());
    assert_eq!(setup.sorted_by_rules().await, sorted(expected));
    assert!(
        place(&setup, "zurueckgelegt")
            .await
            .starts_with("INBOX ungelesen")
    );

    // Ab jetzt zeigen es wieder die Änderungen.
    account.sync_mail_now().await.unwrap();
    assert!(setup.rules_since().await > before);
    setup.compare(&account).await;
    gmail.add("spaeter", &[]);
    account.sync_folder_locked("#archive").await.unwrap();
    gmail.label("spaeter", &["INBOX"]);
    assert_eq!(account.sync_mail_now().await.unwrap().sorted, 0);
    setup.pair.close().await;
}

/// Die Liste des Posteingangs hat sie schon vermerkt, aber noch nicht geholt.
#[tokio::test]
async fn after_an_expired_history_mail_found_first_is_sorted_once() {
    let setup = Setup::new("gmail-regeln-verfallen-suche").await;
    let gmail = &setup.gmail;
    gmail.add("archiviert", &["UNREAD"]);
    gmail.fill("alt", 3, &["INBOX", "UNREAD"]);
    let account = setup.with_rule(&always(vec![RuleAction::Flag])).await;
    gmail.fill("neu", 2, &["INBOX", "UNREAD"]);
    gmail.expire();
    refuse_mail(gmail, "messages/");
    assert!(account.sync_mail_now().await.is_err());
    refuse_nothing(gmail);
    for (word, id) in [("neu 1", "neu-1"), ("archiviert", "archiviert")] {
        assert_eq!(found(&account, word).await, [id]);
    }

    assert_eq!(account.sync_mail_now().await.unwrap().sorted, 2);
    assert_eq!(setup.sorted_by_rules().await, ["neu-1", "neu-2"]);
    sent(&account).await;
    // Ein zweites Mal gekennzeichnet wäre sie gleich wieder.
    gmail.unlabel("neu-1", &["STARRED"]);
    for _ in 0..2 {
        assert_eq!(account.sync_mail_now().await.unwrap().sorted, 0);
    }
    setup.load_older(&account).await;
    assert_eq!(setup.sorted_by_rules().await, ["neu-1", "neu-2"]);
    assert_eq!(gmail.labels_of("neu-1").unwrap(), ["INBOX", "UNREAD"]);
    setup.pair.close().await;
}

/// Die Liste des Posteingangs nennt eine Mail, die erst nach dem neuen Stand ankam.
#[tokio::test]
async fn mail_named_by_the_list_and_the_changes_is_sorted_once() {
    let setup = Setup::new("gmail-regeln-doppelt").await;
    let gmail = &setup.gmail;
    gmail.fill("alt", 3, &["INBOX", "UNREAD"]);
    let account = setup.with_rule(&always(vec![RuleAction::Flag])).await;
    gmail.expire();
    let meanwhile = gmail.clone();
    let once = AtomicBool::new(false);
    gmail.mailbox().rewrite = Some(Box::new(move |path, answer| {
        // Gmail antwortet noch; erst danach kommt die Mail an.
        if path == "profile" && !once.swap(true, Relaxed) {
            let gmail = meanwhile.clone();
            std::thread::spawn(move || gmail.add("neu", &["INBOX", "UNREAD"]));
            return answer.set_delay(Duration::from_millis(200));
        }
        answer
    }));
    assert_eq!(account.sync_mail_now().await.unwrap().sorted, 1);
    gmail.mailbox().rewrite = None;
    sent(&account).await;
    // Ein zweites Mal gekennzeichnet wäre sie gleich wieder.
    gmail.unlabel("neu", &["STARRED"]);
    assert_eq!(account.sync_mail_now().await.unwrap().sorted, 0);
    setup.load_older(&account).await;
    assert_eq!(setup.sorted_by_rules().await, ["neu"]);
    assert_eq!(gmail.labels_of("neu").unwrap(), ["INBOX", "UNREAD"]);
    setup.pair.close().await;
}

// ---------- Den Bestand in Ruhe lassen ----------

#[tokio::test]
async fn a_new_account_keeps_what_was_there() {
    let setup = Setup::new("gmail-regeln-neu").await;
    let gmail = &setup.gmail;
    gmail.fill("alt", 120, &["INBOX", "UNREAD"]);
    let account = with_rules_on(setup.added().await);
    setup
        .add_rule("r-1", &always(vec![RuleAction::MarkRead]))
        .await;
    assert_eq!(account.sync_mail_now().await.unwrap().sorted, 0);
    assert!(setup.load_older(&account).await.is_empty());
    setup.assert_untouched().await;
    gmail.add("neu", &["INBOX", "UNREAD"]);
    assert_eq!(account.sync_mail_now().await.unwrap().sorted, 1);
    setup.pair.close().await;
}

/// Regeln gibt es für ein Konto erst, seit es schon lange läuft.
#[tokio::test]
async fn an_account_from_before_keeps_what_was_there() {
    let setup = Setup::new("gmail-regeln-bestand").await;
    let gmail = &setup.gmail;
    gmail.fill("archiv", 2, &[]);
    gmail.fill("alt", 60, &["INBOX", "UNREAD"]);
    let account = synced(&setup).await;
    gmail.fill("gestern", 120, &["INBOX", "UNREAD"]);
    account.sync_mail_now().await.unwrap();
    assert_eq!(setup.rules_since().await, None);

    let account = with_rules_on(setup.after_restart().await);
    setup
        .add_rule("r-1", &always(vec![RuleAction::MarkRead]))
        .await;
    assert_eq!(account.sync_mail_now().await.unwrap().sorted, 0);
    setup.load_older(&account).await;
    account.sync_mail_now().await.unwrap();
    setup.assert_untouched().await;
    gmail.add("neu", &["INBOX", "UNREAD"]);
    assert_eq!(new(&account.sync_mail_now().await.unwrap()), ["neu"]);
    assert_eq!(setup.sorted_by_rules().await, ["neu"]);
    setup.pair.close().await;
}

#[tokio::test]
async fn old_mail_that_comes_back_or_is_imported_is_not_new() {
    let setup = Setup::new("gmail-regeln-alt").await;
    let gmail = &setup.gmail;
    gmail.mailbox().labels = vec![("Label_1".to_owned(), "Verein".to_owned())];
    gmail.fill("archiv", 3, &["UNREAD"]);
    gmail.fill("verein", 2, &["INBOX", "UNREAD", "Label_1"]);
    gmail.unlabel("verein-1", &["INBOX"]);
    let account = setup.with_rule(&always(vec![RuleAction::MarkRead])).await;
    let quiet = async || {
        let sync = account.sync_mail_now().await.unwrap();
        assert!(new(&sync).is_empty() && sync.sorted == 0);
        setup.assert_untouched().await;
    };

    // Unbekannt, über die Suche und über ihr Label bekannt, und dann zurückgelegt.
    assert_eq!(found(&account, "archiv 2").await, ["archiv-2"]);
    account.sync_folder_locked("Label_1").await.unwrap();
    quiet().await;
    for id in ["archiv-1", "archiv-2", "verein-1"] {
        gmail.label(id, &["INBOX"]);
    }
    quiet().await;
    assert_eq!(setup.mails("INBOX").await.len(), 4);

    // Ein Import, wenige und viele Mails auf einmal.
    for (prefix, count) in [("wenige", 3), ("viele", 60)] {
        gmail.fill(prefix, count, &["INBOX", "UNREAD"]);
        for id in ids(prefix, count, 1) {
            gmail.date(&id, 1_500_000_000);
        }
        quiet().await;
        assert!(setup.load_older(&account).await.is_empty());
        quiet().await;
    }
    assert_eq!(setup.mails("INBOX").await.len(), 67);
    gmail.add("neu", &["INBOX", "UNREAD"]);
    assert_eq!(new(&account.sync_mail_now().await.unwrap()), ["neu"]);
    assert_eq!(setup.sorted_by_rules().await, ["neu"]);
    setup.pair.close().await;
}

/// Ein Import in einen aufgeräumten Posteingang oder in ein leeres Konto.
#[tokio::test]
async fn an_empty_inbox_does_not_make_every_import_new() {
    for archived in [0, 1] {
        let setup = Setup::new(&format!("gmail-regeln-leer-{archived}")).await;
        let gmail = &setup.gmail;
        gmail.fill("archiv", archived, &[]);
        let account = with_rules_on(synced(&setup).await);
        account.sync_mail_now().await.unwrap();
        setup
            .add_rule("r-1", &always(vec![RuleAction::MarkRead]))
            .await;
        gmail.add("import", &["INBOX", "UNREAD"]);
        gmail.date("import", 1_500_000_000);
        gmail.add("neu", &["INBOX", "UNREAD"]);
        gmail.date("neu", now_seconds());
        assert_eq!(new(&account.sync_mail_now().await.unwrap()), ["neu"]);
        assert_eq!(setup.sorted_by_rules().await, ["neu"]);
        setup.pair.close().await;
    }
}

// ---------- Ziele ----------

#[tokio::test]
async fn sorted_mail_lies_where_gmail_has_it_and_comes_back() {
    let setup = Setup::new("gmail-regeln-ziele").await;
    let gmail = &setup.gmail;
    gmail.add("alt", &["INBOX"]);
    let account = setup
        .with_rule(&always(vec![RuleAction::MarkRead, RuleAction::Archive]))
        .await;
    gmail.add("mail", &["INBOX", "UNREAD"]);
    gmail.add("an-mich", &["INBOX", "SENT", "UNREAD"]);
    let both = ["mail", "an-mich"];
    assert_eq!(account.sync_mail_now().await.unwrap().sorted, 2);
    assert!(place(&setup, "mail").await.starts_with("#archive gelesen"));
    assert!(place(&setup, "an-mich").await.starts_with("SENT gelesen"));
    sent(&account).await;
    assert!(gmail.labels_of("mail").unwrap().is_empty());
    assert_eq!(gmail.labels_of("an-mich").unwrap(), ["SENT"]);
    assert_settled(&setup, &account, &both).await;

    let take_back = async || {
        let mut entries = Vec::new();
        for id in both {
            entries.push(setup.log_of(id).await.expect(id).id);
        }
        let undone = sync::rules::undo(setup.db(), &setup.id, &entries, random_token).await;
        assert_eq!(undone.unwrap(), 2);
        sent(&account).await;
        assert_eq!(gmail.labels_of("mail").unwrap(), ["INBOX", "UNREAD"]);
        let own = gmail.labels_of("an-mich").unwrap();
        assert_eq!(own, ["INBOX", "SENT", "UNREAD"]);
        // Sie bleiben liegen: Die Regeln haben sie schon gesehen.
        assert_settled(&setup, &account, &both).await;
        for id in both {
            assert!(place(&setup, id).await.starts_with("INBOX ungelesen"));
        }
    };
    take_back().await;

    // Auch in den Papierkorb und zurück, und noch bevor Gmail davon erfährt.
    let trash = always(vec![RuleAction::Trash]);
    let changed = db::update_mail_rule(setup.db(), &setup.id, "r-1", "r-1", &trash).await;
    assert!(changed.unwrap());
    let sorter = sync::rules::Sorter::load(setup.db(), &setup.id, "jana@example.org").await;
    let sorter = sorter.unwrap();
    for sends_first in [true, false] {
        let ids = both.map(str::to_owned);
        let run = format!("lauf-{sends_first}");
        db::insert_rule_run(setup.db(), &setup.id, &run, None, "INBOX")
            .await
            .unwrap();
        let now = now_seconds();
        let sorted =
            sync::rules::sort_existing(setup.db(), &sorter, "INBOX", &run, &ids, now, random_token);
        assert_eq!(sorted.await.unwrap(), 2);
        for id in both {
            assert!(place(&setup, id).await.starts_with("TRASH"), "{id}");
        }
        if sends_first {
            sent(&account).await;
            assert!(
                gmail
                    .labels_of("an-mich")
                    .unwrap()
                    .contains(&"TRASH".into())
            );
            assert_settled(&setup, &account, &both).await;
        }
        take_back().await;
    }
    setup.pair.close().await;
}

// ---------- Was sonst noch gilt ----------

#[tokio::test]
async fn waiting_stopping_and_planned_mail_work_as_elsewhere() {
    let setup = Setup::new("gmail-regeln-warten").await;
    let gmail = &setup.gmail;
    gmail.add("alt", &["INBOX"]);
    let about = |subject: &str| Condition::Subject {
        matching: TextMatch::Contains,
        values: vec![subject.into()],
    };
    let first = Definition {
        stop: true,
        ..rule(about("wichtig"), vec![RuleAction::Flag])
    };
    let account = setup.with_rule(&first).await;
    let wait = Wait {
        days: 2,
        only_read: false,
    };
    let later = Definition {
        wait: Some(wait),
        ..always(vec![RuleAction::Archive])
    };
    setup.add_rule("r-2", &later).await;
    setup
        .add_rule("r-3", &rule(about("erledigt"), vec![RuleAction::Trash]))
        .await;

    let now = now_seconds();
    for id in ["wichtig", "erledigt", "bleibt", "geplant", "browser"] {
        gmail.add(id, &["INBOX", "UNREAD"]);
        gmail.date(id, now - 60);
    }
    let sync = account.sync_mail_now().await.unwrap();
    assert_eq!(new(&sync).len(), 5);
    assert_eq!(setup.sorted_by_rules().await, ["erledigt", "wichtig"]);
    // Gemeldet wird erst danach; was weggeräumt ist, meldet sich nicht.
    let unread = db::unread_messages_in_folder(setup.db(), &setup.id, "INBOX", new(&sync)).await;
    let unread = unread.unwrap().into_iter().map(|m| m.id).collect();
    assert_eq!(sorted(unread), ["bleibt", "browser", "geplant", "wichtig"]);

    let start = format_utc(now + DAY);
    assert!(account.plan_mail("geplant", &start).await.unwrap());
    sent(&account).await;
    gmail.unlabel("browser", &["INBOX"]);
    account.sync_mail_now().await.unwrap();
    assert_eq!(setup.run_rules_at(&account, now + DAY).await, 0);
    assert_eq!(setup.run_rules_at(&account, now + 2 * DAY).await, 1);
    sent(&account).await;
    assert_eq!(gmail.labels_of("bleibt").unwrap(), ["UNREAD"]);
    assert_eq!(
        sorted(setup.mails("INBOX").await),
        ["alt", "geplant", "wichtig"]
    );
    let all = ["wichtig", "erledigt", "bleibt", "geplant", "browser"];
    assert_settled(&setup, &account, &all).await;
    setup.pair.close().await;
}

/// Was jemand im Browser tut, während die Änderung der Regel noch wartet.
#[tokio::test]
async fn what_happens_in_the_browser_meanwhile_is_kept() {
    let setup = Setup::new("gmail-regeln-browser").await;
    let gmail = &setup.gmail;
    gmail.mailbox().labels = vec![("Label_1".to_owned(), "Verein".to_owned())];
    gmail.add("alt", &["INBOX"]);
    let account = setup
        .with_rule(&always(vec![RuleAction::MarkRead, RuleAction::Archive]))
        .await;
    gmail.fill("m", 6, &["INBOX", "UNREAD"]);
    assert_eq!(account.sync_mail_now().await.unwrap().sorted, 6);

    gmail.unlabel("m-1", &["UNREAD"]);
    gmail.unlabel("m-2", &["INBOX"]);
    gmail.label("m-2", &["Label_1"]);
    gmail.delete("m-3");
    gmail.label("m-4", &["STARRED"]);
    gmail.label("m-5", &["TRASH"]);
    gmail.unlabel("m-5", &["INBOX"]);
    gmail.label("m-6", &["SPAM"]);
    gmail.unlabel("m-6", &["INBOX"]);
    assert_eq!(account.sync_mail_now().await.unwrap().sorted, 0);
    sent(&account).await;
    account.sync_mail_now().await.unwrap();
    assert!(gmail.labels_of("m-1").unwrap().is_empty());
    assert_eq!(gmail.labels_of("m-2").unwrap(), ["Label_1"]);
    assert_eq!(gmail.labels_of("m-3"), None);
    assert_eq!(gmail.labels_of("m-4").unwrap(), ["STARRED"]);
    // Anders als bei einer Aktion von Hand bleibt sie, wohin sie jemand gelegt hat.
    for (id, label) in [("m-5", "TRASH"), ("m-6", "SPAM")] {
        assert_eq!(gmail.labels_of(id).unwrap(), [label]);
        assert!(place(&setup, id).await.starts_with(label));
    }
    assert_settled(
        &setup,
        &account,
        &["m-1", "m-2", "m-3", "m-4", "m-5", "m-6"],
    )
    .await;
    setup.pair.close().await;
}

// ---------- Bedingungen ----------

/// Der Text kommt nur, wenn er entscheidet, und höchstens einmal.
#[tokio::test]
async fn the_text_is_fetched_only_when_it_decides() {
    let setup = Setup::new("gmail-regeln-text").await;
    let gmail = &setup.gmail;
    gmail.add("alt", &["INBOX"]);
    let both = |domain: &str| Condition::Group {
        mode: GroupMode::All,
        items: vec![from(domain), says("Text von")],
    };
    let account = setup
        .with_rule(&rule(both("anders.example"), vec![RuleAction::Trash]))
        .await;
    gmail.take_whole();

    // Wenige kommen ohnehin ganz.
    setup
        .add_rule(
            "r-2",
            &rule(both("example.org"), vec![RuleAction::MarkRead]),
        )
        .await;
    gmail.fill("wenige", 2, &["INBOX", "UNREAD"]);
    account.sync_mail_now().await.unwrap();
    assert_eq!(sorted(gmail.take_whole()), ["wenige-1", "wenige-2"]);
    assert!(marked_for_rules(&setup).await.is_empty());

    // Viele kommen ohne Text. Beim dritten fällt Gmail aus: Die übrigen warten.
    gmail.fill("viele", 20, &["INBOX", "UNREAD"]);
    let (known, asked) = (Mutex::new(HashSet::new()), AtomicUsize::new(0));
    gmail.mailbox().refuse = Some(Box::new(move |path| {
        let is_text =
            path.starts_with("messages/") && !known.lock().unwrap().insert(path.to_owned());
        (is_text && asked.fetch_add(1, Relaxed) >= 2).then(|| refusal(503, "backendError"))
    }));
    assert_eq!(account.sync_mail_now().await.unwrap().sorted, 2);
    assert_eq!(marked_for_rules(&setup).await.len(), 18);
    refuse_nothing(gmail);
    assert_eq!(account.sync_mail_now().await.unwrap().sorted, 18);
    assert!(marked_for_rules(&setup).await.is_empty());
    assert_eq!(sorted(gmail.take_whole()), sorted(ids("viele", 20, 1)));

    // Ob der Text zählt, entscheidet erst der Absender.
    let other = rule(both("anders.example"), vec![RuleAction::MarkRead]);
    let changed = db::update_mail_rule(setup.db(), &setup.id, "r-2", "r-2", &other).await;
    assert!(changed.unwrap());
    gmail.fill("andere", 20, &["INBOX", "UNREAD"]);
    assert_eq!(account.sync_mail_now().await.unwrap().sorted, 0);
    assert!(marked_for_rules(&setup).await.is_empty());
    assert!(gmail.take_whole().is_empty());
    setup.pair.close().await;
}

/// Was Bedingungen an einer Mail sehen können, außer ihrem Text.
fn seen(mail: &Message) -> String {
    let people = |list: &Option<Vec<Recipient>>| {
        let people = list.iter().flatten();
        let people = people.map(|r| (r.name.clone(), r.address.clone()));
        people.collect::<Vec<_>>()
    };
    format!(
        "{:?} {:?} {:?} {:?} {:?} {:?}",
        mail.subject,
        mail.from,
        people(&mail.to_recipients),
        people(&mail.cc_recipients),
        mail.importance,
        mail.has_attachments,
    )
}

/// Dieselben Mails in einem Postfach bei Gmail und in einem mit IMAP.
#[tokio::test]
async fn conditions_see_the_same_as_with_imap() {
    let Some(imap) = imap::mailbox_tests::Setup::new("").await else {
        return;
    };
    let plain = "Content-Type: text/plain\n\nText\n";
    let with_part = |part: &str| {
        format!(
            "MIME-Version: 1.0\nContent-Type: multipart/mixed; boundary=x\n\n\
             --x\n{plain}\n--x\n{part}\n--x--\n"
        )
    };
    let pdf = with_part(
        "Content-Type: application/pdf; name=\"a.pdf\"\n\
         Content-Disposition: attachment; filename=\"a.pdf\"\n\n%PDF",
    );
    let logo =
        with_part("Content-Type: image/png\nContent-ID: <logo>\nContent-Disposition: inline\n\nx");
    let calendar = with_part("Content-Type: text/calendar; method=REQUEST\n\nBEGIN:VCALENDAR");
    let mails: [(&str, &str); 8] = [
        ("To: jana@example.org\nImportance: high\n", plain),
        ("To: jana@example.org\nX-Priority: 5 (Lowest)\n", plain),
        ("To: jana@example.org\nImportance: normal\n", plain),
        (
            "To: \"Beispiel, Jana\" <Jana@Example.org>, bernd@example.org\n\
             Cc: =?utf-8?q?J=C3=BCrgen?= <juergen@example.org>\n",
            plain,
        ),
        ("Cc: Jana <jana@example.org>\n", &pdf),
        ("To: undisclosed-recipients:;\n", &logo),
        (
            "To: Verein: jana@example.org, bernd@example.org;\n",
            &calendar,
        ),
        ("", plain),
    ];
    let mail = |n: usize, (fields, rest): &(&str, &str)| {
        format!(
            "From: =?utf-8?q?M=C3=BCller?= <mueller@example.org>\nSubject: Mail {n}\n\
             Message-ID: <{n}@example.org>\nDate: Fri, 25 Dec 2026 10:00:00 +0100\n{fields}{rest}"
        )
    };

    let setup = Setup::new("gmail-regeln-imap").await;
    let gmail = &setup.gmail;
    let account = setup.added().await;
    account.sync_mail_now().await.unwrap();
    // Kommen viele auf einmal, sind es nur die Kopfzeilen.
    for (prefix, others) in [("ganz", 0), ("kopf", 20)] {
        gmail.fill(&format!("{prefix}-sonst"), others, &["INBOX"]);
        for (n, parts) in mails.iter().enumerate() {
            let id = format!("{prefix}-{n}");
            gmail.add(&id, &["INBOX"]);
            gmail.set_whole(&id, mail(n, parts).replace('\n', "\r\n").as_bytes());
            // Gmails Suche sieht Anhänge wie die Mail selbst.
            if parts.1 == pdf || parts.1 == calendar {
                gmail.attach_to(&id);
            }
        }
        account.sync_mail_now().await.unwrap();
    }
    assert_eq!(gmail.take_whole().len(), mails.len());

    for (n, parts) in mails.iter().enumerate() {
        imap.server.deliver("", &mail(n, parts));
    }
    imap.folders().await;
    imap.sync("INBOX").await;
    let expected = imap.mails("INBOX").await;
    assert_eq!(expected.len(), mails.len());
    for n in 0..mails.len() {
        for prefix in ["ganz", "kopf"] {
            let id = format!("{prefix}-{n}");
            let found = db::get_message(setup.db(), &setup.id, &id).await.unwrap();
            let expected = &expected[&format!("Mail {n}")];
            assert_eq!(seen(&found.unwrap()), seen(expected), "{id}");
        }
    }
    setup.pair.close().await;
}

/// Was ein Google-Konto nicht kann, lässt sich auch nicht speichern.
#[tokio::test]
async fn rules_gmail_cannot_follow_are_refused() {
    let setup = Setup::new("gmail-regeln-speichern").await;
    let account = with_rules_on(setup.added().await);
    account.sync_mail_now().await.unwrap();
    let capabilities = account.capabilities();
    let contact = || Condition::Contact { known: true };
    let nested = Condition::Group {
        mode: GroupMode::None,
        items: vec![contact()],
    };
    let folder_id = "Label_1".to_owned();
    let categories = vec!["Projekt".to_owned()];
    let cases = [
        (
            always(vec![RuleAction::Move { folder_id }]),
            Some(texts::rules::no_folders()),
        ),
        (
            always(vec![RuleAction::Categorize { categories }]),
            Some(texts::rules::no_categories()),
        ),
        (
            rule(contact(), vec![RuleAction::Archive]),
            Some(texts::rules::contacts_unsupported()),
        ),
        (
            rule(nested, vec![RuleAction::MarkRead]),
            Some(texts::rules::contacts_unsupported()),
        ),
        (
            always(vec![RuleAction::MarkRead, RuleAction::Archive]),
            None,
        ),
        (always(vec![RuleAction::Flag, RuleAction::Trash]), None),
    ];
    for (definition, reason) in cases {
        let problem = rules::supported(&definition, capabilities).err();
        assert_eq!(problem.as_deref(), reason, "{definition:?}");
    }
    // Die beiden Ziele gibt es.
    let targets = sync::rules::rule_targets(setup.db(), &setup.id).await;
    let targets = targets.unwrap();
    for action in [RuleAction::Archive, RuleAction::Trash] {
        assert_eq!(always(vec![action]).validate(&targets), Ok(()));
    }
    setup.pair.close().await;
}
