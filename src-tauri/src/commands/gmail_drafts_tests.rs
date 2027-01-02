//! Entwürfe bei Gmail: speichern, verlorene Antworten, Änderungen im Browser, fortsetzen und
//! löschen. Gmail ist nachgebaut (`google::test_server`), die Entwürfe sind erfunden.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tauri::Manager;
use tauri::test::MockRuntime;
use tokio::sync::mpsc::unbounded_channel;
use wiremock::ResponseTemplate;

use super::gmail_actions_tests::{Dice, act_on, send, sent};
use super::gmail_compose_tests::rich;
use super::google_tests::Setup;
use super::*;
use crate::compose::{WholeMail, read_draft};
use crate::db::OutboxEntry;
use crate::google::test_server::{Draft, Gmail, Mailbox, refusal};
use crate::graph::scripted::ScriptedProvider;
use crate::mail_header::{Header, draft_key};
use crate::model::{FileInfo, MailAction, RemoteDraftContent};
use crate::provider::MailProvider;
use crate::sync::OutboxReport;
use crate::sync::outbox::{Adoption, SenderChange, adopt_draft, change_sender, discard};

/// Lange genug, damit währenddessen ein ganzer Abgleich läuft.
const ON_THE_WAY: Duration = Duration::from_millis(250);

pub(super) fn person(address: &str) -> Recipient {
    Recipient {
        name: None,
        address: Some(address.into()),
    }
}

/// Ein Entwurf, dessen Betreff und Text `text` ist.
pub(super) fn content(text: &str) -> DraftContent {
    DraftContent {
        subject: text.into(),
        to: vec![person("bernd@example.org"), person("noch nicht fert")],
        cc: vec![person("doris@example.org")],
        bcc: vec![person("chefin@example.org")],
        body_html: format!("<p>{text}</p>"),
    }
}

/// Ein Entwurf, wie ihn jemand im Browser schreibt.
pub(super) fn browser_draft(text: &str) -> Vec<u8> {
    let mail = format!(
        "From: jana@example.org\nTo: bernd@example.org\nSubject: {text}\n\
         Date: Fri, 25 Dec 2026 10:00:00 +0100\nMessage-ID: <browser@gmail.example>\n\
         Content-Type: text/plain; charset=UTF-8\n\n{text}\n"
    );
    mail.replace('\n', "\r\n").into_bytes()
}

pub(super) struct Drafts {
    pub(super) setup: Setup,
    /// Nicht `account`: So benannte Felder hält CodeQL für private Daten, und was daraus
    /// hervorgeht, auch.
    pub(super) state: Arc<AccountState>,
    pub(super) gmail: Gmail,
}

impl Drafts {
    pub(super) async fn new(test: &str) -> Self {
        Self::beside(test, &browser_draft("Chorprobe")).await
    }

    /// Im Posteingang liegt die Mail `m-1` mit dem Inhalt `mail`.
    async fn beside(test: &str, mail: &[u8]) -> Self {
        let setup = Setup::new(test).await;
        setup.gmail.add("m-1", &["INBOX"]);
        setup.gmail.set_whole("m-1", mail);
        let state = setup.added().await;
        state.sync_mail_now().await.unwrap();
        let gmail = setup.gmail.clone();
        Self {
            setup,
            state,
            gmail,
        }
    }

    pub(super) async fn restart(&mut self) {
        self.state = self.setup.after_restart().await;
    }

    pub(super) async fn sync(&self) {
        self.state.sync_mail_now().await.unwrap();
    }

    pub(super) async fn upload(&self) -> OutboxReport {
        self.state.process_outbox_now().await.unwrap()
    }

    pub(super) async fn save(&self, id: &str, content: &DraftContent) {
        self.save_as(id, ComposeKind::New, None, content).await;
    }

    pub(super) async fn save_as(
        &self,
        id: &str,
        kind: ComposeKind,
        source: Option<&str>,
        content: &DraftContent,
    ) {
        db::save_draft(self.setup.db(), &self.setup.id, id, kind, source, content)
            .await
            .unwrap();
    }

    pub(super) async fn write(&self, id: &str, text: &str) {
        self.save(id, &content(text)).await;
    }

    /// Hängt eine Datei an, mit der ein Entwurf in mehreren Teilen hinausgeht.
    pub(super) async fn attach_large(&self, id: &str) {
        let file = FileInfo {
            name: "Plan.bin",
            content_type: "application/octet-stream",
            content_id: None,
        };
        let (db, account_id) = (self.setup.db(), &self.setup.id);
        let content = vec![b'p'; 600_000];
        db::add_attachment(db, account_id, id, &format!("{id}-datei"), file, &content)
            .await
            .unwrap();
    }

    /// Sobald der erste Teil eines Uploads da ist, geschieht `then`, und erst danach geht es weiter.
    pub(super) fn midway(&self, then: impl Fn(&mut Mailbox) + Send + 'static) {
        let count = AtomicUsize::new(0);
        self.gmail.mailbox().meanwhile = Some(Box::new(move |path, mailbox| {
            if path == "parts/0" && count.fetch_add(1, Relaxed) == 0 {
                then(mailbox);
            }
        }));
    }

    pub(super) async fn entry(&self, id: &str) -> Option<OutboxEntry> {
        db::get_outbox(self.setup.db(), &self.setup.id, id)
            .await
            .unwrap()
    }

    pub(super) async fn discard(&self, id: &str) {
        let (db, entry) = (self.setup.db(), self.entry(id).await.unwrap());
        let client = self.state.gmail().unwrap();
        discard(db, &client, &self.setup.id, &entry, &format!("op-{id}"))
            .await
            .unwrap();
    }

    pub(super) async fn adopt(&self, message_id: &str, id: &str) -> Adoption {
        let client = self.state.gmail().unwrap();
        adopt_draft(self.setup.db(), &client, &self.setup.id, message_id, id)
            .await
            .unwrap()
    }

    /// IDs der Mails unter „Entwürfe“.
    pub(super) async fn folder(&self) -> Vec<String> {
        sqlx::query_scalar(
            "SELECT id FROM message WHERE account_id = ? AND folder_id = 'DRAFT' ORDER BY id",
        )
        .bind(&self.setup.id)
        .fetch_all(self.setup.db())
        .await
        .unwrap()
    }

    /// Lokale Entwürfe, wie die Liste sie zeigt.
    pub(super) async fn listed(&self) -> Vec<OutboxEntry> {
        db::list_drafts(self.setup.db(), &self.setup.id)
            .await
            .unwrap()
    }

    /// Hier wie dort gibt es genau diesen Entwurf mit diesem Text.
    async fn only(&self, id: &str, text: &str) -> Draft {
        let drafts = self.gmail.drafts();
        assert_eq!(drafts.len(), 1, "{text}");
        assert_eq!(text_of(&self.gmail, &drafts[0].id).await, text);
        assert_eq!(self.folder().await, [drafts[0].message_id.clone()]);
        let listed = self.listed().await;
        assert_eq!(listed.len(), 1, "{text}");
        assert_eq!(listed[0].id, id);
        assert_eq!(
            listed[0].remote_draft_id.as_ref(),
            Some(&drafts[0].message_id)
        );
        assert_eq!(listed[0].uploaded_revision, listed[0].revision);
        assert_eq!(listed[0].draft_attempt, None);
        drafts[0].clone()
    }

    /// Weder hier noch dort gibt es einen Entwurf.
    pub(super) async fn nothing(&self) {
        assert_eq!(self.gmail.drafts(), []);
        assert_eq!(self.folder().await, Vec::<String>::new());
        assert_eq!(self.listed().await, []);
    }

    /// Führt `action` aus und gleicht ab, während die Antwort auf die Anfrage `n` daraus
    /// unterwegs ist. `false`, wenn es so viele nicht gab.
    pub(super) async fn syncing_at(&self, n: usize, action: impl Future<Output = ()>) -> bool {
        let (seen, mut told) = unbounded_channel();
        let count = AtomicUsize::new(0);
        self.gmail.mailbox().rewrite = Some(Box::new(move |_, answer| {
            if count.fetch_add(1, Relaxed) == n {
                seen.send(()).unwrap();
                answer.set_delay(ON_THE_WAY)
            } else {
                answer
            }
        }));
        let sync = async {
            let is_hit = told.recv().await.is_some();
            if is_hit {
                self.sync().await;
            }
            is_hit
        };
        let action = async {
            action.await;
            self.gmail.mailbox().rewrite = None;
        };
        tokio::join!(action, sync).1
    }

    /// Die nächste Antwort auf eine Anfrage, die mit `request` beginnt, geht verloren. Gewirkt
    /// hat sie trotzdem.
    pub(super) fn lose_answer(&self, request: &'static str) {
        let is_lost = AtomicUsize::new(0);
        self.gmail.mailbox().rewrite = Some(Box::new(move |path, answer| {
            if path.starts_with(request) && is_lost.fetch_add(1, Relaxed) == 0 {
                ResponseTemplate::new(503)
            } else {
                answer
            }
        }));
    }

    /// Jede Anfrage scheitert, bevor sie etwas bewirkt.
    pub(super) fn go_offline(&self) {
        self.gmail.mailbox().refuse = Some(Box::new(|_| Some(ResponseTemplate::new(503))));
    }

    /// Nur Uploads scheitern, bevor sie etwas bewirken.
    pub(super) fn refuse_uploads(&self) {
        self.gmail.mailbox().refuse = Some(Box::new(|path| {
            let is_upload = path.starts_with("upload/");
            is_upload.then(|| ResponseTemplate::new(503))
        }));
    }

    pub(super) fn go_online(&self) {
        self.gmail.mailbox().refuse = None;
    }

    pub(super) async fn close(self) {
        self.setup.pair.close().await;
    }
}

const SAVED: OutboxReport = OutboxReport {
    sent: 0,
    deferred: 0,
    failed: 0,
    unclear: 0,
    drafts_uploaded: 1,
};

pub(super) async fn read(raw: Vec<u8>) -> RemoteDraftContent {
    let whole = WholeMail::read(raw).unwrap();
    read_draft(whole, true).await.unwrap()
}

/// Der Text eines Entwurfs bei Gmail ohne Gestaltung.
pub(super) async fn text_of(gmail: &Gmail, draft_id: &str) -> String {
    let draft = read(gmail.raw_draft(draft_id)).await;
    crate::text::html_to_text(&draft.body.content)
        .trim()
        .to_owned()
}

/// Woran Daylane den Entwurf bei Gmail erkennt.
fn read_key(gmail: &Gmail, draft_id: &str) -> i64 {
    let mut message = Message::default();
    Header::read(&gmail.raw_draft(draft_id)).fill(&mut message);
    draft_key(&message)
}

// ---------- Speichern ----------

#[tokio::test]
async fn a_draft_reaches_gmail_and_the_next_sync_finds_nothing_new() {
    let drafts = Drafts::new("entwurf").await;
    for (text, request) in [
        ("Probe am Montag", "POST drafts"),
        ("Probe am Dienstag", "PUT drafts/r-1"),
    ] {
        drafts.write("a", text).await;
        drafts.gmail.take_requests();
        assert_eq!(drafts.upload().await, SAVED);
        let uploads = drafts.gmail.take_uploads();
        let requests: Vec<_> = uploads.iter().map(|u| u.request.as_str()).collect();
        assert_eq!(requests, [request]);

        let at_gmail = drafts.only("a", text).await;
        let (db, account_id) = (drafts.setup.db(), &drafts.setup.id);
        let listed = db::get_message(db, account_id, &at_gmail.message_id);
        let listed = listed.await.unwrap().unwrap();
        assert_eq!(listed.subject.as_deref(), Some(text));
        assert_eq!(listed.body_preview.as_deref(), Some(text));
        assert_eq!(
            listed.to_recipients,
            Some(vec![person("bernd@example.org")])
        );
        let thread = drafts.gmail.thread_of(&at_gmail.message_id);
        assert_eq!(listed.conversation_id, Some(thread));
        assert_eq!((listed.is_draft, listed.is_read), (Some(true), Some(true)));
        assert_eq!(listed.has_attachments, Some(false));
        let content = read(drafts.gmail.raw_draft("r-1")).await;
        assert_eq!(content.bcc, [person("chefin@example.org")]);

        drafts.gmail.take_requests();
        let synced = drafts.state.sync_mail_now().await.unwrap();
        assert_eq!(synced.summary.messages_changed, 0);
        assert_eq!(drafts.gmail.take_fetched(), Vec::<String>::new());
        drafts.only("a", text).await;
    }
    drafts.gmail.take_requests();
    assert_eq!(drafts.upload().await, OutboxReport::default());
    assert_eq!(drafts.gmail.take_requests(), Vec::<String>::new());
    drafts.close().await;
}

#[tokio::test]
async fn there_is_always_exactly_one_draft_wherever_a_sync_comes_in() {
    for (test, replaces) in [("entwurf-abgleich", false), ("entwurf-abgleich-id", true)] {
        let drafts = Drafts::new(test).await;
        drafts.gmail.mailbox().replaces_message_ids = replaces;
        for n in 0.. {
            let id = format!("a-{n}");
            let mut is_hit = false;
            for version in 1..=4 {
                let text = format!("Stand {version} von {n}");
                drafts.write(&id, &text).await;
                let upload = async {
                    drafts.upload().await;
                };
                is_hit |= drafts.syncing_at(n, upload).await;
                drafts.only(&id, &text).await;
                drafts.sync().await;
                drafts.only(&id, &text).await;
            }
            is_hit |= drafts.syncing_at(n, drafts.discard(&id)).await;
            drafts.nothing().await;
            drafts.sync().await;
            drafts.nothing().await;
            if !is_hit {
                assert!(n >= 2, "{n}");
                break;
            }
        }
        drafts.close().await;
    }
}

/// Wie weit der Abgleich kommt, hängt nicht vom Hochladen ab.
#[tokio::test]
async fn a_slow_upload_does_not_hold_up_the_sync() {
    let drafts = Drafts::new("entwurf-langsam").await;
    drafts.write("a", "Große Datei").await;
    drafts.gmail.mailbox().rewrite = Some(Box::new(|path, answer| match path {
        "upload/drafts" => answer.set_delay(Duration::from_secs(3)),
        _ => answer,
    }));
    let upload = async {
        drafts.upload().await;
        tokio::time::Instant::now()
    };
    let sync = async {
        while drafts.gmail.drafts().is_empty() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        drafts.gmail.add("m-2", &["INBOX"]);
        let synced = drafts.state.sync_mail_now().await.unwrap();
        let (_, new) = synced.new_in_inbox.unwrap();
        assert_eq!(new, ["m-2"]);
        // Der neue Stand gehört schon zum Eintrag.
        let entry = drafts.entry("a").await.unwrap();
        assert_eq!(
            (entry.draft_attempt, entry.remote_draft_id),
            (None, Some(drafts.gmail.drafts()[0].message_id.clone()))
        );
        tokio::time::Instant::now()
    };
    let (uploaded, synced) = tokio::join!(upload, sync);
    assert!(synced < uploaded);
    drafts.only("a", "Große Datei").await;
    drafts.close().await;
}

#[tokio::test]
async fn what_gmail_refuses_stays_here_with_the_reason() {
    let drafts = Drafts::new("entwurf-abgelehnt").await;
    drafts.gmail.mailbox().refuse = Some(Box::new(|path| {
        let is_upload = path.starts_with("upload/");
        is_upload.then(|| refusal(400, "invalidArgument"))
    }));
    drafts.write("a", "Zu viel").await;
    assert_eq!(drafts.upload().await, OutboxReport::default());
    drafts.go_online();
    drafts.sync().await;
    let listed = drafts.listed().await;
    assert!(listed[0].last_error.is_some());
    assert_eq!(listed[0].draft_attempt, None);
    assert_eq!(drafts.upload().await, OutboxReport::default());

    // Erst die nächste Änderung versucht es wieder.
    drafts.write("a", "Weniger").await;
    assert_eq!(drafts.upload().await, SAVED);
    assert_eq!(drafts.only("a", "Weniger").await.id, "r-1");
    assert_eq!(drafts.listed().await[0].last_error, None);
    drafts.close().await;
}

// ---------- Verlorene Antworten ----------

#[tokio::test]
async fn a_lost_answer_leaves_exactly_one_draft() {
    for (test, replaces) in [("entwurf-verloren", false), ("entwurf-verloren-id", true)] {
        let mut drafts = Drafts::new(test).await;
        drafts.gmail.mailbox().replaces_message_ids = replaces;
        // Nach dem Verlust: gleich weiter, erst ein Abgleich, erst ein Neustart; und hat dabei
        // jemand weitergeschrieben?
        for case in 0..8 {
            let [syncs, restarts, edits] = [1, 2, 4].map(|bit| case & bit != 0);
            let id = format!("a-{case}");
            for version in 1..=3 {
                let mut text = format!("Stand {version} im Fall {case}");
                drafts.write(&id, &text).await;
                drafts.lose_answer("upload/drafts");
                assert_eq!(drafts.upload().await, OutboxReport::default());
                drafts.gmail.mailbox().rewrite = None;
                if syncs {
                    drafts.sync().await;
                }
                if restarts {
                    drafts.restart().await;
                }
                if edits {
                    text.push_str(", ergänzt");
                    drafts.write(&id, &text).await;
                }
                drafts.gmail.take_uploads();
                drafts.upload().await;
                let uploads = drafts.gmail.take_uploads().len();
                assert_eq!(uploads, usize::from(edits), "{text}");
                drafts.only(&id, &text).await;
                drafts.sync().await;
                drafts.only(&id, &text).await;
            }

            drafts.lose_answer("DELETE drafts/");
            drafts.discard(&id).await;
            drafts.gmail.mailbox().rewrite = None;
            assert_eq!(drafts.listed().await, []);
            if syncs {
                drafts.sync().await;
            }
            if restarts {
                drafts.restart().await;
            }
            assert_eq!(drafts.state.process_pending_now().await.unwrap().done, 1);
            drafts.nothing().await;
            drafts.sync().await;
            drafts.nothing().await;
        }
        drafts.close().await;
    }
}

/// Was nicht ankam, geht noch einmal hinaus, und eine unlesbare Antwort zählt als verloren.
#[tokio::test]
async fn an_attempt_that_never_arrived_is_repeated() {
    let drafts = Drafts::new("entwurf-offline").await;
    for text in ["Erster Stand", "Zweiter Stand"] {
        drafts.write("a", text).await;
        drafts.go_offline();
        assert_eq!(drafts.upload().await, OutboxReport::default());
        drafts.go_online();
        assert_eq!(drafts.upload().await, SAVED);
        drafts.only("a", text).await;
    }
    drafts.write("a", "Dritter Stand").await;
    drafts.gmail.mailbox().rewrite = Some(Box::new(|path, answer| {
        if path.starts_with("upload/") {
            ResponseTemplate::new(200).set_body_string("<html>")
        } else {
            answer
        }
    }));
    assert_eq!(drafts.upload().await, OutboxReport::default());
    drafts.gmail.mailbox().rewrite = None;
    drafts.upload().await;
    drafts.only("a", "Dritter Stand").await;
    drafts.close().await;
}

/// Zwei Entwürfe, die sich gleichen, und ein fremder: Übernommen wird nur, was sicher passt.
#[tokio::test]
async fn a_strange_draft_is_never_taken_for_the_own() {
    let drafts = Drafts::new("entwurf-fremd").await;
    drafts.gmail.mailbox().draft_page = 2;
    drafts.go_offline();
    drafts.write("a", "Probe").await;
    drafts.upload().await;
    drafts.go_online();
    for n in 1..=5 {
        drafts
            .gmail
            .write_draft(None, &browser_draft(&format!("Fremd {n}")));
    }
    drafts.gmail.write_draft(None, &browser_draft("Probe"));
    drafts.upload().await;
    assert_eq!(drafts.gmail.drafts().len(), 7);
    let own = drafts.entry("a").await.unwrap().gmail_draft_id.unwrap();
    assert_eq!(own, "r-7");
    drafts.sync().await;
    assert_eq!(drafts.folder().await.len(), 7);

    // Auf mehreren Seiten findet er auch den eigenen.
    drafts.write("b", "Auftritt").await;
    drafts.lose_answer("upload/drafts");
    drafts.upload().await;
    for n in 1..=3 {
        drafts
            .gmail
            .write_draft(None, &browser_draft(&format!("Später {n}")));
    }
    drafts.gmail.take_uploads();
    drafts.upload().await;
    assert_eq!(drafts.gmail.take_uploads(), []);
    let own = drafts.entry("b").await.unwrap().gmail_draft_id.unwrap();
    assert_eq!(text_of(&drafts.gmail, &own).await, "Auftritt");
    drafts.close().await;
}

/// Zwei gleiche Entwürfe aus derselben Sekunde, offen ist von beiden, ob sie ankamen, und nur der
/// erste kam an: Der zweite bekommt ihn nicht, auch wenn der erste inzwischen verworfen ist.
#[tokio::test]
async fn equal_drafts_waiting_together_are_told_apart() {
    for discards in [false, true] {
        let drafts = Drafts::new(&format!("entwurf-gleich-{discards}")).await;
        // Was zuletzt geändert wurde, kommt zuletzt dran.
        let save = async |id: &str| {
            tokio::time::sleep(Duration::from_millis(5)).await;
            let mut content = content("Probe");
            content.body_html = format!("<p>Text {id}</p>");
            drafts.save(id, &content).await;
        };
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let second = Duration::from_secs(1);
        tokio::time::sleep(second - Duration::from_nanos(now.subsec_nanos().into())).await;
        save("a").await;
        drafts.lose_answer("upload/drafts");
        drafts.upload().await;
        drafts.gmail.mailbox().rewrite = None;
        save("b").await;
        save("a").await;
        drafts.refuse_uploads();
        drafts.upload().await;
        drafts.go_offline();
        let key = async |id| drafts.entry(id).await.unwrap().draft_key.unwrap();
        assert_ne!(key("a").await, key("b").await);

        if discards {
            drafts.discard("a").await;
        }
        drafts.go_online();
        drafts.upload().await;
        drafts.sync().await;
        assert_eq!(drafts.gmail.drafts().len(), 2);
        let kept = if discards { &["b"][..] } else { &["a", "b"] };
        for id in kept {
            let own = drafts.entry(id).await.unwrap().gmail_draft_id.unwrap();
            let text = text_of(&drafts.gmail, &own).await;
            assert_eq!(text, format!("Text {id}"));
        }
        drafts.close().await;
    }
}

/// Passen zwei Entwürfe auf den offenen Stand, gilt keiner als der eigene.
#[tokio::test]
async fn two_matching_drafts_leave_it_open() {
    let drafts = Drafts::new("entwurf-zwei-passen").await;
    drafts.write("a", "Probe").await;
    drafts.lose_answer("upload/drafts");
    drafts.upload().await;
    drafts.gmail.mailbox().rewrite = None;
    let copy = String::from_utf8(drafts.gmail.raw_draft("r-1")).unwrap();
    drafts.gmail.write_draft(None, copy.as_bytes());
    drafts.upload().await;
    let own = drafts.entry("a").await.unwrap().gmail_draft_id.unwrap();
    assert_eq!(own, "r-3");
    drafts.close().await;
}

// ---------- Im Browser geändert ----------

/// Was im Browser mit einem Entwurf geschieht, den Daylane kennt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Browser {
    Edits,
    Deletes,
    Sends,
}

#[tokio::test]
async fn a_draft_from_the_browser_is_deleted_for_good_but_never_with_its_conversation() {
    let drafts = Drafts::new("entwurf-loeschen").await;
    let (gmail, state) = (&drafts.gmail, &drafts.state);
    gmail.write_draft(None, &browser_draft("Erster"));
    gmail.write_draft(Some("d-1"), &browser_draft("Zweiter"));
    drafts.sync().await;
    assert_eq!(drafts.folder().await, ["d-1", "d-2"]);

    // Gemeint ist nur der genannte, auch wenn ein zweiter in derselben Unterhaltung liegt.
    drafts.go_offline();
    let done = act_on(state, "DRAFT", &["d-1"], true, &MailAction::Delete).await;
    assert_eq!(done.unwrap(), 1);
    assert_eq!(drafts.folder().await, ["d-2"]);
    send(state).await;
    assert_eq!(gmail.drafts().len(), 2);

    // Bis Gmail es weiß, bringt ihn auch der Abgleich nicht zurück.
    drafts.go_online();
    drafts.sync().await;
    assert_eq!(drafts.folder().await, ["d-2"]);
    super::gmail_actions_tests::retry(state).await;
    assert_eq!(sent(state).await, 1);
    let left: Vec<_> = gmail.drafts().into_iter().map(|d| d.message_id).collect();
    assert_eq!(left, ["d-2"]);
    drafts.sync().await;
    assert_eq!(drafts.folder().await, ["d-2"]);
    drafts.close().await;
}

impl Browser {
    fn act(self, gmail: &Gmail, id: &str) {
        match self {
            Self::Edits => gmail.edit_draft(id, &browser_draft("Aus dem Browser")),
            Self::Deletes => gmail.delete_draft(id),
            Self::Sends => gmail.send_draft(id),
        }
    }
}

#[tokio::test]
async fn an_unchanged_draft_follows_gmail() {
    for (test, browser) in [
        ("entwurf-dort-geaendert", Browser::Edits),
        ("entwurf-dort-geloescht", Browser::Deletes),
        ("entwurf-dort-gesendet", Browser::Sends),
    ] {
        let drafts = Drafts::new(test).await;
        drafts.write("a", "Von hier").await;
        drafts.upload().await;
        browser.act(&drafts.gmail, "r-1");
        drafts.sync().await;
        assert_eq!(drafts.upload().await, OutboxReport::default());
        assert_eq!(drafts.listed().await, [], "{browser:?}");
        let folder = drafts.folder().await;
        if browser != Browser::Edits {
            assert_eq!(folder, Vec::<String>::new());
            drafts.close().await;
            continue;
        }

        // Neu geöffnet, gilt der Stand von Gmail. Zwei Einträge zu einem Entwurf gibt es nie.
        assert_eq!(folder, [drafts.gmail.drafts()[0].message_id.clone()]);
        assert!(matches!(
            drafts.adopt(&folder[0], "b").await,
            Adoption::Adopted { .. }
        ));
        assert_eq!(drafts.entry("a").await, None);
        drafts.only("b", "Aus dem Browser").await;
        drafts.write("b", "Wieder von hier").await;
        drafts.upload().await;
        assert_eq!(drafts.only("b", "Wieder von hier").await.id, "r-1");
        drafts.close().await;
    }
}

#[tokio::test]
async fn own_changes_become_a_new_draft_when_gmail_has_another_one() {
    for (test, browser) in [
        ("entwurf-beide", Browser::Edits),
        ("entwurf-beide-geloescht", Browser::Deletes),
        ("entwurf-beide-gesendet", Browser::Sends),
    ] {
        let drafts = Drafts::new(test).await;
        // Der Abgleich war schon da oder kommt erst danach.
        for (n, syncs_first) in [(1, true), (2, false)] {
            let id = format!("a-{n}");
            drafts.write(&id, "Von hier").await;
            drafts.upload().await;
            let first = drafts.entry(&id).await.unwrap().gmail_draft_id.unwrap();
            drafts.write(&id, "Weiter von hier").await;
            browser.act(&drafts.gmail, &first);
            if syncs_first {
                drafts.sync().await;
                assert_eq!(drafts.listed().await.len(), 1);
            }
            drafts.upload().await;
            let own = drafts.entry(&id).await.unwrap().gmail_draft_id.unwrap();
            assert_ne!(own, first);
            assert_eq!(text_of(&drafts.gmail, &own).await, "Weiter von hier");
            drafts.sync().await;
            let mut at_gmail: Vec<_> = drafts.gmail.drafts();
            at_gmail.sort_by(|a, b| a.message_id.cmp(&b.message_id));
            let ids: Vec<_> = at_gmail.iter().map(|d| d.message_id.clone()).collect();
            assert_eq!(drafts.folder().await, ids, "{browser:?}");
            assert_eq!(ids.len(), 1 + usize::from(browser == Browser::Edits));
            if browser == Browser::Edits {
                assert_eq!(text_of(&drafts.gmail, &first).await, "Aus dem Browser");
                drafts.gmail.delete_draft(&first);
            }
            drafts.discard(&id).await;
            drafts.sync().await;
            drafts.nothing().await;
        }
        drafts.close().await;
    }
}

/// Zwischen dem Vergleich und dem Hochladen ist der Entwurf weg.
#[tokio::test]
async fn a_draft_deleted_during_the_upload_is_created_again() {
    let drafts = Drafts::new("entwurf-dabei-geloescht").await;
    drafts.write("a", "Erster Stand").await;
    drafts.upload().await;
    drafts.write("a", "Zweiter Stand").await;
    let first = AtomicUsize::new(0);
    drafts.gmail.mailbox().refuse = Some(Box::new(move |path| {
        let is_first = path == "upload/drafts/r-1" && first.fetch_add(1, Relaxed) == 0;
        is_first.then(|| refusal(404, "notFound"))
    }));
    drafts.upload().await;
    let entry = drafts.entry("a").await.unwrap();
    assert_eq!(entry.gmail_draft_id.as_deref(), Some("r-2"));
    assert_eq!(text_of(&drafts.gmail, "r-2").await, "Zweiter Stand");
    drafts.close().await;
}

/// Was jemand während eines langen Uploads im Browser tut, bleibt, und der eigene Stand auch.
#[tokio::test]
async fn nothing_written_during_a_long_upload_is_replaced() {
    for (test, browser) in [
        ("entwurf-lang-geaendert", Browser::Edits),
        ("entwurf-lang-geloescht", Browser::Deletes),
        ("entwurf-lang-gesendet", Browser::Sends),
    ] {
        let drafts = Drafts::new(test).await;
        drafts.write("a", "Erster Stand").await;
        drafts.attach_large("a").await;
        assert_eq!(drafts.upload().await, SAVED);
        drafts.only("a", "Erster Stand").await;
        drafts.write("a", "Zweiter Stand").await;
        drafts.midway(move |mailbox| match browser {
            Browser::Edits => mailbox.edit_draft("r-1", &browser_draft("Aus dem Browser")),
            Browser::Deletes => assert!(mailbox.remove_draft("r-1")),
            Browser::Sends => {
                mailbox.send_draft("r-1");
            }
        });
        drafts.gmail.take_uploads();
        assert_eq!(drafts.upload().await, SAVED);
        // Nur der neue Entwurf wurde fertig; der Upload an die alte Stelle nicht.
        let uploads = drafts.gmail.take_uploads();
        let requests: Vec<_> = uploads.iter().map(|u| u.request.as_str()).collect();
        assert_eq!(requests, ["POST drafts"], "{browser:?}");
        let own = drafts.entry("a").await.unwrap().gmail_draft_id.unwrap();
        assert_eq!(text_of(&drafts.gmail, &own).await, "Zweiter Stand");
        if browser == Browser::Edits {
            assert_eq!(text_of(&drafts.gmail, "r-1").await, "Aus dem Browser");
        }
        drafts.sync().await;
        let count = 1 + usize::from(browser == Browser::Edits);
        assert_eq!(drafts.folder().await.len(), count);
        assert_eq!(drafts.gmail.drafts().len(), count);
        drafts.close().await;
    }
}

/// Nach dem Hochladen ändert oder löscht jemand den Entwurf, und der Abgleich sieht das, bevor
/// die Antwort da ist.
#[tokio::test]
async fn a_version_replaced_before_its_answer_does_not_come_back() {
    for (test, browser) in [
        ("entwurf-ueberholt", Browser::Edits),
        ("entwurf-ueberholt-geloescht", Browser::Deletes),
    ] {
        let drafts = Drafts::new(test).await;
        drafts.write("a", "Von hier").await;
        drafts.gmail.mailbox().rewrite = Some(Box::new(|path, answer| match path {
            "upload/drafts" => answer.set_delay(Duration::from_secs(1)),
            _ => answer,
        }));
        let meanwhile = async {
            while drafts.gmail.drafts().is_empty() {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            browser.act(&drafts.gmail, "r-1");
            drafts.sync().await;
        };
        tokio::join!(drafts.upload(), meanwhile);
        let at_gmail = drafts.gmail.drafts().into_iter().map(|d| d.message_id);
        let at_gmail: Vec<_> = at_gmail.collect();
        assert_eq!(drafts.folder().await, at_gmail);
        assert_eq!(drafts.listed().await, []);
        drafts.sync().await;
        assert_eq!(drafts.folder().await, at_gmail);
        drafts.close().await;
    }
}

/// Wer weiterschreibt, während der Entwurf anderswo verschwindet, behält seinen Text.
#[tokio::test]
async fn an_open_form_keeps_what_was_written() {
    let drafts = Drafts::new("entwurf-formular").await;
    drafts.write("a", "Von hier").await;
    drafts.upload().await;
    drafts.gmail.delete_draft("r-1");
    drafts.sync().await;
    assert_eq!(drafts.listed().await, []);
    assert!(drafts.entry("a").await.is_some());
    drafts.write("a", "Noch ein Satz").await;
    assert_eq!(drafts.listed().await.len(), 1);
    drafts.upload().await;
    drafts.only("a", "Noch ein Satz").await;

    // Beim nächsten Start ist ein überholter ganz weg.
    drafts.gmail.delete_draft("r-2");
    drafts.sync().await;
    db::delete_overtaken_drafts(drafts.setup.db())
        .await
        .unwrap();
    assert_eq!(drafts.entry("a").await, None);
    drafts.close().await;
}

/// Hier wie dort geändert, und jemand öffnet erst den von Gmail.
#[tokio::test]
async fn opening_the_other_version_keeps_the_own_changes() {
    let drafts = Drafts::new("entwurf-beide-offen").await;
    drafts.write("a", "Von hier").await;
    drafts.upload().await;
    drafts.write("a", "Weiter von hier").await;
    drafts
        .gmail
        .edit_draft("r-1", &browser_draft("Aus dem Browser"));
    drafts.sync().await;
    let other = drafts.folder().await.pop().unwrap();
    drafts.adopt(&other, "b").await;
    let own = drafts.entry("a").await.unwrap();
    assert_eq!((own.gmail_draft_id, own.remote_draft_id), (None, None));
    drafts.write("b", "Weiter aus dem Browser").await;
    assert_eq!(drafts.upload().await.drafts_uploaded, 2);
    drafts.sync().await;
    assert_eq!(
        text_of(&drafts.gmail, "r-1").await,
        "Weiter aus dem Browser"
    );
    assert_eq!(text_of(&drafts.gmail, "r-2").await, "Weiter von hier");
    assert_eq!(drafts.listed().await.len(), 2);
    assert_eq!(drafts.folder().await.len(), 2);
    drafts.close().await;
}

// ---------- Unterhaltungen ----------

#[tokio::test]
async fn a_reply_joins_the_conversation_unless_its_subject_changes() {
    let drafts = Drafts::beside("entwurf-antwort", &rich(b"%PDF")).await;
    let reply = async |subject: &str| {
        let mut content = content("Gern");
        content.subject = subject.into();
        drafts
            .save_as("a", ComposeKind::Reply, Some("m-1"), &content)
            .await;
        assert_eq!(drafts.upload().await, SAVED);
        let upload = drafts.gmail.take_uploads().pop().unwrap();
        let sent = upload.about["message"]["threadId"].as_str();
        let sent = sent.map(str::to_owned);
        let message_id = drafts.gmail.drafts().pop().unwrap().message_id;
        (sent, drafts.gmail.thread_of(&message_id))
    };
    let joined = (Some("t-m-1".to_owned()), "t-m-1".to_owned());
    assert_eq!(reply("AW: Pläne").await, joined);
    let answers = read(drafts.gmail.raw_draft("r-1")).await.rest.unwrap();
    let answers = answers.answers;
    assert_eq!(answers.in_reply_to.as_deref(), Some("2@example.org"));
    assert_eq!(answers.references.len(), 3);

    let (sent, thread) = reply("Ganz andere Pläne").await;
    assert_eq!(sent, None);
    assert_ne!(thread, "t-m-1");
    assert_eq!(reply("Re: WG: Pläne").await, joined);
    assert_eq!(drafts.gmail.drafts().len(), 1);
    drafts.close().await;
}

#[tokio::test]
async fn a_reply_to_a_deleted_conversation_starts_a_new_one() {
    let drafts = Drafts::beside("entwurf-antwort-ohne", &rich(b"%PDF")).await;
    let mut content = content("Gern");
    content.subject = "AW: Pläne".into();
    drafts.gmail.add("m-2", &["INBOX"]);
    drafts.gmail.set_whole("m-2", &rich(b"%PDF"));
    drafts.sync().await;
    // Im ersten Fall ist sie nur bei Gmail weg, im zweiten auch hier.
    let body = db::message_body(drafts.setup.db(), &drafts.setup.id, "m-2").await;
    let body = body.unwrap().unwrap();
    db::store_message_body(drafts.setup.db(), &drafts.setup.id, "m-1", &body)
        .await
        .unwrap();
    for (id, source) in [("a", "m-1"), ("b", "m-2")] {
        let save = async || {
            let kind = ComposeKind::Reply;
            drafts.save_as(id, kind, Some(source), &content).await;
            assert_eq!(drafts.upload().await, SAVED);
            let uploads = drafts.gmail.take_uploads().into_iter();
            let threads =
                uploads.map(|u| u.about["message"]["threadId"].as_str().map(str::to_owned));
            threads.collect::<Vec<_>>()
        };
        let original = format!("t-{source}");
        if id == "b" {
            assert_eq!(save().await, [Some(original.clone())]);
            drafts.gmail.delete_draft("r-2");
        }
        drafts.gmail.delete(source);
        if id == "b" {
            drafts.sync().await;
        }
        assert_eq!(save().await, [Some(original), None]);
        let entry = drafts.entry(id).await.unwrap();
        let new = drafts.gmail.thread_of(&entry.remote_draft_id.unwrap());
        assert_eq!(entry.gmail_thread.unwrap().id, new);
        // Ab jetzt bleibt er in der neuen.
        assert_eq!(save().await, [Some(new)]);
    }
    drafts.close().await;
}

// ---------- Fortsetzen ----------

/// Im Browser begonnen, als Antwort, mit Bild, Datei, angehängter Mail und Blindkopie.
pub(super) fn rich_draft() -> Vec<u8> {
    let mail = String::from_utf8(rich(b"%PDF")).unwrap();
    let mail = mail.replace(
        "Subject: =?utf-8?q?",
        "Bcc: doris@example.org\r\nSubject: =?utf-8?q?",
    );
    mail.replace("Message-ID: <2@example.org>", "Message-ID: <3@example.org>")
        .into_bytes()
}

#[tokio::test]
async fn a_draft_from_the_browser_continues_with_everything_in_it() {
    let mut drafts = Drafts::beside("entwurf-fortsetzen", &rich(b"%PDF")).await;
    let original = drafts.gmail.write_draft(Some("m-1"), &rich_draft());
    drafts.sync().await;
    let message_id = drafts.folder().await.pop().unwrap();
    assert_eq!(
        drafts.adopt(&message_id, "a").await,
        Adoption::Adopted {
            has_remote_files: false
        }
    );
    // Unverändert geht nichts hinaus.
    assert_eq!(drafts.upload().await, OutboxReport::default());
    drafts.restart().await;

    let before = read(rich_draft()).await;
    for version in 1..=2 {
        let entry = drafts.entry("a").await.unwrap();
        drafts.save("a", &entry.content).await;
        drafts.gmail.take_uploads();
        assert_eq!(drafts.upload().await, SAVED);
        let upload = drafts.gmail.take_uploads().pop().unwrap();
        assert_eq!(upload.request, format!("PUT drafts/{original}"));
        assert_eq!(upload.about["message"]["threadId"], "t-m-1");
        let mut after = read(upload.mail).await;
        // Um den Text stehen jetzt Rahmen.
        let text = |content: &str| crate::text::html_to_text(content);
        assert_eq!(text(&after.body.content), text(&before.body.content));
        assert!(after.body.content.contains("cid:logo@x"));
        after.body = before.body.clone();
        assert_eq!(after, before, "{version}");
        drafts.sync().await;
        assert_eq!(drafts.folder().await.len(), 1);
        assert_eq!(drafts.listed().await.len(), 1);
    }
    drafts.close().await;
}

#[tokio::test]
async fn the_interface_opens_a_draft_from_the_browser() {
    let setup = Setup::new("entwurf-oeffnen").await;
    setup.added().await;
    setup.gmail.write_draft(None, &browser_draft("Chorprobe"));
    let app: tauri::App<MockRuntime> = tauri::test::mock_app();
    app.manage(setup.through(setup.db().clone()).await);
    let (account_id, id) = (setup.id.clone(), "d-1".to_owned());
    let detail = drafts::adopt_draft(app.state::<AppState>(), account_id, id).await;
    let detail = serde_json::to_value(detail.unwrap()).unwrap();
    assert_eq!(detail["subject"], "Chorprobe");
    assert!(detail["bodyHtml"].as_str().unwrap().contains("Chorprobe"));
    setup.pair.close().await;
}

#[tokio::test]
async fn what_cannot_be_continued_stays_as_it_is() {
    let drafts = Drafts::new("entwurf-nicht-fortsetzen").await;
    let encrypted = String::from_utf8(browser_draft("Geheim")).unwrap();
    let encrypted = encrypted.replace(
        "text/plain; charset=UTF-8",
        "multipart/encrypted; protocol=\"application/pgp-encrypted\"; boundary=x",
    );
    drafts.gmail.write_draft(None, encrypted.as_bytes());
    drafts.sync().await;
    let message_id = drafts.folder().await.pop().unwrap();
    let client = drafts.state.gmail().unwrap();
    let refused = client.draft_content(&message_id).await.unwrap_err();
    assert!(matches!(refused, ProviderError::Rejected(_)), "{refused:?}");

    assert_eq!(drafts.adopt("m-1", "a").await, Adoption::Sent);
    drafts.gmail.delete_draft("r-1");
    assert_eq!(drafts.adopt(&message_id, "a").await, Adoption::Gone);
    drafts.nothing().await;

    // Endgültig löschen lassen sich nur Entwürfe.
    client.delete_message("m-1").await.unwrap_err();
    assert!(drafts.gmail.labels_of("m-1").is_some());
    client.delete_message("gibt-es-nicht").await.unwrap();
    drafts.close().await;
}

// ---------- Löschen ----------

#[tokio::test]
async fn a_draft_discarded_offline_goes_later_and_stays_away() {
    let drafts = Drafts::new("entwurf-offline-weg").await;
    drafts.write("a", "Erledigt").await;
    drafts.upload().await;
    drafts.go_offline();
    drafts.discard("a").await;
    assert_eq!(drafts.listed().await, []);
    drafts.go_online();
    // Auch wenn das ganze Postfach noch einmal gelesen wird, kommt er nicht zurück.
    drafts.gmail.expire();
    drafts.sync().await;
    drafts.state.sync_folder_locked("DRAFT").await.unwrap();
    drafts.setup.compare(&drafts.state).await;
    drafts.setup.load_older(&drafts.state).await;
    assert_eq!(drafts.folder().await, Vec::<String>::new());
    assert_eq!(drafts.gmail.drafts().len(), 1);
    assert_eq!(drafts.state.process_pending_now().await.unwrap().done, 1);
    drafts.nothing().await;
    drafts.close().await;
}

/// Ein verworfener liegt noch bei Gmail, und ein gleicher neuer kam nicht an: Der neue übernimmt
/// ihn nicht, sonst ginge er mit dem Löschen verloren.
#[tokio::test]
async fn a_new_draft_does_not_take_over_a_discarded_one() {
    let drafts = Drafts::new("entwurf-statt-verworfen").await;
    // Beide bekommen dasselbe Datum.
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let second = Duration::from_secs(1);
    tokio::time::sleep(second - Duration::from_nanos(now.subsec_nanos().into())).await;
    drafts.write("a", "Probe").await;
    assert_eq!(drafts.upload().await, SAVED);
    drafts.go_offline();
    drafts.discard("a").await;
    let mut content = content("Probe");
    content.body_html = "<p>Ein anderer Text</p>".into();
    drafts.save("b", &content).await;
    drafts.refuse_uploads();
    drafts.upload().await;
    let key = drafts.entry("b").await.unwrap().draft_key;
    drafts.go_online();
    let discarded = read_key(&drafts.gmail, "r-1");
    assert_eq!(key, Some(discarded));

    assert_eq!(drafts.upload().await, SAVED);
    assert_eq!(drafts.state.process_pending_now().await.unwrap().done, 1);
    drafts.only("b", "Ein anderer Text").await;
    drafts.sync().await;
    drafts.only("b", "Ein anderer Text").await;
    drafts.close().await;
}

/// Jemand nimmt das Löschen zurück, bevor es Gmail erreicht.
#[tokio::test]
async fn a_draft_kept_after_all_comes_back() {
    let drafts = Drafts::new("entwurf-doch-nicht").await;
    drafts.write("a", "Bleibt doch").await;
    drafts.upload().await;
    drafts.go_offline();
    drafts.discard("a").await;
    drafts.go_online();
    drafts.state.discard_change("op-a").await.unwrap();
    drafts.sync().await;
    assert_eq!(drafts.folder().await.len(), 1);
    assert_eq!(drafts.gmail.drafts().len(), 1);
    drafts.close().await;
}

/// Was jemand im Browser weitergeschrieben hat, verschwindet nicht mit dem eigenen Stand.
#[tokio::test]
async fn discarding_leaves_what_came_from_the_browser() {
    let drafts = Drafts::new("entwurf-weg-browser").await;
    for (n, is_offline) in [(1, false), (2, true)] {
        let id = format!("a-{n}");
        drafts.write(&id, "Von hier").await;
        drafts.upload().await;
        let draft_id = drafts.gmail.drafts().pop().unwrap().id;
        let edit = browser_draft("Aus dem Browser");
        drafts.gmail.edit_draft(&draft_id, &edit);
        if is_offline {
            drafts.go_offline();
        }
        drafts.discard(&id).await;
        drafts.go_online();
        drafts.state.process_pending_now().await.unwrap();
        assert_eq!(drafts.gmail.drafts().len(), n);
        drafts.sync().await;
        assert_eq!(drafts.folder().await.len(), n);
        assert_eq!(drafts.listed().await, []);
    }
    drafts.close().await;
}

/// Ein Stand, von dem noch offen ist, ob er ankam, geht mit.
#[tokio::test]
async fn an_unsettled_version_goes_with_the_draft() {
    let drafts = Drafts::new("entwurf-weg-offen").await;
    for versions in 1..=2 {
        for version in 1..=versions {
            drafts.write("a", &format!("Stand {version}")).await;
            if version == versions {
                drafts.lose_answer("upload/drafts");
            }
            drafts.upload().await;
        }
        drafts.discard("a").await;
        drafts.sync().await;
        drafts.nothing().await;
    }
    drafts.close().await;
}

// ---------- Absender wechseln ----------

#[tokio::test]
async fn a_draft_moves_between_gmail_and_other_accounts() {
    let drafts = Drafts::new("entwurf-absender").await;
    let (db, google) = (drafts.setup.db(), &drafts.setup.id);
    let client = drafts.state.gmail().unwrap();
    let other = "anderes";
    db::upsert_account(db, other, "jana@example.net", None)
        .await
        .unwrap();
    drafts.write("a", "Zieht um").await;
    let file = FileInfo {
        name: "Plan.txt",
        content_type: "text/plain",
        content_id: None,
    };
    db::add_attachment(db, google, "a", "att-1", file, b"Plan")
        .await
        .unwrap();
    // Auch ein Stand, dessen Antwort verloren ging, bleibt nicht liegen.
    for loses in [false, true] {
        if loses {
            drafts.lose_answer("upload/drafts");
        }
        drafts.upload().await;
        drafts.gmail.mailbox().rewrite = None;
        assert_eq!(drafts.gmail.drafts().len(), 1);
        let changed = change_sender(db, &client, google, "a", other, "weg-1").await;
        assert_eq!(changed.unwrap(), SenderChange::Changed);
        drafts.nothing().await;
        drafts.sync().await;
        drafts.nothing().await;

        let provider = ScriptedProvider::default();
        let uploaded = crate::sync::process_outbox(db, &provider, other).await;
        assert_eq!(uploaded.unwrap(), SAVED);
        let changed = change_sender(db, &provider, other, "a", google, "weg-2").await;
        assert_eq!(changed.unwrap(), SenderChange::Changed);
        assert_eq!(db::get_outbox(db, other, "a").await.unwrap(), None);
    }
    assert_eq!(drafts.upload().await, SAVED);
    let at_gmail = drafts.only("a", "Zieht um").await;
    let files = read(drafts.gmail.raw_draft(&at_gmail.id)).await;
    let files = files.rest.unwrap().files;
    assert_eq!(
        (&files[0].name[..], &files[0].content[..]),
        ("Plan.txt", &b"Plan"[..])
    );
    let listed = db::get_message(db, google, &at_gmail.message_id).await;
    assert_eq!(listed.unwrap().unwrap().has_attachments, Some(true));
    drafts.close().await;
}

// ---------- Alles durcheinander ----------

/// Jede Änderung hängt ein eigenes Wort an. Am Ende steht jedes noch in einem Entwurf oder
/// einer gesendeten Mail, außer jemand hat den Entwurf gelöscht, in dem es stand.
#[tokio::test]
async fn no_text_is_lost_whatever_happens() {
    let runs = (1..=12_u64)
        .chain([1102, 7031])
        .map(|seed| tokio::spawn(shuffle(seed)));
    for run in runs.collect::<Vec<_>>() {
        run.await.unwrap();
    }
}

async fn shuffle(seed: u64) {
    let mut drafts = Drafts::new(&format!("entwurf-zufall-{seed}")).await;
    drafts.gmail.mailbox().replaces_message_ids = seed.is_multiple_of(2);
    drafts.gmail.mailbox().draft_page = 2;
    let mut dice = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
    let mut history = Vec::new();
    let (mut words, mut deleted) = (Vec::new(), String::new());
    // Meist gleichen sich die Betreffe, damit sich auch die Entwürfe gleichen.
    let subject = |n: usize| format!("Probe {}", if n.is_multiple_of(3) { n } else { 0 });
    for step in 0..60 {
        let word = format!("w{step}w");
        match dice.roll(12) {
            0..=2 => {
                let listed = drafts.listed().await;
                let n = dice.roll(4);
                let (id, mut content) = match listed.get(n) {
                    Some(entry) => (entry.id.clone(), entry.content.clone()),
                    None => (format!("a-{step}"), content(&subject(step))),
                };
                content.body_html.push_str(&format!("<p>{word}</p>"));
                history.push(format!("{id} += {word}"));
                words.push(word);
                let is_new = listed.get(n).is_none();
                drafts.save(&id, &content).await;
                if is_new && dice.roll(2) == 0 {
                    history.push(format!("{id} ist groß"));
                    drafts.attach_large(&id).await;
                }
            }
            3 | 4 => {
                let how = *dice.pick(&[&"gut", &"gut", &"verloren", &"offline"]);
                history.push(format!("Hochladen: {how}"));
                match how {
                    "verloren" => drafts.lose_answer("upload/drafts"),
                    "offline" => drafts.go_offline(),
                    _ => {}
                }
                drafts.upload().await;
                drafts.go_online();
                drafts.gmail.mailbox().rewrite = None;
            }
            5 => {
                let action = *dice.pick(&[&"nichts", &"Browser", &"weiter", &"verwerfen"]);
                history.push(format!("Hochladen und Abgleich zugleich, {word}: {action}"));
                let during = During {
                    action,
                    word: &word,
                    words: &mut words,
                    deleted: &mut deleted,
                };
                upload_while(&drafts, during).await;
            }
            6 | 7 => {
                let at_gmail = drafts.gmail.drafts();
                let Some(draft) = at_gmail.get(dice.roll(at_gmail.len().max(1))) else {
                    let mail = String::from_utf8(browser_draft(&subject(0))).unwrap();
                    drafts
                        .gmail
                        .write_draft(None, format!("{mail}\r\n{word}\r\n").as_bytes());
                    words.push(word);
                    continue;
                };
                let text = text_of(&drafts.gmail, &draft.id).await;
                match dice.roll(6) {
                    0 => {
                        deleted.push_str(&text);
                        drafts.gmail.delete_draft(&draft.id);
                        history.push(format!("Gmail: {} gelöscht", draft.id));
                    }
                    1 => {
                        drafts.gmail.send_draft(&draft.id);
                        history.push(format!("Gmail: {} gesendet", draft.id));
                    }
                    _ => {
                        append(&drafts.gmail, &draft.id, &word).await;
                        history.push(format!("Gmail: {} += {word}", draft.id));
                        words.push(word);
                    }
                }
            }
            8 => {
                let listed = drafts.listed().await;
                let is_own = |id: &String| {
                    let mut listed = listed.iter();
                    listed.any(|entry| entry.remote_draft_id.as_ref() == Some(id))
                };
                let mut folder = drafts.folder().await;
                folder.retain(|id| !is_own(id));
                if let Some(message_id) = folder.pop() {
                    let adopted = drafts.adopt(&message_id, &format!("a-{step}")).await;
                    history.push(format!("{message_id} geöffnet als a-{step}: {adopted:?}"));
                }
            }
            9 if dice.roll(2) == 0 => {
                let listed = drafts.listed().await;
                let Some(entry) = listed.first() else {
                    continue;
                };
                let is_offline = dice.roll(2) == 0;
                if is_offline {
                    drafts.go_offline();
                }
                deleted.push_str(&entry.content.body_html);
                drafts.discard(&entry.id).await;
                drafts.go_online();
                history.push(format!("{} verworfen, offline: {is_offline}", entry.id));
            }
            10 if dice.roll(3) == 0 => {
                history.push("Neustart".into());
                db::delete_overtaken_drafts(drafts.setup.db())
                    .await
                    .unwrap();
                drafts.restart().await;
            }
            11 if dice.roll(3) == 0 => {
                history.push("Vergleich".into());
                drafts.gmail.expire();
                drafts.sync().await;
                drafts.setup.compare(&drafts.state).await;
            }
            _ => {
                history.push("Abgleich".into());
                drafts.sync().await;
                drafts.state.process_pending_now().await.unwrap();
            }
        }
        let listed = drafts.listed().await;
        let mut ids: Vec<_> = listed
            .iter()
            .filter_map(|e| e.remote_draft_id.as_ref())
            .collect();
        ids.sort();
        let count = ids.len();
        ids.dedup();
        assert_eq!(ids.len(), count, "{seed}: {history:#?}");
    }

    drafts.upload().await;
    drafts.state.process_pending_now().await.unwrap();
    drafts.sync().await;
    drafts.state.sync_folder_locked("DRAFT").await.unwrap();
    drafts.setup.load_older(&drafts.state).await;
    let at_gmail = drafts.gmail.drafts();
    let mut ids: Vec<_> = at_gmail.iter().map(|d| d.message_id.clone()).collect();
    ids.sort();
    assert_eq!(drafts.folder().await, ids, "{seed}: {history:#?}");
    for entry in drafts.listed().await {
        let draft = at_gmail
            .iter()
            .find(|draft| Some(&draft.message_id) == entry.remote_draft_id.as_ref())
            .unwrap_or_else(|| panic!("{seed} {}: {history:#?}", entry.id));
        let here = crate::text::html_to_text(&entry.content.body_html);
        let there = text_of(&drafts.gmail, &draft.id).await;
        let plain = crate::text::collapse_whitespace;
        assert_eq!(plain(&here), plain(&there), "{seed}: {history:#?}");
    }
    let mut kept = String::new();
    for raw in drafts.gmail.raw_mails() {
        kept.push_str(&read(raw).await.body.content);
    }
    for word in words {
        assert!(
            kept.contains(&word) || deleted.contains(&word),
            "{seed} {word}: {history:#?}"
        );
    }
    drafts.close().await;
}

/// Was geschieht, während Entwürfe hochgehen.
struct During<'a> {
    action: &'a str,
    word: &'a str,
    words: &'a mut Vec<String>,
    deleted: &'a mut String,
}

/// Lädt alles hoch und gleicht dabei ab. Ist etwas Großes dabei, geschieht `during` nach dem ersten
/// Teil, sonst schreibt jemand im Browser gleich nach dem Hochladen weiter.
async fn upload_while(drafts: &Drafts, during: During<'_>) {
    let During {
        action,
        word,
        words,
        deleted,
    } = during;
    let mut texts = HashMap::new();
    for draft in drafts.gmail.drafts() {
        let text = text_of(&drafts.gmail, &draft.id).await;
        texts.insert(draft.id, text);
    }
    let is_written = Arc::new(AtomicBool::new(false));
    {
        let mut mailbox = drafts.gmail.mailbox();
        mailbox.rewrite = Some(Box::new(|path, answer| {
            let millis = match path {
                path if path.starts_with("upload/") => 150,
                path if path.starts_with("parts/") => 50,
                _ => 0,
            };
            answer.set_delay(Duration::from_millis(millis))
        }));
        if action == "Browser" {
            let (is_written, word) = (is_written.clone(), word.to_owned());
            mailbox.meanwhile = Some(Box::new(move |path, mailbox| {
                // Der letzte Teil ersetzt den Entwurf; was davor geschieht, bleibt.
                if path == "parts/0"
                    && let Some(id) = mailbox.replacing()
                    && let Some(text) = texts.get(&id)
                    && mailbox.has_draft(&id)
                    && !is_written.swap(true, Relaxed)
                {
                    mailbox.edit_draft(&id, &appended(text, &word));
                }
            }));
        }
    }
    drafts.gmail.take_uploads();
    drafts.gmail.take_requests();
    let is_done = AtomicBool::new(false);
    let upload = async {
        drafts.upload().await;
        is_done.store(true, Relaxed);
    };
    let meanwhile = async {
        let mut has_part = false;
        while !is_done.load(Relaxed) && !has_part && drafts.gmail.take_uploads().is_empty() {
            tokio::time::sleep(Duration::from_millis(5)).await;
            let requests = drafts.gmail.take_requests();
            has_part = requests.iter().any(|path| path == "parts/0");
        }
        let newest = drafts.gmail.drafts().pop();
        // Der zuletzt geänderte ist oft gerade unterwegs.
        let own = drafts.listed().await.into_iter().next();
        match (action, newest, own) {
            ("Browser", Some(draft), _) if !has_part && !is_written.swap(true, Relaxed) => {
                append(&drafts.gmail, &draft.id, word).await;
            }
            ("weiter", _, Some(mut entry)) => {
                entry.content.body_html.push_str(&format!("<p>{word}</p>"));
                drafts.save(&entry.id, &entry.content).await;
                drafts.state.turns.changed(&entry.id);
                words.push(word.to_owned());
            }
            ("verwerfen", _, Some(entry)) => {
                deleted.push_str(&entry.content.body_html);
                drafts.state.discard_mail(&entry.id).await.unwrap();
            }
            _ => {}
        }
        drafts.sync().await;
    };
    tokio::join!(upload, meanwhile);
    if is_written.load(Relaxed) {
        words.push(word.to_owned());
    }
    drafts.gmail.mailbox().rewrite = None;
    drafts.gmail.mailbox().meanwhile = None;
}

/// Jemand hängt im Browser ein Wort an.
async fn append(gmail: &Gmail, draft_id: &str, word: &str) {
    let text = text_of(gmail, draft_id).await;
    gmail.edit_draft(draft_id, &appended(&text, word));
}

/// Was danach im Entwurf steht.
fn appended(text: &str, word: &str) -> Vec<u8> {
    let mail = String::from_utf8(browser_draft("Probe 0")).unwrap();
    let mail = mail.replace("\r\n\r\nProbe 0", &format!("\r\n\r\n{text}\r\n{word}"));
    mail.into_bytes()
}
