//! Senden über Gmail: genau einmal, auch wenn Antworten verloren gehen, das Programm endet oder
//! jemand im Browser dazwischenkommt. Gmail ist nachgebaut (`google::test_server`), die Mails sind
//! erfunden.

use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant};

use serde_json::json;
use tokio::sync::mpsc::unbounded_channel;
use wiremock::ResponseTemplate;

use super::gmail_actions_tests::{Dice, act_on};
use super::gmail_drafts_tests::{Drafts, browser_draft, person, read, rich_draft};
use super::*;
use crate::civil::{format_utc, format_wall};
use crate::db::{OutboxEntry, OutboxStatus};
use crate::google::test_server::refusal;
use crate::mail_header::Header;
use crate::model::MailAction;
use crate::sync::OutboxReport;

const SEND: &str = "drafts/send";

/// Eine fertige Mail, deren Betreff und Text `text` ist.
fn content(text: &str) -> DraftContent {
    let mut content = gmail_drafts_tests::content(text);
    content.to = vec![person("bernd@example.org")];
    content
}

/// Wie es nach einem Lauf um eine Mail steht.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Sent,
    Waiting,
    Unclear,
    Failed,
}

impl Drafts {
    /// Jemand drückt auf „Senden“. Ein Entwurf geht als solcher hinaus.
    async fn queue(&self, id: &str, kind: ComposeKind, content: &DraftContent) {
        let (db, account_id) = (self.setup.db(), &self.setup.id);
        if self.entry(id).await.is_some() {
            let queued = db::queue_draft(db, account_id, id, content, None).await;
            assert!(queued.unwrap());
            return;
        }
        let source = (kind != ComposeKind::New).then_some("m-1");
        db::insert_outbox(db, account_id, id, kind, source, content, None)
            .await
            .unwrap();
    }

    async fn queue_new(&self, id: &str) {
        self.queue(id, ComposeKind::New, &content("Probe")).await;
    }

    /// Die Wartezeit nach einem gescheiterten Versuch ist vorbei.
    async fn wait(&self) {
        sqlx::query(
            "UPDATE outbox SET next_attempt_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '-1 second')
             WHERE account_id = ?",
        )
        .bind(&self.setup.id)
        .execute(self.setup.db())
        .await
        .unwrap();
    }

    async fn state_of(&self, id: &str) -> State {
        match self.entry(id).await.map(|entry| entry.status) {
            None => State::Sent,
            Some(OutboxStatus::Queued) => State::Waiting,
            Some(OutboxStatus::Unclear) => State::Unclear,
            Some(OutboxStatus::Failed) => State::Failed,
            Some(OutboxStatus::Draft) => panic!("{id} ist ein Entwurf"),
        }
    }

    /// Ein Lauf der Outbox, sobald die Mail wieder an der Reihe ist.
    async fn next_try(&self, id: &str) -> State {
        self.wait().await;
        self.upload().await;
        self.state_of(id).await
    }

    /// So viele Mails gingen hinaus, von hier und im Browser.
    fn count_sent(&self) -> usize {
        self.gmail.mailbox().count("SENT")
    }

    fn sent_from_here(&self) -> usize {
        self.gmail.mailbox().sent.len()
    }

    fn take_send_requests(&self) -> usize {
        let requests = self.gmail.take_requests();
        requests.iter().filter(|request| *request == SEND).count()
    }

    /// Lokale Mails unter „Gesendet“.
    async fn sent_folder(&self) -> Vec<String> {
        sqlx::query_scalar(
            "SELECT id FROM message WHERE account_id = ? AND folder_id = 'SENT' ORDER BY id",
        )
        .bind(&self.setup.id)
        .fetch_all(self.setup.db())
        .await
        .unwrap()
    }

    /// Die Anfrage zum Senden scheitert, bevor sie etwas bewirkt, und niemand sagt, woran.
    fn swallow_send(&self) {
        self.refuse_send(|| ResponseTemplate::new(503));
    }

    fn refuse_send(&self, answer: impl Fn() -> ResponseTemplate + Send + 'static) {
        self.gmail.mailbox().refuse = Some(Box::new(move |path| (path == SEND).then(&answer)));
    }

    fn answer_normally(&self) {
        let mut mailbox = self.gmail.mailbox();
        mailbox.refuse = None;
        mailbox.rewrite = None;
    }
}

fn limit(message: &str) -> ResponseTemplate {
    ResponseTemplate::new(429).set_body_json(json!({ "error": {
        "code": 429,
        "message": message,
        "errors": [{ "domain": "usageLimits", "reason": "rateLimitExceeded", "message": message }],
    }}))
}

// ---------- Ohne Zwischenfälle ----------

#[tokio::test]
async fn the_draft_of_a_waiting_mail_is_not_deleted_from_a_list() {
    let drafts = Drafts::new("senden-entwurf-loeschen").await;
    drafts.write("a", "Probe").await;
    drafts.upload().await;
    let [draft] = &drafts.folder().await[..] else {
        panic!("Genau einen Entwurf erwartet");
    };
    drafts.queue_new("a").await;

    let refused = act_on(&drafts.state, "DRAFT", &[draft], false, &MailAction::Delete).await;
    assert!(matches!(refused.unwrap_err().kind, ErrorKind::Invalid));
    assert_eq!(drafts.gmail.drafts().len(), 1);
    assert_eq!(drafts.setup.count("pending_op").await, 0);
    drafts.close().await;
}

#[tokio::test]
async fn every_kind_of_mail_goes_out_exactly_once() {
    let drafts = Drafts::new("senden").await;
    let kinds = [
        (ComposeKind::New, "Neues", false),
        (ComposeKind::Reply, "AW: Chorprobe", true),
        (ComposeKind::ReplyAll, "Re: Chorprobe", true),
        (ComposeKind::Forward, "WG: Chorprobe", true),
        (ComposeKind::Reply, "Ganz anderes", false),
    ];
    let mut count = 0;
    for (kind, subject, joins) in kinds {
        for was_draft in [false, true] {
            let content = content(subject);
            if was_draft {
                let source = (kind != ComposeKind::New).then_some("m-1");
                drafts.save_as("a", kind, source, &content).await;
                assert_eq!(drafts.upload().await.drafts_uploaded, 1);
            }
            let draft = was_draft.then(|| drafts.gmail.raw_draft(&drafts.gmail.drafts()[0].id));
            drafts.queue("a", kind, &content).await;
            drafts.gmail.take_requests();
            drafts.gmail.take_uploads();
            let report = drafts.upload().await;
            let expected = OutboxReport {
                sent: 1,
                ..OutboxReport::default()
            };
            assert_eq!(report, expected, "{subject} {was_draft}");
            assert_eq!(drafts.take_send_requests(), 1);
            count += 1;
            assert_eq!(drafts.count_sent(), count);
            assert_eq!(drafts.entry("a").await, None);
            drafts.nothing().await;

            // Hinaus geht die fertige Mail, nicht der Stand des Entwurfs.
            let [upload] = &drafts.gmail.take_uploads()[..] else {
                panic!("{subject} {was_draft}");
            };
            let sent = read(upload.mail.clone()).await;
            assert_eq!(sent.bcc, [person("chefin@example.org")]);
            let id = |raw: &[u8]| {
                let mut message = Message::default();
                Header::read(raw).fill(&mut message);
                message.internet_message_id.unwrap()
            };
            assert!(was_draft == draft.is_some_and(|draft| id(&draft) != id(&upload.mail)));

            // Der Abgleich folgt sofort und bringt sie in die Unterhaltung.
            drafts.state.sync_soon.notified().await;
            drafts.sync().await;
            drafts.nothing().await;
            let id = drafts.gmail.mailbox().sent.last().unwrap().clone();
            assert_eq!(drafts.sent_folder().await.len(), count);
            let sent = db::get_message(drafts.setup.db(), &drafts.setup.id, &id);
            let sent = sent.await.unwrap().unwrap();
            assert_eq!(
                sent.conversation_id == Some(drafts.gmail.thread_of("m-1")),
                joins,
                "{subject} {was_draft}"
            );
        }
    }
    drafts.close().await;
}

/// Eine Mail an sich selbst ist neu im Posteingang, liegt auch unter „Gesendet“ und meldet sich
/// nur einmal.
#[tokio::test]
async fn a_mail_to_oneself_arrives_once() {
    let drafts = Drafts::new("senden-an-sich").await;
    let mut content = content("Merkzettel");
    content.to = vec![person("jana@example.org")];
    drafts.queue("a", ComposeKind::New, &content).await;
    assert_eq!(drafts.upload().await.sent, 1);
    let id = drafts.gmail.mailbox().sent[0].clone();
    let synced = drafts.state.sync_mail_now().await.unwrap();
    assert_eq!(synced.new_in_inbox.unwrap().1, [id.as_str()]);
    let synced = drafts.state.sync_mail_now().await.unwrap();
    assert_eq!(synced.new_in_inbox.unwrap().1, Vec::<String>::new());
    let here = db::message_ids(drafts.setup.db(), &drafts.setup.id).await;
    let here = here.unwrap().into_iter().filter(|known| *known == id);
    assert_eq!(here.count(), 1);
    drafts.close().await;
}

#[tokio::test]
async fn a_mail_can_be_recalled_until_its_time_has_come() {
    let drafts = Drafts::new("senden-zurueck").await;
    let (db, account_id) = (drafts.setup.db(), &drafts.setup.id);
    let later = format!("{}.000Z", format_wall(now_seconds() + 30));
    for was_uploaded in [false, true] {
        let content = content("Doch nicht");
        drafts.save("a", &content).await;
        if was_uploaded {
            drafts.upload().await;
        }
        let at = Some(later.as_str());
        assert!(
            db::queue_draft(db, account_id, "a", &content, at)
                .await
                .unwrap()
        );
        assert_eq!(drafts.upload().await.sent, 0);
        assert!(db::recall_outbox(db, account_id, "a").await.unwrap());
        drafts.upload().await;
        assert_eq!(drafts.listed().await.len(), 1);
        assert_eq!(drafts.gmail.drafts().len(), 1);
        drafts.discard("a").await;
        drafts.nothing().await;

        // Wer das Programm während der Bedenkzeit beendet, hat gesendet.
        drafts.save("b", &content).await;
        assert!(
            db::queue_draft(db, account_id, "b", &content, at)
                .await
                .unwrap()
        );
        assert_eq!(db::hurry_outbox(db, account_id, 30).await.unwrap(), 1);
        assert!(!db::recall_outbox(db, account_id, "b").await.unwrap());
        assert_eq!(drafts.upload().await.sent, 1);
    }
    assert_eq!((drafts.count_sent(), drafts.sent_from_here()), (2, 2));
    drafts.close().await;
}

// ---------- Abbrüche ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Break {
    /// Die Anfrage kommt nie an.
    Refused,
    /// Sie wirkt, aber ihre Antwort geht verloren.
    Lost,
    /// Sie wirkt, und das Programm endet, bevor die Antwort da ist.
    Killed,
}

/// Jede Anfrage auf dem Weg hinaus scheitert einmal, auf jede Art. Am Ende ging die Mail genau
/// einmal hinaus, und nichts bleibt offen: Gmail weiß immer, was aus dem Entwurf wurde.
#[tokio::test]
async fn wherever_it_breaks_off_the_mail_goes_out_once() {
    let mut runs = Vec::new();
    for how in [Break::Refused, Break::Lost, Break::Killed] {
        for was_draft in [false, true] {
            runs.push(tokio::spawn(break_everywhere(how, was_draft)));
        }
    }
    for run in runs {
        run.await.unwrap();
    }
}

async fn break_everywhere(how: Break, was_draft: bool) {
    let mut drafts = Drafts::new(&format!("senden-abbruch-{how:?}-{was_draft}")).await;
    drafts.gmail.mailbox().replaces_message_ids = was_draft;
    for n in 0.. {
        let what = format!("{how:?} {was_draft} {n}");
        let id = format!("a-{n}");
        let content = content("AW: Chorprobe");
        if was_draft {
            let (kind, source) = (ComposeKind::Reply, Some("m-1"));
            drafts.save_as(&id, kind, source, &content).await;
            drafts.upload().await;
        }
        drafts.queue(&id, ComposeKind::Reply, &content).await;
        let before = drafts.count_sent();
        let is_hit = drafts.break_at(n, how).await;
        if n % 2 == 0 {
            drafts.restart().await;
        }
        if n % 3 == 0 {
            drafts.sync().await;
        }
        if is_hit && how != Break::Killed {
            // Nichts wird sofort wiederholt.
            drafts.gmail.take_requests();
            drafts.upload().await;
            assert_eq!(drafts.take_send_requests(), 0, "{what}");
        }
        for _ in 0..3 {
            if drafts.entry(&id).await.is_some() {
                drafts.next_try(&id).await;
            }
        }
        assert_eq!(drafts.state_of(&id).await, State::Sent, "{what}");
        assert_eq!(drafts.count_sent(), before + 1, "{what}");
        drafts.sync().await;
        drafts.nothing().await;
        if !is_hit {
            assert!(n >= 4, "{n}");
            break;
        }
    }
    drafts.close().await;
}

impl Drafts {
    /// Arbeitet die Outbox ab, wobei die Anfrage `n` scheitert. `false`, wenn es so viele nicht
    /// gab.
    async fn break_at(&self, n: usize, how: Break) -> bool {
        let (seen, mut told) = unbounded_channel();
        let count = AtomicUsize::new(0);
        let is_hit = move || {
            let is_hit = count.fetch_add(1, Relaxed) == n;
            if is_hit {
                seen.send(()).unwrap();
            }
            is_hit
        };
        if how == Break::Refused {
            self.gmail.mailbox().refuse = Some(Box::new(move |_| {
                is_hit().then(|| ResponseTemplate::new(503))
            }));
        } else {
            self.gmail.mailbox().rewrite = Some(Box::new(move |_, answer| match is_hit() {
                true if how == Break::Lost => ResponseTemplate::new(503),
                true => answer.set_delay(Duration::from_secs(60)),
                false => answer,
            }));
        }
        let is_hit = tokio::select! {
            biased;
            Some(()) = told.recv(), if how == Break::Killed => true,
            _ = self.upload() => told.try_recv().is_ok(),
        };
        self.answer_normally();
        is_hit
    }
}

/// Ein Abgleich, der zu irgendeinem Zeitpunkt dazwischenkommt, ändert nichts.
#[tokio::test]
async fn a_sync_may_come_in_anywhere() {
    for was_draft in [false, true] {
        let drafts = Drafts::new(&format!("senden-abgleich-{was_draft}")).await;
        for n in 0.. {
            let id = format!("a-{n}");
            if was_draft {
                drafts.save(&id, &content("Probe")).await;
                drafts.upload().await;
            }
            drafts.queue_new(&id).await;
            let send = async {
                assert_eq!(drafts.upload().await.sent, 1, "{was_draft} {n}");
            };
            let is_hit = drafts.syncing_at(n, send).await;
            drafts.nothing().await;
            drafts.sync().await;
            drafts.nothing().await;
            assert_eq!(drafts.count_sent(), n + 1, "{was_draft} {n}");
            assert_eq!(drafts.sent_folder().await.len(), n + 1, "{was_draft} {n}");
            if !is_hit {
                assert!(n >= 3, "{n}");
                break;
            }
        }
        drafts.close().await;
    }
}

// ---------- Offener Ausgang ----------

/// Was im Browser geschieht, solange offen ist, was aus der Anfrage wurde.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Meanwhile {
    Nothing,
    /// Der Entwurf wird geändert, gelöscht oder gesendet.
    Edits,
    Deletes,
    Sends,
    /// Statt des gelöschten Entwurfs geht eine andere Antwort an dieselben hinaus.
    SendsAnother,
    /// Die schon gesendete Mail kommt in den Papierkorb oder verschwindet ganz.
    TrashesSent,
    DeletesSent,
}

#[tokio::test]
async fn an_open_outcome_is_settled_by_looking() {
    use Meanwhile::*;
    let cases = [
        // (kam die Anfrage an, was geschieht, wie es ausgeht, so viele Mails gingen hinaus)
        (false, Nothing, State::Sent, 1),
        (false, Edits, State::Unclear, 0),
        (false, Deletes, State::Unclear, 0),
        (false, Sends, State::Sent, 1),
        (false, SendsAnother, State::Unclear, 1),
        (true, Nothing, State::Sent, 1),
        (true, TrashesSent, State::Sent, 1),
        (true, DeletesSent, State::Unclear, 0),
    ];
    let mut runs = Vec::new();
    for (at, (arrived, meanwhile, state, count)) in cases.into_iter().enumerate() {
        for variant in 0..8 {
            let (expires, syncs) = (variant & 1 != 0, variant & 2 != 0);
            let replaces = variant & 4 != 0;
            runs.push(tokio::spawn(async move {
                let what = format!("{arrived} {meanwhile:?} {expires} {syncs} {replaces}");
                let drafts = Drafts::new(&format!("senden-offen-{at}-{variant}")).await;
                drafts.gmail.mailbox().replaces_message_ids = replaces;
                let mut content = content("AW: Chorprobe");
                content.body_html = "<p>Ja gern</p>".into();
                drafts.queue("a", ComposeKind::Reply, &content).await;
                match arrived {
                    true => drafts.lose_answer(SEND),
                    false => drafts.swallow_send(),
                }
                let report = drafts.upload().await;
                assert_eq!((report.sent, report.deferred), (0, 1), "{what}");
                assert!(drafts.entry("a").await.unwrap().send_attempted, "{what}");
                drafts.answer_normally();
                drafts.act(meanwhile);
                if expires {
                    drafts.gmail.expire();
                }
                if syncs {
                    drafts.sync().await;
                }
                drafts.gmail.take_requests();
                assert_eq!(drafts.next_try("a").await, state, "{what}");
                let resends = usize::from((arrived, meanwhile) == (false, Nothing));
                assert_eq!(drafts.take_send_requests(), resends, "{what}");
                assert_eq!(drafts.count_sent(), count, "{what}");
                // Von selbst ändert sich daran nichts mehr.
                assert_eq!(drafts.next_try("a").await, state, "{what}");
                assert_eq!(drafts.take_send_requests(), 0, "{what}");
                let left = usize::from(meanwhile == Edits);
                assert_eq!(drafts.gmail.drafts().len(), left, "{what}");
                drafts.close().await;
            }));
        }
    }
    for run in runs {
        run.await.unwrap();
    }
}

impl Drafts {
    fn act(&self, meanwhile: Meanwhile) {
        let sent = self.gmail.mailbox().sent.last().cloned();
        match meanwhile {
            Meanwhile::Nothing => {}
            Meanwhile::Edits => self
                .gmail
                .edit_draft("r-1", &browser_draft("Aus dem Browser")),
            Meanwhile::Deletes => self.gmail.delete_draft("r-1"),
            Meanwhile::Sends => self.gmail.send_draft("r-1"),
            Meanwhile::SendsAnother => {
                let other = String::from_utf8(self.gmail.raw_draft("r-1")).unwrap();
                let other = other.replace("Ja gern", "Lieber nicht");
                self.gmail.delete_draft("r-1");
                let other = self.gmail.write_draft(Some("m-1"), other.as_bytes());
                self.gmail.send_draft(&other);
            }
            Meanwhile::TrashesSent => self.gmail.label(&sent.unwrap(), &["TRASH"]),
            Meanwhile::DeletesSent => self.gmail.delete(&sent.unwrap()),
        }
    }

    /// Eine Mail `id`, deren Ausgang offen blieb.
    async fn leave_open(&self, id: &str) {
        self.queue_new(id).await;
        self.swallow_send();
        self.upload().await;
        self.answer_normally();
        let draft = self.gmail.drafts().pop().unwrap();
        self.gmail.delete_draft(&draft.id);
        assert_eq!(self.next_try(id).await, State::Unclear);
        self.gmail.take_requests();
    }
}

#[tokio::test]
async fn the_user_decides_what_becomes_of_an_open_outcome() {
    let drafts = Drafts::new("senden-unklar").await;
    let (db, account_id) = (drafts.setup.db(), &drafts.setup.id);

    // „Erneut senden“ legt den Entwurf neu an.
    drafts.leave_open("a").await;
    assert!(db::requeue_outbox(db, account_id, "a").await.unwrap());
    assert_eq!(drafts.upload().await.sent, 1);
    assert_eq!(drafts.sent_from_here(), 1);
    drafts.nothing().await;

    // „Als gesendet ablegen“ fragt Gmail nicht mehr.
    drafts.leave_open("b").await;
    assert!(db::confirm_outbox(db, account_id, "b").await.unwrap());
    drafts.gmail.take_requests();
    assert_eq!(drafts.upload().await.sent, 1);
    assert_eq!(drafts.gmail.take_requests(), Vec::<String>::new());
    assert_eq!(drafts.sent_from_here(), 1);

    drafts.leave_open("c").await;
    drafts.state.discard_mail("c").await.unwrap();
    assert_eq!(drafts.sent_from_here(), 1);
    drafts.sync().await;
    drafts.nothing().await;
    drafts.close().await;
}

/// „Verwerfen“, solange Daylane noch nicht nachgesehen hat: Der Entwurf verschwindet, falls er noch
/// da ist, und eine gesendete Mail bleibt.
#[tokio::test]
async fn discarding_during_an_open_outcome_leaves_no_draft() {
    for arrived in [false, true] {
        for is_offline in [false, true] {
            let what = format!("{arrived} {is_offline}");
            let drafts = Drafts::new(&format!("senden-offen-weg-{what}")).await;
            drafts.queue_new("a").await;
            match arrived {
                true => drafts.lose_answer(SEND),
                false => drafts.swallow_send(),
            }
            drafts.upload().await;
            drafts.answer_normally();
            if is_offline {
                drafts.go_offline();
            }
            drafts.state.discard_mail("a").await.unwrap();
            drafts.go_online();
            drafts.state.process_pending_now().await.unwrap();
            drafts.sync().await;
            drafts.nothing().await;
            assert_eq!(drafts.entry("a").await, None, "{what}");
            assert_eq!(drafts.count_sent(), usize::from(arrived), "{what}");
            drafts.close().await;
        }
    }
}

/// Stundenlang ist Gmail nicht zu erreichen. Die Mail wartet, statt als gescheitert zu gelten.
#[tokio::test]
async fn hours_without_gmail_change_nothing() {
    for arrived in [false, true] {
        let mut drafts = Drafts::new(&format!("senden-lange-{arrived}")).await;
        drafts.queue_new("a").await;
        match arrived {
            true => drafts.lose_answer(SEND),
            false => drafts.swallow_send(),
        }
        drafts.upload().await;
        drafts.answer_normally();
        drafts.go_offline();
        for n in 0..8 {
            assert_eq!(drafts.next_try("a").await, State::Waiting, "{arrived} {n}");
            if n == 4 {
                drafts.restart().await;
            }
        }
        drafts.go_online();
        assert_eq!(drafts.next_try("a").await, State::Sent);
        assert_eq!(drafts.count_sent(), 1, "{arrived}");
        drafts.close().await;
    }
}

/// Lehnt Gmail auch das Nachsehen ab, heißt es nicht, die Mail sei nicht gesendet.
#[tokio::test]
async fn what_cannot_be_looked_up_stays_open() {
    let drafts = Drafts::new("senden-blind").await;
    drafts.queue_new("a").await;
    drafts.lose_answer(SEND);
    drafts.upload().await;
    drafts.answer_normally();
    drafts.gmail.mailbox().refuse = Some(Box::new(|path| {
        let is_look = path.starts_with("drafts/");
        is_look.then(|| refusal(403, "forbidden"))
    }));
    assert_eq!(drafts.next_try("a").await, State::Unclear);
    assert_eq!(drafts.sent_from_here(), 1);
    drafts.close().await;
}

// ---------- Im Browser gesendet, bevor Daylane es versucht ----------

/// Dieselbe Mail, auch an Emil.
fn with_copy_to(raw: &[u8]) -> Vec<u8> {
    let raw = String::from_utf8_lossy(raw);
    let copied = match raw.contains("\nCc: ") {
        true => raw.replacen("\nCc: ", "\nCc: emil@example.org, ", 1),
        false => format!("Cc: emil@example.org\r\n{raw}"),
    };
    copied.into_bytes()
}

/// Dieselbe Mail mit einem anderen Betreff.
fn renamed(raw: &[u8]) -> Vec<u8> {
    let raw = String::from_utf8_lossy(raw);
    raw.replacen("Subject: ", "Subject: Neu: ", 1).into_bytes()
}

/// Worauf eine Mail wartet, deren Entwurf schon bei Gmail liegt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wait {
    /// Auf ihre Zeit: geplant oder in der Bedenkzeit.
    Time,
    Network,
    Limit,
}

/// Woher der Entwurf stammt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Origin {
    New,
    Reply,
    /// Im Browser begonnen und hier fortgesetzt.
    Browser,
}

/// Was im Browser mit dem Entwurf geschieht.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Act {
    Sends,
    /// Bei Gmail liegt noch ein älterer Stand, und der geht hinaus.
    SendsOlder,
    /// Kommt jemand dazu oder ist der Betreff ein anderer, ist es nicht mehr dieselbe Mail.
    SendsWithCopy,
    SendsRenamed,
    Deletes,
}

impl Drafts {
    /// Der Entwurf `a` liegt bei Gmail, und die Mail wartet.
    async fn let_wait(&self, wait: Wait, origin: Origin, act: Act) {
        let (db, account_id) = (self.setup.db(), &self.setup.id);
        let mut content = content("AW: Chorprobe");
        match origin {
            Origin::New => self.save("a", &content).await,
            Origin::Reply => {
                self.save_as("a", ComposeKind::Reply, Some("m-1"), &content)
                    .await;
            }
            Origin::Browser => {
                self.gmail.write_draft(None, &browser_draft("Chorprobe"));
                self.sync().await;
                let message_id = self.gmail.drafts()[0].message_id.clone();
                self.adopt(&message_id, "a").await;
                content = self.entry("a").await.unwrap().content;
            }
        }
        self.upload().await;
        if act == Act::SendsOlder {
            content.body_html.push_str("<p>Und noch ein Satz</p>");
        }
        let later = format!("{}.000Z", format_wall(now_seconds() + 3_600));
        let at = (wait == Wait::Time).then_some(later.as_str());
        let queued = db::queue_draft(db, account_id, "a", &content, at).await;
        assert!(queued.unwrap());
        match wait {
            Wait::Time => {}
            Wait::Network => self.go_offline(),
            Wait::Limit => self.refuse_send(|| limit("Zu viel").insert_header("retry-after", "1")),
        }
        self.upload().await;
        assert_eq!(self.state_of("a").await, State::Waiting);
        self.answer_normally();
    }

    fn do_in_browser(&self, act: Act) {
        let raw = self.gmail.raw_draft("r-1");
        match act {
            Act::Sends | Act::SendsOlder => {}
            Act::SendsWithCopy => self.gmail.edit_draft("r-1", &with_copy_to(&raw)),
            Act::SendsRenamed => self.gmail.edit_draft("r-1", &renamed(&raw)),
            Act::Deletes => return self.gmail.delete_draft("r-1"),
        }
        self.gmail.send_draft("r-1");
    }
}

#[tokio::test]
async fn what_went_out_in_the_browser_does_not_go_out_again() {
    use Act::*;
    let mut runs = Vec::new();
    for wait in [Wait::Time, Wait::Network, Wait::Limit] {
        for act in [Sends, SendsOlder, SendsWithCopy, SendsRenamed, Deletes] {
            // Vor dem Sendelimit kam die fertige Mail schon in den Entwurf.
            if (wait, act) != (Wait::Limit, SendsOlder) {
                runs.push(tokio::spawn(send_in_browser(wait, act)));
            }
        }
    }
    for run in runs {
        run.await.unwrap();
    }
}

async fn send_in_browser(wait: Wait, act: Act) {
    use Act::*;
    for (n, origin) in [Origin::New, Origin::Reply, Origin::Browser]
        .into_iter()
        .enumerate()
    {
        // Ohne Abgleich und Neustart, mit einem von beiden, mit beiden und ohne Verlauf. Bei drei
        // Arten von Entwürfen kommt jede Variante einmal vor.
        for variant in [n, (n + 2) % 4] {
            let (syncs, restarts) = (variant & 1 != 0, variant & 2 != 0);
            let what = format!("{wait:?} {act:?} {origin:?} {syncs} {restarts}");
            let mut drafts = Drafts::new(&format!("browser-{what}")).await;
            drafts.gmail.mailbox().replaces_message_ids = n % 2 == variant % 2;
            drafts.let_wait(wait, origin, act).await;
            drafts.do_in_browser(act);
            if variant == 3 {
                drafts.gmail.expire();
            }
            if syncs {
                drafts.sync().await;
            }
            if restarts {
                drafts.restart().await;
            }
            if wait == Wait::Limit {
                tokio::time::sleep(Duration::from_millis(1_100)).await;
            }
            drafts.gmail.take_requests();
            let (state, from_here) = match act {
                Sends => (State::Sent, 0),
                Deletes => (State::Sent, 1),
                _ => (State::Unclear, 0),
            };
            assert_eq!(drafts.next_try("a").await, state, "{what}");
            assert_eq!(drafts.take_send_requests(), from_here, "{what}");
            assert_eq!(drafts.sent_from_here(), from_here, "{what}");
            assert_eq!(drafts.count_sent(), 1, "{what}");
            assert_eq!(drafts.gmail.drafts(), [], "{what}");
            if state == State::Unclear {
                // Von selbst ändert sich daran nichts, auf Wunsch geht sie noch einmal hinaus.
                assert_eq!(drafts.next_try("a").await, state, "{what}");
                let (db, account_id) = (drafts.setup.db(), &drafts.setup.id);
                assert!(db::requeue_outbox(db, account_id, "a").await.unwrap());
                assert_eq!(drafts.next_try("a").await, State::Sent, "{what}");
                assert_eq!(drafts.sent_from_here(), 1, "{what}");
            }
            drafts.sync().await;
            drafts.nothing().await;
            drafts.close().await;
        }
    }
}

/// Was im Text nicht auffällt: Im Browser ging die Mail ohne den Anhang oder ohne die Blindkopie
/// hinaus, die erst hier dazukamen.
#[tokio::test]
async fn a_missing_file_or_blind_copy_is_noticed() {
    for is_file in [true, false] {
        let drafts = Drafts::new(&format!("browser-ohne-{is_file}")).await;
        let mut content = content("Probe");
        if !is_file {
            content.bcc.clear();
        }
        drafts.save("a", &content).await;
        drafts.upload().await;
        match is_file {
            true => drafts.attach_large("a").await,
            false => content.bcc = vec![person("chefin@example.org")],
        }
        drafts.queue("a", ComposeKind::New, &content).await;
        drafts.gmail.send_draft("r-1");
        assert_eq!(drafts.next_try("a").await, State::Unclear, "{is_file}");
        assert_eq!(drafts.count_sent(), 1, "{is_file}");
        drafts.close().await;
    }
}

/// Mit Anhängen, Bildern im Text und Umlauten ist es unverändert immer noch dieselbe Mail, auch
/// wenn sie hier inzwischen fortgesetzt und neu gebaut wurde.
#[tokio::test]
async fn a_rich_mail_is_recognized() {
    for is_uploaded in [false, true] {
        let drafts = Drafts::new(&format!("browser-reich-{is_uploaded}")).await;
        let draft = drafts.gmail.write_draft(Some("m-1"), &rich_draft());
        drafts.sync().await;
        let message_id = drafts.gmail.drafts()[0].message_id.clone();
        drafts.adopt(&message_id, "a").await;
        let content = drafts.entry("a").await.unwrap().content;
        if is_uploaded {
            drafts.save("a", &content).await;
            assert_eq!(drafts.upload().await.drafts_uploaded, 1);
        }
        drafts.queue("a", ComposeKind::New, &content).await;
        drafts.gmail.send_draft(&draft);
        assert_eq!(drafts.next_try("a").await, State::Sent, "{is_uploaded}");
        assert_eq!((drafts.count_sent(), drafts.sent_from_here()), (1, 0));
        drafts.close().await;
    }
}

/// Die fertige Mail ist lange unterwegs, und im Browser geht derweil hinaus, was im Entwurf lag.
/// Das fällt vor dem letzten Teil auf oder erst, wenn Gmail ihn ablehnt.
#[tokio::test]
async fn sending_in_the_browser_during_the_upload_is_noticed() {
    for part in ["parts/0", "parts/786432"] {
        for act in [
            Act::Sends,
            Act::SendsWithCopy,
            Act::SendsRenamed,
            Act::Deletes,
        ] {
            for syncs in [false, true] {
                let what = format!("{part} {act:?} {syncs}");
                let drafts = Drafts::new(&format!("browser-unterwegs-{what}")).await;
                let content = content("Probe");
                drafts.save("a", &content).await;
                drafts.attach_large("a").await;
                drafts.upload().await;
                drafts.queue("a", ComposeKind::New, &content).await;
                drafts.gmail.mailbox().meanwhile = Some(Box::new(move |path, mailbox| {
                    if path != part || !mailbox.has_draft("r-1") {
                        return;
                    }
                    let raw = mailbox.raw_draft("r-1");
                    match act {
                        Act::SendsWithCopy => mailbox.edit_draft("r-1", &with_copy_to(&raw)),
                        Act::SendsRenamed => mailbox.edit_draft("r-1", &renamed(&raw)),
                        _ => {}
                    }
                    if act == Act::Deletes {
                        mailbox.remove_draft("r-1");
                    } else {
                        mailbox.send_draft("r-1");
                    }
                }));
                assert_eq!(drafts.upload().await.deferred, 1, "{what}");
                assert_eq!(drafts.gmail.drafts(), [], "{what}");
                if syncs {
                    drafts.sync().await;
                }
                let (state, from_here) = match act {
                    Act::Sends => (State::Sent, 0),
                    Act::Deletes => (State::Sent, 1),
                    _ => (State::Unclear, 0),
                };
                assert_eq!(drafts.next_try("a").await, state, "{what}");
                assert_eq!(drafts.sent_from_here(), from_here, "{what}");
                assert_eq!(drafts.count_sent(), 1, "{what}");
                drafts.close().await;
            }
        }
    }
}

/// Zwischen dem Speichern und der Anfrage zum Senden ist es noch einmal knapp.
#[tokio::test]
async fn sending_in_the_browser_just_before_is_noticed() {
    for was_draft in [false, true] {
        let drafts = Drafts::new(&format!("browser-knapp-{was_draft}")).await;
        if was_draft {
            drafts.save("a", &content("Probe")).await;
            drafts.upload().await;
        }
        drafts.queue_new("a").await;
        drafts.gmail.mailbox().rewrite = Some(Box::new(|path, answer| {
            let is_upload = path.starts_with("upload/");
            answer.set_delay(Duration::from_millis(if is_upload { 500 } else { 0 }))
        }));
        drafts.gmail.take_uploads();
        let send = async {
            while drafts.gmail.take_uploads().is_empty() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            drafts.gmail.send_draft("r-1");
        };
        let (report, ()) = tokio::join!(drafts.upload(), send);
        assert_eq!(report.deferred, 1);
        drafts.answer_normally();
        assert_eq!(drafts.next_try("a").await, State::Sent, "{was_draft}");
        assert_eq!((drafts.count_sent(), drafts.sent_from_here()), (1, 0));
        drafts.close().await;
    }
}

/// Der Entwurf kam an, die Antwort darauf nicht, und im Browser geht er hinaus, bevor Daylane
/// wieder fragt. Seine Unterhaltung kennt es dann nicht.
#[tokio::test]
async fn a_draft_sent_before_its_answer_is_found_in_any_conversation() {
    for act in [Act::Sends, Act::SendsWithCopy, Act::Deletes] {
        for variant in 0..4 {
            let (syncs, expires) = (variant & 1 != 0, variant & 2 != 0);
            let what = format!("{act:?} {syncs} {expires}");
            let drafts = Drafts::new(&format!("browser-antwort-{what}")).await;
            drafts.queue_new("a").await;
            drafts.lose_answer("upload/drafts");
            assert_eq!(drafts.upload().await.deferred, 1);
            drafts.answer_normally();
            drafts.do_in_browser(act);
            drafts.gmail.add("m-2", &["INBOX"]);
            drafts.gmail.add("m-3", &["SENT"]);
            if expires {
                drafts.gmail.expire();
            }
            if syncs {
                drafts.sync().await;
            }
            let (state, from_here) = match act {
                Act::Sends => (State::Sent, 0),
                Act::Deletes => (State::Sent, 1),
                _ => (State::Unclear, 0),
            };
            assert_eq!(drafts.next_try("a").await, state, "{what}");
            assert_eq!(drafts.sent_from_here(), from_here, "{what}");
            assert_eq!(drafts.count_sent(), 2, "{what}");
            drafts.close().await;
        }
    }
}

/// Die fertige Mail kam im Entwurf an, die Antwort darauf nicht, und mit dem Ersetzen wechselte er die
/// Unterhaltung. Auch wenn das Nachsehen einmal scheitert, sucht der nächste Versuch nicht nur in der
/// bisherigen.
#[tokio::test]
async fn a_failed_look_does_not_narrow_the_next_one() {
    for act in [Act::Sends, Act::SendsWithCopy, Act::Deletes] {
        for restarts in [false, true] {
            let what = format!("{act:?} {restarts}");
            let mut drafts = Drafts::new(&format!("browser-nochmal-{what}")).await;
            drafts.save("a", &content("Probe")).await;
            drafts.upload().await;
            let former = drafts.gmail.thread_of(&drafts.gmail.drafts()[0].message_id);
            drafts.queue_new("a").await;
            drafts.lose_answer("upload/drafts");
            assert_eq!(drafts.upload().await.deferred, 1);
            drafts.answer_normally();
            let now = drafts.gmail.thread_of(&drafts.gmail.drafts()[0].message_id);
            assert_ne!(now, former);
            drafts.do_in_browser(act);
            drafts.gmail.mailbox().refuse = Some(Box::new(|path| {
                let is_look = path.starts_with("history");
                is_look.then(|| ResponseTemplate::new(503))
            }));
            assert_eq!(drafts.next_try("a").await, State::Waiting, "{what}");
            drafts.answer_normally();
            if restarts {
                drafts.restart().await;
            }
            let (state, from_here) = match act {
                Act::Sends => (State::Sent, 0),
                Act::Deletes => (State::Sent, 1),
                _ => (State::Unclear, 0),
            };
            assert_eq!(drafts.next_try("a").await, state, "{what}");
            assert_eq!(drafts.sent_from_here(), from_here, "{what}");
            assert_eq!(drafts.count_sent(), 1, "{what}");
            drafts.close().await;
        }
    }
}

/// Zwei gleiche Mails sollen beide hinaus. Die erste ging von hier; die zweite gilt deshalb nicht
/// als im Browser gesendet.
#[tokio::test]
async fn what_went_out_from_here_is_not_taken_for_another_mail() {
    for kind in [ComposeKind::New, ComposeKind::Reply] {
        for has_arrived in [false, true] {
            let what = format!("{kind:?} {has_arrived}");
            let drafts = Drafts::new(&format!("browser-gleiche-{what}")).await;
            drafts.queue("a", kind, &content("AW: Chorprobe")).await;
            match has_arrived {
                true => drafts.refuse_send(|| refusal(400, "failedPrecondition")),
                false => drafts.refuse_uploads(),
            }
            assert_eq!(drafts.upload().await.deferred, 1);
            drafts.answer_normally();
            drafts.queue("b", kind, &content("AW: Chorprobe")).await;
            assert_eq!(drafts.upload().await.sent, 1, "{what}");
            if has_arrived {
                drafts.gmail.delete_draft("r-1");
            }
            assert_eq!(drafts.next_try("a").await, State::Sent, "{what}");
            assert_eq!(drafts.sent_from_here(), 2, "{what}");
            drafts.close().await;
        }
    }
}

/// Wer den Entwurf löscht und dann jemand anderem etwas anderes schreibt, hat die Mail nicht
/// gesendet.
#[tokio::test]
async fn another_mail_of_the_conversation_changes_nothing() {
    let drafts = Drafts::new("browser-andere").await;
    drafts
        .let_wait(Wait::Time, Origin::Reply, Act::Deletes)
        .await;
    drafts.gmail.delete_draft("r-1");
    let forwarded = browser_draft("WG: Chorprobe");
    let forwarded = String::from_utf8(forwarded).unwrap();
    let forwarded = forwarded.replace("bernd@", "emil@");
    let draft = drafts.gmail.write_draft(Some("m-1"), forwarded.as_bytes());
    drafts.gmail.send_draft(&draft);
    assert_eq!(drafts.next_try("a").await, State::Sent);
    assert_eq!((drafts.count_sent(), drafts.sent_from_here()), (2, 1));
    drafts.close().await;
}

/// Lässt sich nicht nachsehen, heißt die Mail weder gesendet noch gescheitert.
#[tokio::test]
async fn a_waiting_mail_stays_open_when_nobody_can_look() {
    for (status, state) in [(503, State::Waiting), (403, State::Unclear)] {
        let drafts = Drafts::new(&format!("browser-blind-{status}")).await;
        drafts.let_wait(Wait::Time, Origin::New, Act::Sends).await;
        drafts.gmail.send_draft("r-1");
        drafts.gmail.mailbox().refuse = Some(Box::new(move |path| {
            let is_look = path.starts_with("history");
            is_look.then(|| refusal(status, "forbidden"))
        }));
        assert_eq!(drafts.next_try("a").await, state, "{status}");
        drafts.answer_normally();
        if state == State::Waiting {
            assert_eq!(drafts.next_try("a").await, State::Sent);
        }
        assert_eq!((drafts.count_sent(), drafts.sent_from_here()), (1, 0));
        drafts.close().await;
    }
}

// ---------- Ablehnungen und Limits ----------

#[tokio::test]
async fn what_gmail_refuses_to_send_stays_with_the_reason() {
    let drafts = Drafts::new("senden-abgelehnt").await;
    let (db, account_id) = (drafts.setup.db(), &drafts.setup.id);
    for status in [400, 403] {
        drafts.queue_new("a").await;
        drafts.refuse_send(move || refusal(status, "invalidArgument"));
        assert_eq!(drafts.upload().await.failed, 1);
        let entry = drafts.entry("a").await.unwrap();
        assert_eq!(entry.status, OutboxStatus::Failed);
        assert!(entry.last_error.unwrap().contains("invalidArgument"));
        assert!(!entry.send_attempted);
        drafts.answer_normally();
        assert_eq!(drafts.next_try("a").await, State::Failed);

        assert!(db::requeue_outbox(db, account_id, "a").await.unwrap());
        assert_eq!(drafts.upload().await.sent, 1);
        drafts.nothing().await;
    }
    assert_eq!(drafts.sent_from_here(), 2);

    // Ohne klaren Grund lohnen sich ein paar Versuche.
    drafts.queue_new("b").await;
    drafts.refuse_send(|| refusal(400, "failedPrecondition"));
    for n in 0..4 {
        assert_eq!(drafts.next_try("b").await, State::Waiting, "{n}");
    }
    assert_eq!(drafts.next_try("b").await, State::Failed);
    assert_eq!(drafts.sent_from_here(), 2);
    drafts.close().await;
}

/// Nach einer klaren Ablehnung liegt die fertige Mail noch als Entwurf bei Gmail. Sendet jemand sie
/// dort, geht sie nicht noch einmal hinaus; löscht jemand sie, soll sie trotzdem hinaus.
#[tokio::test]
async fn a_refused_mail_may_go_out_in_the_browser() {
    for is_sent in [true, false] {
        for syncs in [true, false] {
            let what = format!("{is_sent} {syncs}");
            let drafts = Drafts::new(&format!("senden-abgelehnt-browser-{what}")).await;
            drafts.queue_new("a").await;
            drafts.refuse_send(|| refusal(400, "failedPrecondition"));
            drafts.upload().await;
            drafts.answer_normally();
            match is_sent {
                true => drafts.gmail.send_draft("r-1"),
                false => drafts.gmail.delete_draft("r-1"),
            }
            if syncs {
                drafts.sync().await;
            }
            assert_eq!(drafts.next_try("a").await, State::Sent, "{what}");
            assert_eq!(drafts.count_sent(), 1, "{what}");
            assert_eq!(drafts.sent_from_here(), usize::from(!is_sent), "{what}");
            drafts.sync().await;
            drafts.nothing().await;
            drafts.close().await;
        }
    }
}

/// Wie viele Sekunden bis zum nächsten Versuch bleiben.
fn waits(entry: &OutboxEntry) -> i64 {
    let at: jiff::Timestamp = entry.next_attempt_at.parse().unwrap();
    at.as_second() - now_seconds()
}

#[tokio::test]
async fn a_sending_limit_stops_only_sending() {
    let mut drafts = Drafts::new("senden-limit").await;
    drafts.queue_new("a").await;
    drafts
        .queue("b", ComposeKind::New, &content("Zweite"))
        .await;
    drafts.write("c", "Nur ein Entwurf").await;
    let until = format_utc(now_seconds() + 7_200);
    let message = format!("User-rate limit exceeded.  Retry after {until} (Mail sending)");
    drafts.refuse_send(move || limit(&message));
    drafts.gmail.take_requests();
    let report = drafts.upload().await;
    assert_eq!((report.deferred, report.drafts_uploaded), (2, 1));
    // Die zweite fragt gar nicht erst und kommt auch nicht in einen Entwurf.
    assert_eq!(drafts.take_send_requests(), 1);
    assert_eq!(drafts.gmail.drafts().len(), 2);
    for id in ["a", "b"] {
        let entry = drafts.entry(id).await.unwrap();
        assert_eq!(entry.status, OutboxStatus::Queued);
        assert!(!entry.send_attempted);
        assert!(entry.at_send_limit);
        assert!(
            (7_190..=7_201).contains(&waits(&entry)),
            "{}",
            waits(&entry)
        );
        let reason = entry.last_error.unwrap();
        assert!(reason.starts_with("Gmail nimmt gerade keine weiteren Mails an. "));
    }

    // Lesen, Abgleich und Entwürfe gehen weiter, und das sofort.
    let start = Instant::now();
    drafts.gmail.add("m-2", &["INBOX"]);
    let synced = drafts.state.sync_mail_now().await.unwrap();
    assert_eq!(synced.new_in_inbox.unwrap().1, ["m-2"]);
    drafts.write("c", "Noch ein Satz").await;
    assert_eq!(drafts.upload().await.drafts_uploaded, 1);
    assert!(start.elapsed() < Duration::from_secs(5));

    // „Erneut versuchen“ vor der Zeit fragt Gmail nicht.
    let (db, account_id) = (drafts.setup.db(), &drafts.setup.id);
    assert!(db::requeue_outbox(db, account_id, "a").await.unwrap());
    drafts.gmail.take_requests();
    assert_eq!(drafts.upload().await.deferred, 1);
    assert_eq!(drafts.take_send_requests(), 0);
    assert!(waits(&drafts.entry("a").await.unwrap()) > 7_000);

    // Auch nach einem Neustart wartet sie, und danach geht sie hinaus.
    drafts.restart().await;
    drafts.answer_normally();
    assert_eq!(drafts.upload().await.sent, 0);
    assert_eq!(drafts.take_send_requests(), 0);
    assert!(drafts.entry("a").await.unwrap().at_send_limit);
    // Fehlt danach das Netz, liegt es nicht mehr am Limit.
    drafts.go_offline();
    drafts.wait().await;
    assert_eq!(drafts.upload().await.sent, 0);
    assert!(!drafts.entry("a").await.unwrap().at_send_limit);
    drafts.go_online();
    drafts.wait().await;
    assert_eq!(drafts.upload().await.sent, 2);
    assert_eq!(drafts.sent_from_here(), 2);
    drafts.close().await;
}

#[tokio::test]
async fn sending_goes_on_as_soon_as_the_limit_ends() {
    for is_open in [false, true] {
        let drafts = Drafts::new(&format!("senden-limit-ende-{is_open}")).await;
        drafts.queue_new("a").await;
        if is_open {
            // Auch ein offener Ausgang kann auf das Limit treffen.
            drafts.swallow_send();
            drafts.upload().await;
            drafts.wait().await;
        }
        drafts.refuse_send(|| limit("Zu viel").insert_header("retry-after", "2"));
        assert_eq!(drafts.upload().await.deferred, 1);
        assert_eq!(drafts.entry("a").await.unwrap().send_attempted, is_open);
        drafts.answer_normally();
        drafts.gmail.take_requests();
        assert_eq!(drafts.next_try("a").await, State::Waiting);
        assert_eq!(drafts.take_send_requests(), 0);
        tokio::time::sleep(Duration::from_secs(3)).await;
        assert_eq!(drafts.upload().await.sent, 1);
        assert_eq!(drafts.sent_from_here(), 1);
        drafts.close().await;
    }
}

// ---------- Alles durcheinander ----------

/// Jede Mail enthält ein eigenes Wort. Keine geht ohne „Erneut senden“ zweimal hinaus, und keine
/// verschwindet, ohne dass sie hinausging oder jemand sie verwarf.
#[tokio::test]
async fn no_mail_goes_out_twice_or_gets_lost() {
    let runs = (1..=10_u64)
        .chain([34, 9_114])
        .map(|seed| tokio::spawn(shuffle(seed)));
    for run in runs.collect::<Vec<_>>() {
        run.await.unwrap();
    }
}

/// Eine Mail, die hinaussoll.
struct Mail {
    id: String,
    word: String,
    /// So oft darf sie höchstens hinausgehen.
    allowed: usize,
    /// Jemand hat sie verworfen oder als gesendet abgelegt.
    is_settled: bool,
}

/// Ein Postfach, in dem alles durcheinander geschieht.
struct Mess {
    drafts: Drafts,
    dice: Dice,
    mails: Vec<Mail>,
    history: Vec<String>,
}

async fn shuffle(seed: u64) {
    let drafts = Drafts::new(&format!("senden-zufall-{seed}")).await;
    drafts.gmail.mailbox().replaces_message_ids = seed.is_multiple_of(2);
    let mut mess = Mess {
        drafts,
        dice: Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15)),
        mails: Vec::new(),
        history: vec![format!("Zufall {seed}")],
    };
    for step in 0..60 {
        // Auf dem Stapel wären die Schritte zusammen zu groß.
        let action: Pin<Box<dyn Future<Output = ()> + Send + '_>> = match mess.dice.roll(13) {
            0..=2 => Box::pin(mess.write(step)),
            3..=5 => Box::pin(mess.break_off()),
            6 => Box::pin(mess.get_refused()),
            7 | 8 => Box::pin(mess.use_browser()),
            9 => Box::pin(mess.decide()),
            10 => Box::pin(mess.send_during_upload()),
            _ => Box::pin(mess.sync()),
        };
        action.await;
        mess.check().await;
    }
    mess.calm_down().await;
}

impl Mess {
    async fn write(&mut self, step: usize) {
        let (id, word) = (format!("a-{step}"), format!("w{step}w"));
        let is_reply = self.dice.roll(2) == 0;
        let (kind, subject) = match is_reply {
            true => (ComposeKind::Reply, "AW: Chorprobe"),
            false => (ComposeKind::New, "Probe"),
        };
        let mut content = content(subject);
        content.body_html = format!("<p>{word}</p>");
        let how = self
            .dice
            .pick(&[&"neu", &"Entwurf", &"Entwurf bei Gmail", &"groß"]);
        if *how != "neu" {
            let source = is_reply.then_some("m-1");
            self.drafts.save_as(&id, kind, source, &content).await;
        }
        match *how {
            "groß" => self.drafts.attach_large(&id).await,
            "Entwurf bei Gmail" => {
                self.drafts.upload().await;
            }
            _ => {}
        }
        self.drafts.queue(&id, kind, &content).await;
        self.history.push(format!("{id} {kind:?} {how}"));
        self.mails.push(Mail {
            id,
            word,
            allowed: 1,
            is_settled: false,
        });
    }

    async fn break_off(&mut self) {
        let n = self.dice.roll(9);
        let how = [Break::Refused, Break::Lost, Break::Killed][self.dice.roll(3)];
        self.drafts.wait().await;
        let is_hit = self.drafts.break_at(n, how).await;
        self.history
            .push(format!("Senden, {how:?} bei {n}: {is_hit}"));
        if how == Break::Killed {
            self.drafts.restart().await;
        }
    }

    async fn get_refused(&mut self) {
        let drafts = &mut self.drafts;
        let how = *self
            .dice
            .pick(&[&"verschluckt", &"verloren", &"Limit", &"abgelehnt"]);
        match how {
            "verschluckt" => drafts.swallow_send(),
            "verloren" => drafts.lose_answer(SEND),
            "Limit" => drafts.refuse_send(|| limit("Zu viel")),
            _ => drafts.refuse_send(|| refusal(400, "failedPrecondition")),
        }
        drafts.wait().await;
        let report = drafts.upload().await;
        drafts.answer_normally();
        self.history.push(format!("Senden, {how}: {report:?}"));
        if how == "Limit" {
            drafts.restart().await;
        }
    }

    async fn use_browser(&mut self) {
        let gmail = &self.drafts.gmail;
        let at_gmail = gmail.drafts();
        let Some(draft) = at_gmail.get(self.dice.roll(at_gmail.len().max(1))) else {
            return;
        };
        let how = match self.dice.roll(3) {
            0 => {
                gmail.edit_draft(&draft.id, &browser_draft("Aus dem Browser"));
                "geändert"
            }
            1 => {
                gmail.delete_draft(&draft.id);
                "gelöscht"
            }
            _ => {
                // Auch wer vorher noch etwas ändert, hat damit diese Mail gesendet.
                if self.dice.roll(2) == 0 {
                    gmail.edit_draft(&draft.id, &with_copy_to(&gmail.raw_draft(&draft.id)));
                }
                gmail.send_draft(&draft.id);
                "gesendet"
            }
        };
        self.history.push(format!("Gmail: {} {how}", draft.id));
    }

    /// Eine große Mail ist unterwegs, und im Browser geht hinaus, was noch in ihrem Entwurf liegt.
    async fn send_during_upload(&mut self) {
        let drafts = &self.drafts;
        drafts.midway(|mailbox| {
            if let Some(draft) = mailbox.replacing()
                && mailbox.has_draft(&draft)
            {
                mailbox.send_draft(&draft);
            }
        });
        drafts.wait().await;
        let report = drafts.upload().await;
        drafts.gmail.mailbox().meanwhile = None;
        self.history
            .push(format!("Gesendet beim Hochladen: {report:?}"));
    }

    /// Was der Nutzer mit Mails tut, die noch da sind.
    async fn decide(&mut self) {
        let drafts = &self.drafts;
        let (db, account_id) = (drafts.setup.db(), &drafts.setup.id);
        for mail in self.mails.iter_mut().filter(|mail| !mail.is_settled) {
            let state = drafts.state_of(&mail.id).await;
            let how = match (state, self.dice.roll(3)) {
                (State::Failed | State::Unclear, 0) => {
                    let is_queued = db::requeue_outbox(db, account_id, &mail.id).await;
                    assert!(is_queued.unwrap());
                    mail.allowed += usize::from(state == State::Unclear);
                    "erneut"
                }
                (State::Unclear, 1) => {
                    let is_queued = db::confirm_outbox(db, account_id, &mail.id).await;
                    assert!(is_queued.unwrap());
                    mail.is_settled = true;
                    "gilt als gesendet"
                }
                (State::Failed | State::Unclear | State::Waiting, 2) => {
                    drafts.state.discard_mail(&mail.id).await.unwrap();
                    mail.is_settled = true;
                    "verworfen"
                }
                _ => continue,
            };
            self.history.push(format!("{} {state:?}: {how}", mail.id));
        }
    }

    async fn sync(&mut self) {
        let drafts = &self.drafts;
        let n = self.dice.roll(10);
        let how = *self.dice.pick(&[&"danach", &"beim Senden", &"von vorn"]);
        self.history.push(format!("Abgleich {how} {n}"));
        match how {
            "von vorn" => drafts.gmail.expire(),
            "beim Senden" => {
                drafts.wait().await;
                let send = async {
                    drafts.upload().await;
                };
                drafts.syncing_at(n, send).await;
            }
            _ => {}
        }
        drafts.sync().await;
        drafts.state.process_pending_now().await.unwrap();
    }

    async fn check(&self) {
        let mut sent = Vec::new();
        for raw in self.drafts.gmail.raw_sent() {
            sent.push(read(raw).await.body.content);
        }
        for mail in &self.mails {
            let what = format!("{}: {:#?}", mail.id, self.history);
            let count = sent.iter().filter(|text| text.contains(&mail.word)).count();
            assert!(count <= mail.allowed, "{count} {what}");
            if !mail.is_settled && self.drafts.entry(&mail.id).await.is_none() {
                assert!(count > 0, "{what}");
            }
        }
    }

    /// Ohne weitere Störung wartet am Ende keine Mail mehr, und hier liegen dieselben Entwürfe wie
    /// bei Gmail.
    async fn calm_down(self) {
        let drafts = &self.drafts;
        for _ in 0..3 {
            drafts.wait().await;
            drafts.upload().await;
        }
        drafts.state.process_pending_now().await.unwrap();
        drafts.sync().await;
        Box::pin(drafts.setup.compare(&drafts.state)).await;
        let folder = drafts.state.sync_folder_locked("DRAFT");
        Box::pin(folder).await.unwrap();
        Box::pin(drafts.setup.load_older(&drafts.state)).await;
        self.check().await;
        for mail in &self.mails {
            let state = drafts.state_of(&mail.id).await;
            assert_ne!(state, State::Waiting, "{}: {:#?}", mail.id, self.history);
        }
        let at_gmail = drafts.gmail.drafts().into_iter();
        let mut at_gmail: Vec<_> = at_gmail.map(|draft| draft.message_id).collect();
        at_gmail.sort();
        assert_eq!(drafts.folder().await, at_gmail, "{:#?}", self.history);
        self.drafts.close().await;
    }
}
