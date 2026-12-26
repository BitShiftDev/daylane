//! Senden über einen nachgebauten SMTP-Server, mit Kopie auf einem echten IMAP-Server und
//! derselben Steuerung wie in der App.

use std::sync::atomic::{AtomicBool, Ordering};

use super::mailbox_tests::{ACCOUNT, PLAIN, Setup, access};
use super::proto::{MailboxDatum, Response};
use super::test_proxy::{Proxy, Quirks};
use super::test_server::USER;
use super::{Access, Command, ImapMailbox};
use crate::db::{self, OutboxEntry, OutboxStatus};
use crate::model::{ComposeKind, DraftContent, Recipient};
use crate::provider::OutgoingMail;
use crate::smtp::test_server::{Accepted, END, FakeSmtp, HANG_UP, Manners};
use crate::sync::outbox::{OutboxReport, discard, process_outbox};
use crate::texts;

struct Sending {
    setup: Setup,
    smtp: FakeSmtp,
}

fn person(address: &str) -> Vec<Recipient> {
    vec![Recipient {
        name: None,
        address: Some(address.to_owned()),
    }]
}

/// Der Server legt auf, statt zu sagen, ob er die Mail annimmt.
fn silent_at_the_end(line: &str) -> Option<&'static str> {
    (line == END).then_some(HANG_UP)
}

impl Sending {
    /// `None` ohne Dovecot.
    async fn new(settings: &str) -> Option<Self> {
        Self::with(settings, Manners::default()).await
    }

    async fn with(settings: &str, manners: Manners) -> Option<Self> {
        let setup = Setup::new(settings).await?;
        let smtp = FakeSmtp::start(&setup.server, manners).await;
        let port = setup.server.port;
        let mut sending = Self { setup, smtp };
        sending.connect(port);
        sending.setup.folders().await;
        Some(sending)
    }

    /// Ab jetzt mit dem IMAP-Server unter `port`.
    fn connect(&mut self, port: u16) {
        let access = Access {
            outgoing: Some(self.smtp.outgoing()),
            ..access(&self.setup.server, port)
        };
        self.setup.mailbox = ImapMailbox::new(self.setup.db.clone(), access);
    }

    async fn through(&mut self, answer: fn(&str) -> Option<&'static str>) -> Proxy {
        let quirks = Quirks {
            answer,
            ..Quirks::default()
        };
        let proxy = Proxy::start(&self.setup.server, quirks).await;
        self.connect(proxy.port);
        proxy
    }

    async fn queue(&self, id: &str) {
        let content = DraftContent {
            subject: format!("Über {id}"),
            to: person("bernd@example.org"),
            cc: Vec::new(),
            bcc: person("chefin@example.org"),
            body_html: "<p>Hallo Bernd</p>".into(),
        };
        let db = &self.setup.db;
        db::insert_outbox(db, ACCOUNT, id, ComposeKind::New, None, &content, None)
            .await
            .unwrap();
    }

    /// Ein Entwurf, der schon auf dem Server liegt und jetzt hinausgehen soll.
    async fn queue_saved_draft(&self, id: &str) {
        let content = DraftContent {
            subject: format!("Über {id}"),
            to: person("bernd@example.org"),
            cc: Vec::new(),
            bcc: Vec::new(),
            body_html: "<p>Hallo Bernd</p>".into(),
        };
        let db = &self.setup.db;
        db::save_draft(db, ACCOUNT, id, ComposeKind::New, None, &content)
            .await
            .unwrap();
        assert_eq!(self.process().await.drafts_uploaded, 1);
        assert_eq!(self.drafts().await, (1, 1));
        let queued = db::queue_draft(db, ACCOUNT, id, &content, None).await;
        assert!(queued.unwrap());
    }

    /// Wie viele Entwürfe auf dem Server und in der Liste stehen.
    async fn drafts(&self) -> (usize, usize) {
        let there = self.setup.on_server("Drafts", "UNDELETED").await.len();
        (there, self.setup.subjects("Drafts").await.len())
    }

    async fn process(&self) -> OutboxReport {
        process_outbox(&self.setup.db, &self.setup.mailbox, ACCOUNT)
            .await
            .unwrap()
    }

    /// Wie `process`, auch wenn die Mail noch warten müsste.
    async fn retry(&self, id: &str) -> OutboxReport {
        let requeued = db::requeue_outbox(&self.setup.db, ACCOUNT, id).await;
        assert!(requeued.unwrap());
        self.process().await
    }

    async fn entry(&self, id: &str) -> OutboxEntry {
        let entry = db::get_outbox(&self.setup.db, ACCOUNT, id).await;
        entry.unwrap().expect("in der Outbox")
    }

    async fn is_done(&self) -> bool {
        let entries = db::list_outbox(&self.setup.db, ACCOUNT).await.unwrap();
        let copies: i64 = sqlx::query_scalar("SELECT count(*) FROM outbox_copy")
            .fetch_one(&self.setup.db)
            .await
            .unwrap();
        entries.is_empty() && copies == 0
    }

    /// Betreffe in „Gesendet“.
    async fn copies(&self) -> Vec<String> {
        self.setup.sync("Sent").await;
        self.setup.subjects("Sent").await
    }

    /// Legt die Mail aus der Outbox so in „Gesendet“, wie es manche Server selbst tun.
    async fn keep(&self, entry: &OutboxEntry) {
        let mail = OutgoingMail {
            db: &self.setup.db,
            account_id: ACCOUNT,
            entry,
        };
        let ready = self.setup.mailbox.compose(&mail, 0).await.unwrap();
        let content = String::from_utf8(ready.content).unwrap();
        let server = &self.setup.server;
        server.deliver("Sent", &content.replace("\r\n", "\n"));
    }
}

const SENT: OutboxReport = OutboxReport {
    sent: 1,
    deferred: 0,
    failed: 0,
    unclear: 0,
    drafts_uploaded: 0,
};

const DEFERRED: OutboxReport = OutboxReport {
    sent: 0,
    deferred: 1,
    ..SENT
};

const FAILED: OutboxReport = OutboxReport {
    sent: 0,
    failed: 1,
    ..SENT
};

const UNCLEAR: OutboxReport = OutboxReport {
    sent: 0,
    unclear: 1,
    ..SENT
};

fn header(mail: &Accepted, name: &str) -> Option<String> {
    let content = String::from_utf8(mail.content.clone()).unwrap();
    let head = content.split("\r\n\r\n").next().unwrap().to_owned();
    let line = head.lines().find_map(|l| l.strip_prefix(name))?;
    Some(line.trim().to_owned())
}

#[tokio::test]
async fn a_sent_mail_ends_up_in_sent_with_its_blind_copies() {
    for settings in ["", PLAIN] {
        let Some(sending) = Sending::new(settings).await else {
            return;
        };
        sending.queue("eins").await;
        assert_eq!(sending.process().await, SENT);
        assert!(sending.is_done().await);

        let [mail] = &sending.smtp.mails()[..] else {
            panic!("genau eine Mail");
        };
        assert_eq!(mail.sender, USER);
        assert_eq!(mail.recipients, ["bernd@example.org", "chefin@example.org"]);
        assert_eq!(header(mail, "Bcc:"), None);

        assert_eq!(sending.copies().await, ["Über eins"]);
        let copy = &sending.setup.mails("Sent").await["Über eins"];
        assert_eq!(copy.is_read, Some(true));
        assert_eq!(copy.internet_message_id, header(mail, "Message-ID:"));
        // Die Blindkopie sieht nur, wer sie gesendet hat.
        let mut other = sending.setup.other().await;
        other.command(Command::new("EXAMINE Sent")).await.unwrap();
        let search = Command::new("SEARCH HEADER Bcc chefin@example.org");
        let found = other.command(search).await.unwrap().responses;
        assert_eq!(
            found,
            [Response::MailboxData(MailboxDatum::Search(vec![1]))]
        );
    }
}

#[tokio::test]
async fn only_the_copy_is_tried_again() {
    static FULL: AtomicBool = AtomicBool::new(true);
    let Some(mut sending) = Sending::new("").await else {
        return;
    };
    let busy = |command: &str| {
        let refused = command.starts_with("APPEND") && FULL.load(Ordering::Relaxed);
        refused.then_some("NO [UNAVAILABLE] Später")
    };
    let _proxy = sending.through(busy).await;
    sending.queue("eins").await;
    assert_eq!(sending.process().await, DEFERRED);
    let entry = sending.entry("eins").await;
    assert_eq!((entry.status, entry.accepted), (OutboxStatus::Queued, true));
    // Was hinausging, wird kein Entwurf mehr.
    let recalled = db::recall_outbox(&sending.setup.db, ACCOUNT, "eins").await;
    assert!(!recalled.unwrap());

    // Lehnt der Server die Kopie endgültig ab, erfährt es der Nutzer.
    let _proxy = sending
        .through(|command| {
            let refused = command.starts_with("APPEND");
            refused.then_some("NO [OVERQUOTA] Postfach voll")
        })
        .await;
    assert_eq!(sending.retry("eins").await, FAILED);
    let entry = sending.entry("eins").await;
    assert_eq!((entry.status, entry.accepted), (OutboxStatus::Failed, true));
    assert!(entry.last_error.unwrap().contains("Postfach voll"));

    FULL.store(false, Ordering::Relaxed);
    let _proxy = sending.through(busy).await;
    assert_eq!(sending.retry("eins").await, SENT);
    assert_eq!(sending.copies().await, ["Über eins"]);
    assert_eq!(sending.smtp.mails().len(), 1);
    assert!(sending.is_done().await);
}

#[tokio::test]
async fn an_open_outcome_never_sends_again_by_itself() {
    let Some(mut sending) = Sending::new("").await else {
        return;
    };
    sending.smtp.answer(silent_at_the_end);
    sending.queue("eins").await;
    sending.queue("zwei").await;
    // Der erste Abbruch hält auch die zweite Mail auf; sie ist noch nicht versucht.
    assert_eq!(sending.process().await, DEFERRED);
    assert!(sending.entry("eins").await.send_attempted);
    assert!(!sending.entry("zwei").await.send_attempted);
    let handed_over = |sending: &Sending| {
        let commands = sending.smtp.commands();
        commands.iter().filter(|line| *line == END).count()
    };
    assert_eq!(handed_over(&sending), 1);

    // Ohne Verbindung zum Postfach ist noch nichts entschieden.
    let port = sending.setup.server.port;
    sending.connect(1);
    assert_eq!(sending.retry("eins").await, DEFERRED);
    assert_eq!(sending.entry("eins").await.status, OutboxStatus::Queued);
    sending.connect(port);
    sending.smtp.answer(|_| None);
    let report = sending.retry("eins").await;
    assert_eq!(report, OutboxReport { sent: 1, ..UNCLEAR });
    let entry = sending.entry("eins").await;
    assert_eq!(
        (entry.status, entry.accepted, entry.last_error),
        (OutboxStatus::Unclear, false, None)
    );
    // Von selbst rührt niemand sie wieder an.
    assert_eq!(sending.process().await, OutboxReport::default());
    assert_eq!(handed_over(&sending), 2);

    // „Erneut senden“: dieselbe Mail unter derselben Message-ID.
    assert_eq!(sending.retry("eins").await, SENT);
    assert_eq!(handed_over(&sending), 3);
    assert_eq!(sending.copies().await, ["Über eins", "Über zwei"]);
    assert!(sending.is_done().await);
}

#[tokio::test]
async fn the_user_may_file_an_unclear_mail_as_sent() {
    let Some(sending) = Sending::new("").await else {
        return;
    };
    sending.smtp.answer(silent_at_the_end);
    let db = &sending.setup.db;
    sending.queue("eins").await;
    assert!(!db::confirm_outbox(db, ACCOUNT, "eins").await.unwrap());
    sending.process().await;
    assert_eq!(sending.retry("eins").await, UNCLEAR);

    assert!(db::confirm_outbox(db, ACCOUNT, "eins").await.unwrap());
    assert_eq!(sending.process().await, SENT);
    assert_eq!(sending.copies().await, ["Über eins"]);
    assert!(sending.smtp.mails().is_empty());
    assert!(sending.is_done().await);
}

#[tokio::test]
async fn a_mail_found_in_sent_went_out() {
    let Some(sending) = Sending::new("").await else {
        return;
    };
    sending.smtp.answer(silent_at_the_end);
    sending.queue("eins").await;
    assert_eq!(sending.process().await, DEFERRED);
    let entry = sending.entry("eins").await;
    assert!(entry.send_attempted && !entry.accepted);
    sending.keep(&entry).await;
    assert_eq!(sending.retry("eins").await, SENT);

    // Legt der Server selbst eine Kopie ab, kommt keine zweite dazu.
    sending.smtp.answer(|_| None);
    sending.queue("zwei").await;
    sending.keep(&sending.entry("zwei").await).await;
    assert_eq!(sending.process().await, SENT);
    assert!(sending.is_done().await);
    assert_eq!(sending.setup.sync("Sent").await.upserted, 2);
}

#[tokio::test]
async fn an_unreadable_sent_folder_leaves_it_open() {
    let Some(mut sending) = Sending::new("").await else {
        return;
    };
    sending.smtp.answer(silent_at_the_end);
    sending.queue("eins").await;
    assert_eq!(sending.process().await, DEFERRED);
    let _proxy = sending
        .through(|command| {
            let refused = command.starts_with("UID SEARCH");
            refused.then_some("NO [CANNOT] Suche nicht möglich")
        })
        .await;
    assert_eq!(sending.retry("eins").await, UNCLEAR);
}

#[tokio::test]
async fn refusals_say_why_and_send_nothing() {
    let small = Manners {
        offers: &["SIZE 300", "AUTH PLAIN"],
        ..Manners::default()
    };
    let Some(sending) = Sending::with("", small).await else {
        return;
    };
    sending.queue("groß").await;
    assert_eq!(sending.process().await, FAILED);
    let entry = sending.entry("groß").await;
    let reason = entry.last_error.unwrap();
    assert!(
        reason.contains("zu groß") && !entry.send_attempted,
        "{reason}"
    );
    assert!(!sending.smtp.commands().iter().any(|c| c == "DATA"));

    let Some(sending) = Sending::new("").await else {
        return;
    };
    type Case = (fn(&str) -> Option<&'static str>, OutboxReport, &'static str);
    let cases: [Case; 5] = [
        (
            |line| (line == END).then_some("554 5.7.1 Sieht aus wie Spam"),
            FAILED,
            "wie Spam",
        ),
        (
            |line| (line == END).then_some("451 4.3.0 Gleich noch einmal"),
            DEFERRED,
            "Gleich noch einmal",
        ),
        (
            |line| line.contains("<chefin@").then_some("550 5.1.1 Unbekannt"),
            FAILED,
            "chefin@example.org",
        ),
        (
            |line| line.starts_with("AUTH").then_some("535 5.7.8 Nein"),
            FAILED,
            "Passwort zum Senden",
        ),
        (
            |line| (line == "DATA").then_some(HANG_UP),
            DEFERRED,
            "Verbindung",
        ),
    ];
    for (n, (answer, expected, reason)) in cases.into_iter().enumerate() {
        let id = format!("mail-{n}");
        sending.smtp.answer(answer);
        sending.queue(&id).await;
        assert_eq!(sending.process().await, expected, "{reason}");
        let entry = sending.entry(&id).await;
        let shown = entry.last_error.unwrap();
        assert!(shown.contains(reason), "{shown}");
        assert!(!entry.send_attempted && !entry.accepted, "{reason}");

        // Nichts ging hinaus, also darf der nächste Versuch es ohne Rückfrage.
        sending.smtp.answer(|_| None);
        assert_eq!(sending.retry(&id).await, SENT, "{reason}");
    }
    assert_eq!(sending.smtp.mails().len(), 5);
    assert_eq!(sending.copies().await.len(), 5);
}

#[tokio::test]
async fn without_a_server_for_sending_the_mail_waits_for_the_user() {
    let Some(mut sending) = Sending::new("").await else {
        return;
    };
    let port = sending.setup.server.port;
    let access = access(&sending.setup.server, port);
    sending.setup.mailbox = ImapMailbox::new(sending.setup.db.clone(), access);
    sending.queue("eins").await;
    assert_eq!(sending.process().await, FAILED);
    let reason = sending.entry("eins").await.last_error;
    assert_eq!(reason.as_deref(), Some(texts::smtp::no_server()));
}

#[tokio::test]
async fn a_missing_sent_folder_is_created() {
    let none = "namespace inbox {\n  mailbox Sent {\n    auto = no\n    special_use =\n  }\n}\n";
    let Some(sending) = Sending::new(none).await else {
        return;
    };
    let role = || db::imap_folder_with_role(&sending.setup.db, ACCOUNT, db::SENT_ITEMS);
    assert_eq!(role().await.unwrap(), None);
    sending.queue("eins").await;
    assert_eq!(sending.process().await, SENT);

    // Der nächste Abgleich der Ordner erkennt ihn wieder.
    let id = role().await.unwrap().expect("angelegt");
    sending.setup.folders().await;
    assert_eq!(role().await.unwrap(), Some(id.clone()));
    let name = db::imap_folder(&sending.setup.db, ACCOUNT, &id).await;
    let name = name.unwrap().unwrap().name;
    sending.setup.sync(&name).await;
    assert_eq!(sending.setup.subjects(&name).await, ["Über eins"]);
}

/// So steht es bei Gmail an der Mail, nachdem der Server sie annahm.
#[tokio::test]
async fn where_the_server_files_itself_there_is_no_copy() {
    let Some(sending) = Sending::new("").await else {
        return;
    };
    let db = &sending.setup.db;
    sending.queue("eins").await;
    db::begin_delivery(db, ACCOUNT, "eins", None).await.unwrap();
    db::accept_outbox(db, ACCOUNT, "eins").await.unwrap();
    assert_eq!(sending.process().await, SENT);
    assert!(sending.copies().await.is_empty());
    assert!(sending.smtp.mails().is_empty());
}

#[tokio::test]
async fn the_draft_goes_when_the_mail_is_sent() {
    static BUSY: AtomicBool = AtomicBool::new(true);
    for settings in ["", PLAIN] {
        BUSY.store(true, Ordering::Relaxed);
        let Some(mut sending) = Sending::new(settings).await else {
            return;
        };
        sending.queue_saved_draft("eins").await;
        let _proxy = sending
            .through(|command| {
                let refused = command.starts_with("UID STORE") && BUSY.load(Ordering::Relaxed);
                refused.then_some("NO [UNAVAILABLE] Später")
            })
            .await;
        assert_eq!(sending.process().await, DEFERRED);
        assert!(sending.entry("eins").await.accepted);
        assert_eq!(sending.drafts().await, (1, 1));
        BUSY.store(false, Ordering::Relaxed);
        // Nur der Entwurf fehlte noch; Mail und Kopie gibt es weiter genau einmal.
        assert_eq!(sending.retry("eins").await, SENT);
        assert_eq!(sending.drafts().await, (0, 0));
        assert_eq!(sending.smtp.mails().len(), 1);
        assert_eq!(sending.setup.on_server("Sent", "ALL").await, [1]);
        assert!(sending.is_done().await);
    }
}

#[tokio::test]
async fn a_draft_that_cannot_go_does_not_undo_the_sending() {
    let Some(mut sending) = Sending::new("").await else {
        return;
    };
    sending.queue_saved_draft("eins").await;
    let _proxy = sending
        .through(|command| {
            let refused = command.starts_with("UID STORE");
            refused.then_some("NO [NOPERM] Nicht erlaubt")
        })
        .await;
    assert_eq!(sending.process().await, SENT);
    assert!(sending.is_done().await);
    assert_eq!(sending.drafts().await, (1, 1));
}

#[tokio::test]
async fn the_draft_goes_when_the_mail_turns_up_in_sent() {
    let Some(sending) = Sending::new("").await else {
        return;
    };
    sending.queue_saved_draft("eins").await;
    sending.smtp.answer(silent_at_the_end);
    assert_eq!(sending.process().await, DEFERRED);
    // Solange offen ist, ob die Mail hinausging, bleibt der Entwurf.
    assert_eq!(sending.drafts().await, (1, 1));
    sending.keep(&sending.entry("eins").await).await;
    assert_eq!(sending.retry("eins").await, SENT);
    assert_eq!(sending.drafts().await, (0, 0));
}

#[tokio::test]
async fn discarding_an_unclear_mail_takes_its_draft_along() {
    let Some(sending) = Sending::new("").await else {
        return;
    };
    sending.queue_saved_draft("eins").await;
    sending.smtp.answer(silent_at_the_end);
    sending.process().await;
    assert_eq!(sending.retry("eins").await, UNCLEAR);
    let entry = sending.entry("eins").await;
    let Setup { db, mailbox, .. } = &sending.setup;
    discard(db, mailbox, ACCOUNT, &entry, "weg-1")
        .await
        .unwrap();
    assert_eq!(sending.drafts().await, (0, 0));
    assert!(sending.is_done().await);
}
