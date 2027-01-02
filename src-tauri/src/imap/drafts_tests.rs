//! Entwürfe auf einem echten Server, mit derselben Steuerung wie in der App.

use std::sync::atomic::{AtomicBool, Ordering};

use super::mailbox_tests::{ACCOUNT, NOTHING, PLAIN, Setup, mail, mailbox};
use super::test_proxy::{Proxy, Quirks};
use crate::db::{self, DRAFTS, OutboxEntry};
use crate::model::{ComposeKind, DraftContent, Message, Recipient};
use crate::provider::MailProvider;
use crate::sync;
use crate::sync::outbox::{
    Adoption, OutboxReport, SenderChange, adopt_draft, change_sender, discard, process_outbox,
};

const SAVED: OutboxReport = OutboxReport {
    sent: 0,
    deferred: 0,
    failed: 0,
    unclear: 0,
    drafts_uploaded: 1,
};

fn person(address: &str) -> Recipient {
    Recipient {
        name: None,
        address: Some(address.to_owned()),
    }
}

/// Ein Entwurf, dessen Betreff und Text `text` ist.
fn content(text: &str) -> DraftContent {
    DraftContent {
        subject: text.to_owned(),
        to: vec![person("bernd@example.org"), person("noch nicht fert")],
        cc: Vec::new(),
        bcc: vec![person("chefin@example.org")],
        body_html: format!("<p>{text}</p>"),
    }
}

impl Setup {
    async fn with_folders(settings: &str) -> Option<Self> {
        let setup = Self::new(settings).await?;
        setup.folders().await;
        Some(setup)
    }

    async fn write(&self, id: &str, text: &str) {
        let content = content(text);
        db::save_draft(&self.db, ACCOUNT, id, ComposeKind::New, None, &content)
            .await
            .unwrap();
    }

    async fn upload(&self) -> OutboxReport {
        process_outbox(&self.db, &self.mailbox, ACCOUNT)
            .await
            .unwrap()
    }

    async fn draft(&self, id: &str) -> OutboxEntry {
        let entry = db::get_outbox(&self.db, ACCOUNT, id).await;
        entry.unwrap().expect("in der Outbox")
    }

    /// Die Mail, als die der Entwurf auf dem Server liegt.
    async fn stored(&self, id: &str) -> Message {
        let remote = self.draft(id).await.remote_draft_id.expect("gespeichert");
        let message = db::get_message(&self.db, ACCOUNT, &remote).await;
        message.unwrap().expect("in der Liste")
    }

    /// Legt einen Entwurf aus einem anderen Programm ab und nennt seine ID.
    async fn foreign_draft(&self, draft: &str) -> String {
        self.server.deliver("Drafts", draft);
        self.sync("Drafts").await;
        let mails = self.mails("Drafts").await;
        mails.into_values().next().expect("in der Liste").id
    }

    async fn adopt(&self, message_id: &str) -> Adoption {
        adopt_draft(&self.db, &self.mailbox, ACCOUNT, message_id, "d-1")
            .await
            .unwrap()
    }

    async fn drafts_on_server(&self) -> usize {
        self.on_server("Drafts", "UNDELETED").await.len()
    }

    async fn refusing(&mut self, answer: fn(&str) -> Option<&'static str>) -> Proxy {
        let quirks = Quirks {
            answer,
            ..Quirks::default()
        };
        self.with(quirks).await
    }
}

const ADOPTED: Adoption = Adoption::Adopted {
    has_remote_files: false,
};

/// Eine angefangene Antwort mit Bild im Text, Datei und angehängter Mail.
const FOREIGN: &str = "From: anna@example.org\nTo: Bernd <bernd@example.org>\n\
    Cc: carla@example.org\nBcc: chefin@example.org\nSubject: =?utf-8?q?Gr=C3=BC=C3=9Fe?=\n\
    Message-ID: <entwurf@example.org>\nIn-Reply-To: <2@example.org>\n\
    References: <1@example.org> <2@example.org>\nMIME-Version: 1.0\n\
    Content-Type: multipart/mixed; boundary=a\n\n--a\n\
    Content-Type: multipart/related; boundary=b\n\n--b\n\
    Content-Type: text/html; charset=utf-8\n\n\
    <html><head><style>p { margin: 0 }</style></head>\
    <body><p>Hallo Bernd</p><img src=\"cid:logo@example.org\"></body></html>\n--b\n\
    Content-Type: image/png; name=logo.png\nContent-ID: <logo@example.org>\n\
    Content-Disposition: inline\nContent-Transfer-Encoding: base64\n\niVBORw0KGgo=\n--b--\n--a\n\
    Content-Type: application/pdf; name=Plan.pdf\nContent-Disposition: attachment\n\
    Content-Transfer-Encoding: base64\n\nUERG\n--a\n\
    Content-Type: message/rfc822\n\n\
    From: bernd@example.org\nSubject: Alt\n\nVon damals\n--a--\n";

/// Lässt `APPENDUID` weg. Dovecot nennt es auch, wenn es UIDPLUS gar nicht anbietet.
fn without_number(line: String) -> Option<String> {
    Some(match line.split_once(" [APPENDUID ") {
        Some((start, _)) => format!("{start} Erledigt."),
        None => line,
    })
}

fn appends(proxy: &Proxy) -> usize {
    let commands = proxy.commands();
    commands.iter().filter(|c| c.starts_with("APPEND")).count()
}

#[tokio::test]
async fn every_change_replaces_the_mail_and_keeps_its_id() {
    for settings in ["", PLAIN] {
        let Some(mut setup) = Setup::with_folders(settings).await else {
            return;
        };
        if settings == PLAIN {
            let change = without_number;
            setup
                .with(Quirks {
                    change,
                    ..Quirks::default()
                })
                .await;
        }
        setup.write("d-1", "Erster Stand").await;
        assert_eq!(setup.upload().await, SAVED);
        let first = setup.stored("d-1").await;
        assert_eq!(first.subject.as_deref(), Some("Erster Stand"));
        assert_eq!(first.body_preview.as_deref(), Some("Erster Stand"));
        assert_eq!(first.is_draft, Some(true));
        assert_eq!(first.folder_id, setup.folder_id("Drafts").await);
        // Halb Getipptes bleibt lokal, die Blindkopie steht auch auf dem Server.
        assert_eq!(first.to_recipients, Some(vec![person("bernd@example.org")]));
        let criteria = "DRAFT SEEN HEADER Bcc chefin@example.org";
        assert_eq!(setup.on_server("Drafts", criteria).await.len(), 1);
        // Ohne Änderung bleibt alles, wie es ist.
        assert_eq!(setup.upload().await, OutboxReport::default());

        let body = crate::sync::message_body(&setup.db, &setup.mailbox, ACCOUNT, &first.id).await;
        assert!(body.unwrap().unwrap().content.contains("Erster Stand"));
        for text in ["Zweiter Stand", "Dritter Stand"] {
            setup.write("d-1", text).await;
            assert_eq!(setup.upload().await, SAVED);
            assert_eq!(setup.drafts_on_server().await, 1);
            let now = setup.stored("d-1").await;
            assert_eq!(now.id, first.id);
            assert_eq!(now.subject.as_deref(), Some(text));
            assert_ne!(now.internet_message_id, first.internet_message_id);
            let body = setup.mailbox.message_body(&now.id).await.unwrap().unwrap();
            assert!(body.content.contains(text));
            // Der Text vom Stand davor ist vergessen.
            let kept = db::message_body(&setup.db, ACCOUNT, &now.id).await;
            assert_eq!(kept.unwrap(), None);
        }

        // Der Abgleich hält ihn für keinen neuen.
        setup.sync("Drafts").await;
        assert_eq!(setup.subjects("Drafts").await, ["Dritter Stand"]);
        assert_eq!(setup.stored("d-1").await.id, first.id);
        setup.write("d-1", "Letzter Stand").await;
        setup.upload().await;
        assert_eq!(setup.sync("Drafts").await.removed, 0);
        assert_eq!(setup.subjects("Drafts").await, ["Letzter Stand"]);
        assert_eq!(setup.sync("Drafts").await, NOTHING);
    }
}

/// Gmail behielte gelöschte Stände sonst unter „Alle Nachrichten“.
#[tokio::test]
async fn gmail_loses_old_drafts_through_the_trash() {
    let gmail = "imap_capability = +X-GM-EXT-1\n";
    let Some(mut setup) = Setup::with_folders(gmail).await else {
        return;
    };
    let proxy = setup.refusing(|_| None).await;
    // Nur im Papierkorb darf etwas zum Löschen vorgemerkt werden.
    let deleted_in = |commands: Vec<String>| {
        let mut open = String::new();
        let mut folders = Vec::new();
        for command in commands {
            if let Some(rest) = command.strip_prefix("SELECT \"") {
                open = rest.split('"').next().unwrap_or_default().to_owned();
            } else if command.contains("\\Deleted") {
                folders.push(open.clone());
            }
        }
        folders
    };
    setup.write("d-1", "Erster Stand").await;
    assert_eq!(setup.upload().await, SAVED);
    let first = setup.stored("d-1").await;
    setup.write("d-1", "Zweiter Stand").await;
    assert_eq!(setup.upload().await, SAVED);
    assert_eq!(setup.stored("d-1").await.id, first.id);
    assert_eq!(setup.drafts_on_server().await, 1);
    let trash = db::imap_folders(&setup.db, ACCOUNT).await.unwrap();
    let trash = trash
        .into_iter()
        .find(|folder| folder.role.as_deref() == Some("deleteditems"))
        .expect("Papierkorb");
    assert_eq!(deleted_in(proxy.commands()), [&*trash.name]);

    let entry = setup.draft("d-1").await;
    discard(&setup.db, &setup.mailbox, ACCOUNT, &entry, "weg-1")
        .await
        .unwrap();
    assert_eq!(setup.drafts_on_server().await, 0);
    assert_eq!(deleted_in(proxy.commands()), [&*trash.name]);
    assert!(setup.on_server(&trash.name, "ALL").await.is_empty());
}

#[tokio::test]
async fn an_interrupted_save_goes_on_where_it_stopped() {
    static BUSY: AtomicBool = AtomicBool::new(true);
    let Some(mut setup) = Setup::with_folders("").await else {
        return;
    };
    // Die Mail kam an, aber alles danach scheitert.
    let proxy = setup
        .refusing(|command| {
            let refused = command.starts_with("UID FETCH") && BUSY.load(Ordering::Relaxed);
            refused.then_some("NO [UNAVAILABLE] Später")
        })
        .await;
    setup.write("d-1", "Erster Stand").await;
    assert_eq!(setup.upload().await, OutboxReport::default());
    let entry = setup.draft("d-1").await;
    assert_eq!(
        (entry.remote_draft_id, entry.draft_attempt),
        (None, Some(1))
    );
    BUSY.store(false, Ordering::Relaxed);
    assert_eq!(setup.upload().await, SAVED);
    assert_eq!(appends(&proxy), 1);
    let first = setup.stored("d-1").await;
    assert_eq!(setup.draft("d-1").await.draft_attempt, None);

    // Diesmal lässt sich der alte Stand nicht löschen, und der Abgleich sieht beide.
    setup
        .refusing(|command| {
            let refused = command.starts_with("UID STORE");
            refused.then_some("NO [UNAVAILABLE] Später")
        })
        .await;
    setup.write("d-1", "Zweiter Stand").await;
    assert_eq!(setup.upload().await, OutboxReport::default());
    setup.sync("Drafts").await;
    let both = ["Erster Stand", "Zweiter Stand"];
    assert_eq!(setup.subjects("Drafts").await, both);

    // Inzwischen schrieb jemand weiter; am Ende bleibt nur der neueste Stand.
    setup.write("d-1", "Dritter Stand").await;
    let proxy = setup.refusing(|_| None).await;
    assert_eq!(setup.upload().await, SAVED);
    assert_eq!(appends(&proxy), 1);
    assert_eq!(setup.drafts_on_server().await, 1);
    assert_eq!(setup.stored("d-1").await.id, first.id);
    assert_eq!(setup.subjects("Drafts").await, ["Dritter Stand"]);
    setup.sync("Drafts").await;
    assert_eq!(setup.subjects("Drafts").await, ["Dritter Stand"]);
}

#[tokio::test]
async fn what_the_server_refuses_stays_local() {
    let Some(mut setup) = Setup::with_folders("").await else {
        return;
    };
    setup.write("d-1", "Erster Stand").await;
    setup.upload().await;
    setup
        .refusing(|command| {
            let refused = command.starts_with("APPEND");
            refused.then_some("NO [OVERQUOTA] Postfach voll")
        })
        .await;
    setup.write("d-1", "Zweiter Stand").await;
    assert_eq!(setup.upload().await, OutboxReport::default());
    let entry = setup.draft("d-1").await;
    assert!(entry.last_error.unwrap().contains("Postfach voll"));
    // Erst die nächste Änderung versucht es wieder; bis dahin gilt auf dem Server der alte.
    assert_eq!(setup.upload().await, OutboxReport::default());
    setup.sync("Drafts").await;
    assert_eq!(setup.subjects("Drafts").await, ["Erster Stand"]);

    setup.refusing(|_| None).await;
    setup.write("d-1", "Dritter Stand").await;
    assert_eq!(setup.upload().await, SAVED);
    assert_eq!(setup.draft("d-1").await.last_error, None);
    assert_eq!(setup.drafts_on_server().await, 1);
}

#[tokio::test]
async fn a_draft_deleted_elsewhere_comes_back_with_the_next_change() {
    let Some(setup) = Setup::with_folders("").await else {
        return;
    };
    setup.write("d-1", "Erster Stand").await;
    setup.upload().await;
    setup
        .elsewhere(&["SELECT Drafts", "STORE 1 +FLAGS (\\Deleted)", "EXPUNGE"])
        .await;
    setup.write("d-1", "Zweiter Stand").await;
    // Ob der Abgleich es schon weiß, ist gleich.
    assert_eq!(setup.upload().await, SAVED);
    assert_eq!(setup.drafts_on_server().await, 1);
    setup
        .elsewhere(&["SELECT Drafts", "STORE 1 +FLAGS (\\Deleted)", "EXPUNGE"])
        .await;
    setup.sync("Drafts").await;
    setup.write("d-1", "Dritter Stand").await;
    assert_eq!(setup.upload().await, SAVED);
    setup.sync("Drafts").await;
    assert_eq!(setup.subjects("Drafts").await, ["Dritter Stand"]);
}

#[tokio::test]
async fn a_server_that_renames_the_mail_gets_it_only_once() {
    let Some(mut setup) = Setup::with_folders(PLAIN).await else {
        return;
    };
    // Weder nennt er die Nummer, noch lässt er die Message-ID, wie sie war.
    let quirks = Quirks {
        change: |line| {
            let line = without_number(line)?;
            Some(match line.starts_with("Message-ID:") {
                true => line.replace(".org>", ".com>"),
                false => line,
            })
        },
        ..Quirks::default()
    };
    let proxy = setup.with(quirks).await;
    setup.write("d-1", "Erster Stand").await;
    assert_eq!(setup.upload().await, SAVED);
    assert_eq!(setup.draft("d-1").await.remote_draft_id, None);
    assert_eq!(setup.upload().await, OutboxReport::default());
    assert_eq!(appends(&proxy), 1);
}

#[tokio::test]
async fn a_missing_drafts_folder_is_created() {
    let none = "namespace inbox {\n  mailbox Drafts {\n    auto = no\n    special_use =\n  }\n  \
                mailbox Entw&APw-rfe {\n    auto = no\n  }\n}\n";
    let Some(setup) = Setup::with_folders(none).await else {
        return;
    };
    let role = || db::imap_folder_with_role(&setup.db, ACCOUNT, DRAFTS);
    assert_eq!(role().await.unwrap(), None);
    setup.write("d-1", "Erster Stand").await;
    assert_eq!(setup.upload().await, SAVED);
    let id = role().await.unwrap().expect("angelegt");
    setup.folders().await;
    assert_eq!(role().await.unwrap(), Some(id));
    setup.sync("Entw&APw-rfe").await;
    assert_eq!(setup.subjects("Entw&APw-rfe").await, ["Erster Stand"]);
}

#[tokio::test]
async fn an_answer_is_saved_with_its_quote() {
    let Some(setup) = Setup::with_folders("").await else {
        return;
    };
    setup.server.deliver_an_hour_ago("", &mail(1, &[]));
    setup.sync("INBOX").await;
    let source = setup.mails("INBOX").await["Mail 1"].clone();
    let content = content("Meine Antwort");
    let source_id = Some(source.id.as_str());
    db::save_draft(
        &setup.db,
        ACCOUNT,
        "d-1",
        ComposeKind::Reply,
        source_id,
        &content,
    )
    .await
    .unwrap();
    assert_eq!(setup.upload().await, SAVED);
    let stored = setup.stored("d-1").await;
    assert_eq!(stored.conversation_id, source.conversation_id);
    // In der offenen Unterhaltung steht er unten; die Oberfläche antwortet trotzdem auf die Mail.
    let shown = db::conversation_messages(&setup.db, ACCOUNT, &source.folder_id, &source.id).await;
    let shown: Vec<_> = shown.unwrap().into_iter().map(|m| m.id).collect();
    assert_eq!(shown, [source.id.clone(), stored.id.clone()]);
    let body = setup.mailbox.message_body(&stored.id).await;
    let html = body.unwrap().unwrap().content;
    let answer = html.find("Meine Antwort").unwrap();
    assert!(answer < html.find("Text 1").unwrap(), "{html}");
    let search = "HEADER In-Reply-To <1@example.org>";
    assert_eq!(setup.on_server("Drafts", search).await, [1]);
}

#[tokio::test]
async fn a_draft_from_another_program_goes_on_with_everything_it_has() {
    let Some(setup) = Setup::with_folders("").await else {
        return;
    };
    let id = setup.foreign_draft(FOREIGN).await;
    assert_eq!(setup.adopt(&id).await, ADOPTED);
    let entry = setup.draft("d-1").await;
    assert_eq!(entry.remote_draft_id.as_deref(), Some(&id[..]));
    let DraftContent {
        subject,
        to,
        cc,
        bcc,
        body_html,
    } = entry.content;
    assert_eq!(subject, "Grüße");
    assert_eq!(to[0].name.as_deref(), Some("Bernd"));
    assert_eq!(cc, [person("carla@example.org")]);
    assert_eq!(bcc, [person("chefin@example.org")]);
    assert!(body_html.contains("<p>Hallo Bernd</p>"), "{body_html}");
    let files = db::outbox_attachments(&setup.db, ACCOUNT, "d-1").await;
    let files: Vec<_> = files
        .unwrap()
        .into_iter()
        .map(|f| (f.name, f.content_type, f.content_id))
        .collect();
    let file = |name: &str, media_type: &str, id: Option<&str>| {
        (
            name.to_owned(),
            media_type.to_owned(),
            id.map(str::to_owned),
        )
    };
    assert_eq!(
        files,
        [
            file("logo.png", "image/png", Some("logo@example.org")),
            file("Plan.pdf", "application/pdf", None),
            file("Alt.eml", "message/rfc822", None),
        ]
    );
    // Allein vom Öffnen ändert sich auf dem Server nichts.
    assert_eq!(setup.upload().await, OutboxReport::default());

    let mut content = content("Fast fertig");
    content.body_html = "<p>Hallo Bernd,</p><img src=\"cid:logo@example.org\">".into();
    db::save_draft(&setup.db, ACCOUNT, "d-1", ComposeKind::New, None, &content)
        .await
        .unwrap();
    assert_eq!(setup.upload().await, SAVED);
    assert_eq!(setup.drafts_on_server().await, 1);
    assert_eq!(setup.stored("d-1").await.id, id);
    let search = "HEADER In-Reply-To <2@example.org> HEADER References <1@example.org>";
    assert_eq!(setup.on_server("Drafts", search).await.len(), 1);
    let again = setup.mailbox.draft_content(&id).await.unwrap().unwrap();
    assert!(again.body.content.contains("Hallo Bernd,"));
    let rest = again.rest.unwrap();
    assert_eq!(rest.answers.in_reply_to.as_deref(), Some("2@example.org"));
    let contents: Vec<_> = rest.files.iter().map(|f| &f.content[..]).collect();
    assert_eq!(contents[..2], [&b"\x89PNG\r\n\x1a\n"[..], b"PDF"]);
    let attached = String::from_utf8(contents[2].to_vec()).unwrap();
    assert!(attached.contains("Von damals"), "{attached}");
}

#[tokio::test]
async fn an_unchanged_draft_is_sent_as_it_was_written() {
    let Some(setup) = Setup::with_folders("").await else {
        return;
    };
    let id = setup.foreign_draft(FOREIGN).await;
    setup.adopt(&id).await;
    let entry = setup.draft("d-1").await;
    let mail = crate::provider::OutgoingMail {
        db: &setup.db,
        account_id: ACCOUNT,
        entry: &entry,
    };
    let ready = setup.mailbox.compose(&mail, 0).await.unwrap();
    let content = String::from_utf8(ready.content).unwrap();
    assert_eq!(content.matches("<body>").count(), 1, "{content}");
    assert!(content.contains("margin"), "{content}");
}

#[tokio::test]
async fn plain_text_keeps_its_lines() {
    let Some(setup) = Setup::with_folders("").await else {
        return;
    };
    let draft = "Subject: Notiz\nMessage-ID: <n@example.org>\n\nHallo <Anna>,\n\nbis bald\n";
    let id = setup.foreign_draft(draft).await;
    assert_eq!(setup.adopt(&id).await, ADOPTED);
    let entry = setup.draft("d-1").await;
    let expected = "<p>Hallo &lt;Anna&gt;,<br><br>bis bald</p>";
    assert_eq!(entry.content.body_html, expected);
    assert_eq!(entry.answers, None);
}

#[tokio::test]
async fn only_what_daylane_can_replace_is_continued() {
    let Some(setup) = Setup::with_folders("").await else {
        return;
    };
    let secret = "Subject: Geheim\nMessage-ID: <g@example.org>\n\
                  Content-Type: multipart/encrypted; boundary=a\n\n--a\n\
                  Content-Type: application/pgp-encrypted\n\nVersion: 1\n--a\n\
                  Content-Type: application/octet-stream\n\n???\n--a--\n";
    let id = setup.foreign_draft(secret).await;
    let refused = adopt_draft(&setup.db, &setup.mailbox, ACCOUNT, &id, "d-1").await;
    let expected = crate::texts::mail::draft_encrypted();
    assert!(refused.unwrap_err().to_string().contains(expected));

    setup
        .elsewhere(&["SELECT Drafts", "STORE 1 +FLAGS (\\Deleted)", "EXPUNGE"])
        .await;
    assert_eq!(setup.adopt(&id).await, Adoption::Gone);
    assert!(setup.subjects("Drafts").await.is_empty());

    setup.server.deliver("", &mail(1, &[]));
    setup.sync("INBOX").await;
    let received = &setup.mails("INBOX").await["Mail 1"].id;
    assert_eq!(setup.adopt(received).await, Adoption::Sent);
    let entry = db::get_outbox(&setup.db, ACCOUNT, "d-1").await;
    assert!(entry.unwrap().is_none());
}

#[tokio::test]
async fn a_continued_draft_takes_its_files_to_another_account() {
    let Some(setup) = Setup::with_folders("").await else {
        return;
    };
    let id = setup.foreign_draft(FOREIGN).await;
    setup.adopt(&id).await;
    let other = "acc-other";
    db::upsert_account(&setup.db, other, "berta@example.org", None)
        .await
        .unwrap();
    let changed = change_sender(&setup.db, &setup.mailbox, ACCOUNT, "d-1", other, "weg-1").await;
    assert_eq!(changed.unwrap(), SenderChange::Changed);
    let entry = db::get_outbox(&setup.db, other, "d-1").await.unwrap();
    let answers = entry.unwrap().answers.unwrap();
    assert_eq!(answers.references, ["1@example.org", "2@example.org"]);
    let files = db::outbox_attachments(&setup.db, other, "d-1").await;
    assert_eq!(files.unwrap().len(), 3);
    assert_eq!(setup.drafts_on_server().await, 0);
}

#[tokio::test]
async fn an_unsettled_save_goes_with_the_draft() {
    let Some(mut setup) = Setup::with_folders("").await else {
        return;
    };
    let proxy = setup
        .refusing(|command| {
            let refused = command.starts_with("UID FETCH");
            refused.then_some("NO [UNAVAILABLE] Später")
        })
        .await;
    setup.write("d-1", "Erster Stand").await;
    setup.upload().await;
    assert_eq!((appends(&proxy), setup.drafts_on_server().await), (1, 1));
    setup.refusing(|_| None).await;
    let entry = setup.draft("d-1").await;
    assert_eq!(entry.remote_draft_id, None);
    discard(&setup.db, &setup.mailbox, ACCOUNT, &entry, "weg-1")
        .await
        .unwrap();
    assert_eq!(setup.drafts_on_server().await, 0);
}

/// Ohne Netz verschwindet ein Entwurf gleich aus der Liste und später vom Server.
#[tokio::test]
async fn a_draft_discarded_offline_goes_as_soon_as_the_server_is_back() {
    let Some(mut setup) = Setup::with_folders("").await else {
        return;
    };
    let port = setup.server.port;
    setup.write("d-1", "Verworfen").await;
    setup.write("d-2", "Bleibt").await;
    setup.upload().await;
    let other = "acc-other";
    db::upsert_account(&setup.db, other, "berta@example.org", None)
        .await
        .unwrap();
    setup.write("d-3", "Zieht um").await;
    setup.upload().await;

    setup.mailbox = mailbox(&setup.server, 1, &setup.db);
    let entry = setup.draft("d-1").await;
    discard(&setup.db, &setup.mailbox, ACCOUNT, &entry, "weg-1")
        .await
        .unwrap();
    let changed = change_sender(&setup.db, &setup.mailbox, ACCOUNT, "d-3", other, "weg-3");
    assert_eq!(changed.await.unwrap(), SenderChange::Changed);
    assert_eq!(setup.subjects("Drafts").await, ["Bleibt"]);

    // Auch wenn der Abgleich ihnen zuvorkommt, kommen sie nicht zurück.
    setup.mailbox = mailbox(&setup.server, port, &setup.db);
    setup.server.deliver("Drafts", &mail(1, &[]));
    setup.sync("Drafts").await;
    assert_eq!(setup.subjects("Drafts").await, ["Bleibt", "Mail 1"]);
    assert_eq!(setup.drafts_on_server().await, 4);

    let report = sync::process_pending_ops(&setup.db, &setup.mailbox, ACCOUNT).await;
    assert_eq!(report.unwrap().done, 2);
    assert_eq!(setup.drafts_on_server().await, 2);
    setup.sync("Drafts").await;
    assert_eq!(setup.subjects("Drafts").await, ["Bleibt", "Mail 1"]);
}

#[tokio::test]
async fn a_draft_finished_elsewhere_is_no_longer_listed() {
    let Some(setup) = Setup::with_folders("").await else {
        return;
    };
    sqlx::query("UPDATE account SET provider = 'imap'")
        .execute(&setup.db)
        .await
        .unwrap();
    let listed = async || {
        let drafts = db::list_drafts(&setup.db, ACCOUNT).await.unwrap();
        drafts.into_iter().map(|d| d.id).collect::<Vec<_>>()
    };
    for id in ["d-1", "d-2"] {
        setup.write(id, id).await;
    }
    setup.upload().await;
    db::delete_overtaken_drafts(&setup.db).await.unwrap();
    assert_eq!(listed().await.len(), 2);

    // Wer dort weiterschreibt, legt eine neue Mail ab und löscht die alte.
    setup.server.deliver("Drafts", &mail(3, &[]));
    setup
        .elsewhere(&["SELECT Drafts", "STORE 1:2 +FLAGS (\\Deleted)", "EXPUNGE"])
        .await;
    // Hier änderte sich inzwischen auch etwas: Davon darf nichts verloren gehen.
    setup.write("d-2", "Hier geändert").await;
    setup.sync("Drafts").await;
    assert_eq!(listed().await, ["d-2"]);
    assert_eq!(setup.subjects("Drafts").await, ["Mail 3"]);

    // Der Editor war noch offen: Mit der nächsten Änderung gilt der Entwurf wieder.
    setup.write("d-1", "Doch weiter").await;
    assert_eq!(listed().await.len(), 2);
    assert_eq!(setup.upload().await.drafts_uploaded, 2);
    let subjects = setup.subjects("Drafts").await;
    assert_eq!(subjects, ["Doch weiter", "Hier geändert", "Mail 3"]);

    setup
        .elsewhere(&["SELECT Drafts", "STORE 1:* +FLAGS (\\Deleted)", "EXPUNGE"])
        .await;
    setup.sync("Drafts").await;
    assert!(listed().await.is_empty());
    assert!(!setup.draft("d-1").await.id.is_empty());
    db::delete_overtaken_drafts(&setup.db).await.unwrap();
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM outbox")
        .fetch_one(&setup.db)
        .await
        .unwrap();
    assert_eq!(left, 0);
}
