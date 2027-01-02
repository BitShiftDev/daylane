//! Abgleich eines ganzen Postfachs gegen einen echten Server, mit derselben
//! Steuerung wie in der App.

use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use super::test_proxy::{Proxy, Quirks};
use super::test_server::{TestServer, USER};
use super::{Access, Command, Connection, Connector, ImapMailbox, Server};
use crate::auth::store::MemoryStore;
use crate::auth::{AuthError, SecretStore};
use crate::db::{self, Db};
use crate::model::{AttachmentKind, BodyType, Message};
use crate::provider::{MailProvider, ProviderError};
use crate::sync::{self, Reach, SyncError, SyncReport};

pub(super) const ACCOUNT: &str = "acc-1";
/// Ein Server ohne alles, was den Abgleich erleichtert.
pub(super) const PLAIN: &str = "imap_capability = IMAP4rev1 SASL-IR LITERAL+\n";

pub(crate) struct Setup {
    pub server: TestServer,
    pub db: Db,
    pub mailbox: ImapMailbox,
}

/// Eine Mail mit Message-ID `<n@example.org>`, auf `answers` als Antwort.
pub(super) fn mail(n: u32, answers: &[u32]) -> String {
    let references: Vec<String> = answers
        .iter()
        .map(|n| format!("<{n}@example.org>"))
        .collect();
    let references = match references.is_empty() {
        true => String::new(),
        false => format!("References: {}\n", references.join(" ")),
    };
    format!(
        "From: Bernd <bernd@example.org>\nTo: anna@example.org\nSubject: Mail {n}\n\
         Message-ID: <{n}@example.org>\n{references}Date: Fri, 25 Dec 2026 10:00:00 +0100\n\n\
         Text {n}\n"
    )
}

impl Setup {
    pub async fn new(settings: &str) -> Option<Self> {
        let server = TestServer::start_with(settings)?;
        let db = db::open_in_memory().await;
        db::upsert_account(&db, ACCOUNT, USER, None).await.unwrap();
        let mailbox = mailbox(&server, server.port, &db);
        Some(Self {
            server,
            db,
            mailbox,
        })
    }

    /// Dasselbe Postfach, ab jetzt über einen Server mit diesen Eigenheiten.
    pub async fn with(&mut self, quirks: Quirks) -> Proxy {
        let proxy = Proxy::start(&self.server, quirks).await;
        self.mailbox = mailbox(&self.server, proxy.port, &self.db);
        proxy
    }

    pub async fn folders(&self) -> SyncReport {
        let report = sync::sync_mail_folders(&self.db, &self.mailbox, ACCOUNT)
            .await
            .unwrap();
        sync::sync_folder_roles(&self.db, &self.mailbox, ACCOUNT)
            .await
            .unwrap();
        report
    }

    /// Namen, Zahl der Mails und der ungelesenen aller Ordner.
    pub async fn folder_list(&self) -> BTreeMap<String, (i64, i64)> {
        let folders = db::list_folders(&self.db, ACCOUNT).await.unwrap();
        folders
            .into_iter()
            .map(|f| {
                let counts = (f.total_count.unwrap_or(-1), f.unread_count.unwrap_or(-1));
                (f.display_name.unwrap_or_default(), counts)
            })
            .collect()
    }

    pub async fn folder_id(&self, name: &str) -> String {
        let folders = db::imap_folders(&self.db, ACCOUNT).await.unwrap();
        folders.into_iter().find(|f| f.name == name).unwrap().id
    }

    pub async fn try_sync(&self, folder: &str) -> Result<SyncReport, SyncError> {
        let id = self.folder_id(folder).await;
        sync::sync_messages(&self.db, &self.mailbox, ACCOUNT, &id).await
    }

    pub async fn sync(&self, folder: &str) -> SyncReport {
        self.try_sync(folder).await.unwrap()
    }

    /// Alle Mails eines Ordners, nach Betreff.
    pub async fn mails(&self, folder: &str) -> BTreeMap<String, Message> {
        let id = self.folder_id(folder).await;
        let mails = db::list_messages(&self.db, ACCOUNT, &id, 10_000).await;
        let mails = mails.unwrap().into_iter();
        mails
            .map(|m| (m.subject.clone().unwrap_or_default(), m))
            .collect()
    }

    pub async fn subjects(&self, folder: &str) -> Vec<String> {
        self.mails(folder).await.into_keys().collect()
    }

    /// Ein anderes Mailprogramm, das dasselbe Postfach benutzt.
    pub async fn other(&self) -> Connection {
        let server = Server::new("localhost", self.server.port).unwrap();
        Connector::trusting(self.server.roots())
            .unwrap()
            .sign_in(&server, USER, self.server.password())
            .await
            .unwrap()
    }

    pub async fn elsewhere(&self, commands: &[&str]) {
        let mut other = self.other().await;
        for command in commands {
            other.command(Command::new(command)).await.unwrap();
        }
    }
}

/// Ein Schlüsselbund, in dem nur das Passwort von `ACCOUNT` steht.
fn secrets(password: &str) -> Arc<MemoryStore> {
    let store = MemoryStore::default();
    store.save(ACCOUNT, password).unwrap();
    Arc::new(store)
}

/// Das Postfach, wie es unter `port` zu erreichen ist.
pub(super) fn mailbox(server: &TestServer, port: u16, db: &Db) -> ImapMailbox {
    ImapMailbox::new(db.clone(), access(server, port))
}

pub(super) fn access(server: &TestServer, port: u16) -> Access {
    Access {
        connector: Connector::trusting(server.roots()).unwrap(),
        server: Server::new("localhost", port).unwrap(),
        user: USER.to_owned(),
        account_id: ACCOUNT.to_owned(),
        secrets: secrets(server.password()),
        outgoing: None,
    }
}

pub(super) const NOTHING: SyncReport = SyncReport {
    upserted: 0,
    removed: 0,
    full: false,
    partial: false,
};

// ---------- Ordner ----------

#[tokio::test]
async fn folders_show_names_roles_and_counts() {
    for settings in ["", PLAIN] {
        let Some(setup) = Setup::new(settings).await else {
            return;
        };
        setup.server.deliver("", &mail(1, &[]));
        setup.server.deliver("", &mail(2, &[]));
        setup
            .elsewhere(&["CREATE Projekte.Garten", "CREATE B&APw-cher"])
            .await;
        setup
            .elsewhere(&["SELECT INBOX", "STORE 1 +FLAGS (\\Seen)"])
            .await;

        setup.folders().await;
        let folders = setup.folder_list().await;
        assert_eq!(folders["Posteingang"], (2, 1));
        assert_eq!(folders["Bücher"], (0, 0));
        assert_eq!(folders["Garten"], (0, 0));
        for (role, name) in [
            ("inbox", "INBOX"),
            ("sentitems", "Sent"),
            ("deleteditems", "Trash"),
        ] {
            let id = db::well_known_folder(&setup.db, ACCOUNT, role)
                .await
                .unwrap();
            assert_eq!(id, Some(setup.folder_id(name).await), "{role}");
        }
        assert_eq!(setup.folders().await, NOTHING);
    }
}

#[tokio::test]
async fn a_renamed_folder_keeps_its_mails_and_a_deleted_one_vanishes() {
    let Some(setup) = Setup::new("").await else {
        return;
    };
    setup.elsewhere(&["CREATE Alt", "CREATE Weg"]).await;
    setup.server.deliver("Alt", &mail(1, &[]));
    setup.folders().await;
    setup.sync("Alt").await;
    let before = setup.mails("Alt").await;

    setup.elsewhere(&["RENAME Alt Neu", "DELETE Weg"]).await;
    let report = setup.folders().await;
    assert_eq!((report.upserted, report.removed), (1, 1));
    let folders = setup.folder_list().await;
    assert!(folders.contains_key("Neu") && !folders.contains_key("Weg"));
    assert_eq!(setup.sync("Neu").await, NOTHING);
    assert_eq!(setup.mails("Neu").await, before);
}

// ---------- Mails ----------

#[tokio::test]
async fn reads_a_folder_without_changing_it() {
    let Some(setup) = Setup::new("").await else {
        return;
    };
    setup.server.deliver("", &mail(1, &[]));
    setup.server.deliver(
        "",
        "From: Bernd <bernd@example.org>\nSubject: =?utf-8?q?Gr=C3=BC=C3=9Fe?=\n\
         Message-ID: <2@example.org>\nImportance: high\n\
         Content-Type: multipart/mixed; boundary=b\n\n--b\n\
         Content-Type: text/html; charset=utf-8\n\n<p>Hallo   <b>Anna</b> &amp; Co</p>\n--b\n\
         Content-Type: application/pdf; name=\"Plan.pdf\"\nContent-Disposition: attachment\n\
         Content-Transfer-Encoding: base64\n\nUERG\n--b--\n",
    );
    setup.folders().await;
    let report = setup.sync("INBOX").await;
    assert_eq!((report.upserted, report.full), (2, true));

    let mails = setup.mails("INBOX").await;
    let second = &mails["Grüße"];
    assert_eq!(second.body_preview.as_deref(), Some("Hallo Anna & Co"));
    assert_eq!(second.importance.as_deref(), Some("high"));
    assert_eq!(second.is_read, Some(false));
    assert_eq!(second.has_attachments, Some(true));
    assert!(second.received_at.is_some());
    assert_eq!(mails["Mail 1"].has_attachments, Some(false));
    assert_eq!(
        mails["Mail 1"].sent_at.as_deref(),
        Some("2026-12-25T09:00:00Z")
    );

    let body = setup
        .mailbox
        .message_body(&second.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(body.content_type, BodyType::Html);
    assert!(body.content.contains("<b>Anna</b>"));
    let attachments = setup
        .mailbox
        .list_attachments(&second.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(attachments.len(), 1);
    assert_eq!(attachments[0].name, "Plan.pdf");
    let content = |id: String| {
        let mailbox = setup.mailbox.clone();
        let mail = second.id.clone();
        async move { mailbox.attachment_content(&mail, &id).await.unwrap() }
    };
    assert_eq!(
        content(attachments[0].id.clone()).await,
        Some(b"PDF".to_vec())
    );
    assert_eq!(content("7".to_owned()).await, None);
    let again = setup
        .mailbox
        .get_message(&second.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!((&again.id, &again.subject), (&second.id, &second.subject));

    // Noch hat kein Programm die Mails angefasst.
    assert_eq!(setup.server.untouched(""), 2);
    assert_eq!(setup.sync("INBOX").await, NOTHING);
}

#[tokio::test]
async fn finds_new_changed_and_deleted_mails() {
    for settings in ["", PLAIN] {
        let Some(setup) = Setup::new(settings).await else {
            return;
        };
        for n in 1..=4 {
            setup.server.deliver("", &mail(n, &[]));
        }
        setup.folders().await;
        setup.sync("INBOX").await;
        let ids = setup.mails("INBOX").await;
        assert_eq!(setup.sync("INBOX").await, NOTHING);

        // Markierungen.
        setup
            .elsewhere(&["SELECT INBOX", "STORE 1 +FLAGS (\\Seen \\Flagged)"])
            .await;
        assert_eq!(setup.sync("INBOX").await.upserted, 1);
        let mails = setup.mails("INBOX").await;
        assert_eq!(mails["Mail 1"].is_read, Some(true));
        assert_eq!(mails["Mail 1"].flag_status.as_deref(), Some("flagged"));
        assert_eq!(mails["Mail 1"].subject.as_deref(), Some("Mail 1"));

        // Zum Löschen vorgemerkt heißt gelöscht, bis es jemand zurücknimmt.
        setup
            .elsewhere(&["SELECT INBOX", "STORE 2 +FLAGS (\\Deleted)"])
            .await;
        assert_eq!(setup.sync("INBOX").await.removed, 1);
        assert_eq!(setup.sync("INBOX").await, NOTHING);
        setup
            .elsewhere(&["SELECT INBOX", "STORE 2 -FLAGS (\\Deleted)"])
            .await;
        assert_eq!(setup.sync("INBOX").await.upserted, 1);

        // Eine geht, eine kommt: Die Zahl der Mails bleibt gleich.
        setup
            .elsewhere(&["SELECT INBOX", "STORE 3 +FLAGS (\\Deleted)", "EXPUNGE"])
            .await;
        setup.server.deliver("", &mail(5, &[]));
        let report = setup.sync("INBOX").await;
        assert_eq!((report.upserted, report.removed), (1, 1));
        let mails = setup.mails("INBOX").await;
        let subjects: Vec<&str> = mails.keys().map(String::as_str).collect();
        assert_eq!(subjects, ["Mail 1", "Mail 2", "Mail 4", "Mail 5"]);
        assert_eq!(mails["Mail 4"].id, ids["Mail 4"].id);
        assert_eq!(mails["Mail 5"].body_preview.as_deref(), Some("Text 5"));
        assert_eq!(setup.sync("INBOX").await, NOTHING);
    }
}

#[tokio::test]
async fn a_restart_loads_nothing_twice() {
    let Some(mut setup) = Setup::new("").await else {
        return;
    };
    setup.server.deliver("", &mail(1, &[]));
    setup.folders().await;
    setup.sync("INBOX").await;
    let before = setup.mails("INBOX").await;

    let proxy = setup.with(Quirks::default()).await;
    assert_eq!(setup.folders().await, NOTHING);
    proxy.commands();
    assert_eq!(setup.sync("INBOX").await, NOTHING);
    assert_eq!(proxy.commands(), [r#"EXAMINE "INBOX" (CONDSTORE)"#]);
    assert_eq!(setup.mails("INBOX").await, before);

    // Und danach nur, was sich geändert hat.
    setup
        .elsewhere(&["SELECT INBOX", "STORE 1 +FLAGS (\\Seen)"])
        .await;
    assert_eq!(setup.sync("INBOX").await.upserted, 1);
    let commands = proxy.commands();
    assert_eq!(commands.len(), 2, "{commands:?}");
    assert!(commands[1].contains("CHANGEDSINCE"), "{commands:?}");
}

#[tokio::test]
async fn an_interrupted_first_sync_continues_where_it_stopped() {
    let Some(setup) = Setup::new("").await else {
        return;
    };
    for n in 1..=450 {
        setup.server.deliver("", &mail(n, &[]));
    }
    setup.folders().await;
    let inbox = setup.folder_id("INBOX").await;
    // Nur die erste Seite kommt an und wird gespeichert.
    let page = setup.mailbox.messages_delta(&inbox, None).await.unwrap();
    assert_eq!(page.changes.len(), 200);
    let mails: Vec<Message> = page
        .changes
        .into_iter()
        .map(|change| match change {
            crate::model::Change::Upsert(mail) => mail,
            other => panic!("{other:?}"),
        })
        .collect();
    db::upsert_messages(&setup.db, ACCOUNT, &mails)
        .await
        .unwrap();
    let first = setup.mails("INBOX").await;
    // Die neuesten zuerst, und gleich mit Vorschau.
    assert!(first.contains_key("Mail 450") && !first.contains_key("Mail 1"));
    assert!(first.values().all(|m| m.body_preview.is_some()));

    let report = setup.sync("INBOX").await;
    assert_eq!((report.upserted, report.removed), (450, 0));
    let all = setup.mails("INBOX").await;
    assert_eq!(all.len(), 450);
    assert_eq!(all["Mail 450"], first["Mail 450"]);

    // Danach kommen die fehlenden Vorschauen.
    let missing = all.values().filter(|m| m.body_preview.is_none()).count();
    assert!(missing > 0);
    assert_eq!(setup.sync("INBOX").await.upserted, missing);
    let all = setup.mails("INBOX").await;
    assert_eq!(all["Mail 1"].body_preview.as_deref(), Some("Text 1"));
    assert_eq!(setup.sync("INBOX").await, NOTHING);
}

#[tokio::test]
async fn a_renumbered_folder_keeps_ids_and_texts() {
    let Some(setup) = Setup::new("").await else {
        return;
    };
    setup.elsewhere(&["CREATE Verein"]).await;
    for n in 1..=3 {
        setup.server.deliver("Verein", &mail(n, &[]));
    }
    setup.folders().await;
    setup.sync("Verein").await;
    let before = setup.mails("Verein").await;
    let second = before["Mail 2"].id.clone();
    sync::message_body(&setup.db, &setup.mailbox, ACCOUNT, &second)
        .await
        .unwrap()
        .unwrap();

    // Dasselbe unter demselben Namen, aber mit neuen Nummern.
    setup
        .elsewhere(&[
            "RENAME Verein Alt",
            "CREATE Verein",
            "SELECT Alt",
            "COPY 2:3 Verein",
        ])
        .await;
    setup.elsewhere(&["DELETE Alt"]).await;
    // Schon vor dem Abgleich findet Daylane die Mail an ihrer Message-ID wieder.
    let body = setup.mailbox.message_body(&second).await.unwrap();
    assert_eq!(body.unwrap().content, "Text 2\r\n");

    let report = setup.sync("Verein").await;
    assert!(report.full);
    let after = setup.mails("Verein").await;
    assert_eq!(after.keys().collect::<Vec<_>>(), ["Mail 2", "Mail 3"]);
    assert_eq!(after["Mail 2"].id, second);
    assert_eq!(after["Mail 3"].id, before["Mail 3"].id);
    let body = db::message_body(&setup.db, ACCOUNT, &second).await.unwrap();
    assert_eq!(body.unwrap().content, "Text 2\r\n");
    assert_eq!(setup.sync("Verein").await, NOTHING);
}

/// `BODYSTRUCTURE` einer so tief verschachtelten Mail liest Daylane nicht.
#[tokio::test]
async fn a_mail_the_answer_of_which_is_unreadable_still_arrives() {
    let Some(setup) = Setup::new("").await else {
        return;
    };
    let mut nested = String::from("Subject: Tief\nMessage-ID: <t@example.org>\n");
    for n in 0..40 {
        nested += &format!("Content-Type: multipart/mixed; boundary=b{n}\n\n--b{n}\n");
    }
    nested += "Content-Type: text/plain\n\nTief unten\n";
    setup.server.deliver("", &mail(1, &[]));
    setup.server.deliver("", &nested);
    setup.folders().await;
    setup.sync("INBOX").await;
    let mails = setup.mails("INBOX").await;
    assert_eq!(mails.keys().collect::<Vec<_>>(), ["Mail 1", "Tief"]);
    assert_eq!(mails["Mail 1"].body_preview.as_deref(), Some("Text 1"));
    let body = setup.mailbox.message_body(&mails["Tief"].id).await;
    assert!(body.unwrap().unwrap().content.starts_with("Tief unten"));
}

/// Auch dann gilt sie nicht als gelöscht, und die übrigen Texte kommen trotzdem.
#[tokio::test]
async fn a_mail_that_cannot_be_read_at_all_stays_in_the_list() {
    let Some(mut setup) = Setup::new("").await else {
        return;
    };
    setup.server.deliver("", &mail(1, &[]));
    setup.server.deliver("", &mail(2, &[]));
    setup.folders().await;
    setup.sync("INBOX").await;
    let quirks = Quirks {
        change: |line| {
            let broken = line
                .replace("UID 2 BODYSTRUCTURE (", "UID 2 BODYSTRUCTURE ((")
                .replace("UID 2 BODY[] {", "UID 2 BODY[ {");
            Some(broken)
        },
        ..Quirks::default()
    };
    setup.with(quirks).await;
    let inbox = setup.folder_id("INBOX").await;
    let id = setup.mails("INBOX").await["Mail 2"].id.clone();

    let body = sync::message_body(&setup.db, &setup.mailbox, ACCOUNT, &id).await;
    assert!(
        matches!(
            body,
            Err(SyncError::Provider(ProviderError::InvalidResponse(_)))
        ),
        "{body:?}"
    );
    let mut unreadable = HashSet::new();
    let stored = sync::prefetch_bodies(
        &setup.db,
        &setup.mailbox,
        ACCOUNT,
        &inbox,
        10,
        Reach::All,
        &mut unreadable,
    );
    assert_eq!(stored.await.unwrap(), 1);
    assert_eq!(unreadable, HashSet::from([id]));
    assert_eq!(setup.subjects("INBOX").await, ["Mail 1", "Mail 2"]);
}

/// Google sperrt den Zugang, wenn an einem Tag zu viel über IMAP kommt.
#[tokio::test]
async fn older_texts_of_gmail_have_a_daily_share() {
    for (settings, is_limited) in [("imap_capability = +X-GM-EXT-1\n", true), ("", false)] {
        let Some(setup) = Setup::new(settings).await else {
            return;
        };
        let text = "Text ".repeat(1_000);
        let long = mail(1, &[]).replace("Text 1", &text);
        setup.server.deliver("", &long);
        setup.folders().await;
        setup.sync("INBOX").await;
        let received = async || setup.mailbox.talk().await.received_today();
        let before = received().await;
        assert!(before > 0);
        let id = setup.mails("INBOX").await["Mail 1"].id.clone();
        setup.mailbox.message_body(&id).await.unwrap();
        let bytes = received().await - before;
        assert!((5_000..6_000).contains(&bytes), "{bytes}");

        assert!(setup.mailbox.has_room_for_older_texts().await);
        let mut talk = setup.mailbox.talk().await;
        talk.count_as_received(1_000_000_000);
        drop(talk);
        assert_eq!(setup.mailbox.has_room_for_older_texts().await, !is_limited);
    }
}

#[tokio::test]
async fn an_attached_mail_comes_as_a_file() {
    let Some(setup) = Setup::new("").await else {
        return;
    };
    setup.server.deliver(
        "",
        "Subject: Weiterleitung\nContent-Type: multipart/mixed; boundary=b\n\n--b\n\
         Content-Type: text/plain\n\nSiehe Anhang\n--b\n\
         Content-Type: message/rfc822\n\nSubject: Original\nFrom: c@example.org\n\nInnen\n--b--\n",
    );
    setup.folders().await;
    setup.sync("INBOX").await;
    let mails = setup.mails("INBOX").await;
    let id = &mails["Weiterleitung"].id;
    let attachments = setup.mailbox.list_attachments(id).await.unwrap().unwrap();
    assert_eq!(attachments.len(), 1);
    assert_eq!(attachments[0].kind, AttachmentKind::Item);
    assert_eq!(attachments[0].name, "Original");
    let content = setup
        .mailbox
        .attachment_content(id, &attachments[0].id)
        .await;
    let content = String::from_utf8(content.unwrap().unwrap()).unwrap();
    assert!(content.starts_with("Subject: Original"), "{content}");
}

#[tokio::test]
async fn a_mail_deleted_elsewhere_has_no_text_any_more() {
    let Some(setup) = Setup::new("").await else {
        return;
    };
    setup.server.deliver("", &mail(1, &[]));
    setup.folders().await;
    setup.sync("INBOX").await;
    let id = setup.mails("INBOX").await["Mail 1"].id.clone();
    setup
        .elsewhere(&["SELECT INBOX", "STORE 1 +FLAGS (\\Deleted)", "EXPUNGE"])
        .await;
    assert_eq!(setup.mailbox.message_body(&id).await.unwrap(), None);
    assert_eq!(setup.mailbox.message_body("unbekannt").await.unwrap(), None);
}

// ---------- Unterhaltungen ----------

#[tokio::test]
async fn answers_join_a_conversation_across_folders() {
    let Some(setup) = Setup::new("").await else {
        return;
    };
    setup.server.deliver("", &mail(1, &[]));
    setup.server.deliver("", &mail(3, &[2]));
    setup.server.deliver("", &mail(9, &[]));
    setup.folders().await;
    setup.sync("INBOX").await;
    let mails = setup.mails("INBOX").await;
    let conversation = |mails: &BTreeMap<String, Message>, n: u32| {
        mails[&format!("Mail {n}")].conversation_id.clone().unwrap()
    };
    assert_ne!(conversation(&mails, 1), conversation(&mails, 3));

    // Die eigene Antwort in „Gesendet“ verbindet beide.
    setup.server.deliver("Sent", &mail(2, &[1]));
    setup.sync("Sent").await;
    let sent = setup.mails("Sent").await;
    let mails = setup.mails("INBOX").await;
    assert_eq!(conversation(&mails, 1), conversation(&sent, 2));
    assert_eq!(conversation(&mails, 3), conversation(&sent, 2));
    assert_ne!(conversation(&mails, 9), conversation(&sent, 2));
}

// ---------- Server mit Eigenheiten ----------

/// Manche Server lassen `* SEARCH` weg, wenn sie nichts finden.
#[tokio::test]
async fn copes_with_missing_answers() {
    let Some(mut setup) = Setup::new(PLAIN).await else {
        return;
    };
    setup.server.deliver("", &mail(1, &[]));
    setup.server.deliver("", &mail(2, &[]));
    setup
        .with(Quirks {
            change: |line| (line != "* SEARCH" && !line.contains("[UIDNEXT")).then_some(line),
            ..Quirks::default()
        })
        .await;
    setup.folders().await;
    setup.sync("INBOX").await;
    assert_eq!(setup.subjects("INBOX").await, ["Mail 1", "Mail 2"]);
    assert_eq!(setup.sync("INBOX").await, NOTHING);

    setup
        .elsewhere(&["SELECT INBOX", "STORE 1:2 +FLAGS (\\Deleted)"])
        .await;
    assert_eq!(setup.sync("INBOX").await.removed, 2);
    setup.elsewhere(&["SELECT INBOX", "EXPUNGE"]).await;
    assert_eq!(setup.sync("INBOX").await, NOTHING);
}

/// Eine Liste, die sich nicht lesen lässt, heißt nicht, dass es nichts mehr gibt.
#[tokio::test]
async fn an_unreadable_list_removes_nothing() {
    let Some(mut setup) = Setup::new("").await else {
        return;
    };
    for n in 1..=3 {
        setup.server.deliver("", &mail(n, &[]));
    }
    setup.folders().await;
    setup.sync("INBOX").await;
    let folders = setup.folder_list().await;
    setup
        .elsewhere(&["SELECT INBOX", "STORE 1 +FLAGS (\\Deleted)", "EXPUNGE"])
        .await;
    setup
        .with(Quirks {
            change: |line| match line.starts_with("* SEARCH") || line.ends_with(" INBOX") {
                true => Some(format!("{line} (")),
                false => Some(line),
            },
            ..Quirks::default()
        })
        .await;
    for result in [
        setup.try_sync("INBOX").await,
        sync::sync_mail_folders(&setup.db, &setup.mailbox, ACCOUNT).await,
    ] {
        let error = result.unwrap_err();
        assert!(
            matches!(
                error,
                SyncError::Provider(ProviderError::InvalidResponse(_))
            ),
            "{error:?}"
        );
    }
    assert_eq!(setup.mails("INBOX").await.len(), 3);
    assert_eq!(setup.folder_list().await, folders);
}

/// Mancher Server scheitert am Aufbau einer Mail; Daylane liest sie dann selbst.
#[tokio::test]
async fn reads_mails_whose_structure_the_server_refuses() {
    let Some(mut setup) = Setup::new("").await else {
        return;
    };
    setup.server.deliver("", &mail(1, &[]));
    setup.server.deliver(
        "",
        "Subject: Anlage\nContent-Type: multipart/mixed; boundary=b\n\n--b\n\
         Content-Type: text/plain\n\nHallo\n--b\n\
         Content-Type: application/pdf; name=Plan.pdf\n\nPDF\n--b--\n",
    );
    setup
        .with(Quirks {
            answer: |command| {
                let refused = command.contains("BODYSTRUCTURE");
                refused.then_some("NO [SERVERBUG] Internal error occurred")
            },
            ..Quirks::default()
        })
        .await;
    setup.folders().await;
    setup.sync("INBOX").await;
    let mails = setup.mails("INBOX").await;
    assert_eq!(mails["Mail 1"].has_attachments, Some(false));
    assert_eq!(mails["Anlage"].has_attachments, Some(true));
    assert_eq!(setup.sync("INBOX").await, NOTHING);
    let id = &mails["Anlage"].id;
    let body = setup.mailbox.message_body(id).await.unwrap().unwrap();
    assert_eq!(body.content, "Hallo");
    let attachments = setup.mailbox.list_attachments(id).await.unwrap().unwrap();
    assert_eq!(attachments[0].name, "Plan.pdf");
    let content = setup
        .mailbox
        .attachment_content(id, &attachments[0].id)
        .await;
    assert_eq!(content.unwrap(), Some(b"PDF".to_vec()));
}

/// Ist der Server gerade für nichts zu haben, bleibt alles, wie es ist.
#[tokio::test]
async fn an_overloaded_server_is_asked_again_later() {
    let Some(mut setup) = Setup::new("").await else {
        return;
    };
    setup.server.deliver("", &mail(1, &[]));
    setup.folders().await;
    setup
        .with(Quirks {
            answer: |command| {
                let refused = command.contains("FETCH");
                refused.then_some("NO [UNAVAILABLE] Try again later")
            },
            ..Quirks::default()
        })
        .await;
    let error = setup.try_sync("INBOX").await.unwrap_err();
    assert!(
        matches!(error, SyncError::Provider(ProviderError::Unavailable(_))),
        "{error:?}"
    );
    setup.with(Quirks::default()).await;
    setup.sync("INBOX").await;
    assert_eq!(setup.subjects("INBOX").await, ["Mail 1"]);
}

// ---------- Verbindung ----------

#[tokio::test]
async fn reconnects_when_the_server_hung_up() {
    let Some(setup) = Setup::new("").await else {
        return;
    };
    setup.server.deliver("", &mail(1, &[]));
    setup.folders().await;
    setup.server.hang_up();
    assert_eq!(setup.sync("INBOX").await.upserted, 1);
}

#[tokio::test]
async fn an_abandoned_request_does_not_confuse_the_next() {
    let Some(mut setup) = Setup::new("").await else {
        return;
    };
    setup.server.deliver("", &mail(1, &[]));
    setup.folders().await;
    setup
        .with(Quirks {
            delay: Duration::from_millis(50),
            ..Quirks::default()
        })
        .await;
    setup.mailbox.check_access().await.unwrap();
    let folders = setup.mailbox.mail_folders_delta(None);
    let result = tokio::time::timeout(Duration::from_millis(20), folders).await;
    assert!(result.is_err());
    assert_eq!(setup.sync("INBOX").await.upserted, 1);
}

#[tokio::test]
async fn a_refused_password_is_tried_only_once() {
    let Some(mut setup) = Setup::new("").await else {
        return;
    };
    let access = Access {
        connector: Connector::trusting(setup.server.roots()).unwrap(),
        server: Server::new("localhost", setup.server.port).unwrap(),
        user: USER.to_owned(),
        account_id: ACCOUNT.to_owned(),
        secrets: secrets("falsch"),
        outgoing: None,
    };
    let mailbox = ImapMailbox::new(setup.db.clone(), access);
    let error = mailbox.check_access().await.unwrap_err();
    assert!(
        matches!(error, ProviderError::Auth(AuthError::ReauthRequired)),
        "{error:?}"
    );
    // Ein zweiter Versuch fände niemanden mehr.
    setup.server.stop();
    let error = mailbox.check_access().await.unwrap_err();
    assert!(
        matches!(error, ProviderError::Auth(AuthError::ReauthRequired)),
        "{error:?}"
    );
    let error = setup.mailbox.check_access().await.unwrap_err();
    assert!(matches!(error, ProviderError::Network(_)), "{error:?}");
}

/// Sonst fragte Daylane nach einem neuen Passwort, obwohl das alte stimmt.
#[tokio::test]
async fn a_server_that_is_too_busy_to_sign_in_does_not_doubt_the_password() {
    let answers: [fn(&str) -> Option<&'static str>; 3] = [
        |command| {
            let signs_in = command.starts_with("AUTHENTICATE");
            signs_in.then_some("NO [ALERT] Too many simultaneous connections. (Failure)")
        },
        |command| {
            let signs_in = command.starts_with("AUTHENTICATE");
            signs_in.then_some("NO [OVERQUOTA] Account exceeded command or bandwidth limits.")
        },
        |command| {
            let signs_in = command.starts_with("AUTHENTICATE");
            signs_in.then_some("NO [LIMIT] Later")
        },
    ];
    let Some(mut setup) = Setup::new("").await else {
        return;
    };
    for answer in answers {
        let quirks = Quirks {
            answer,
            ..Quirks::default()
        };
        let proxy = setup.with(quirks).await;
        for _ in 0..2 {
            let error = setup.mailbox.check_access().await.unwrap_err();
            assert!(matches!(error, ProviderError::Unavailable(_)), "{error:?}");
        }
        // Anders als bei einem falschen Passwort versucht es Daylane gleich wieder.
        let commands = proxy.commands();
        let tries = commands.iter().filter(|c| c.starts_with("AUTHENTICATE"));
        assert_eq!(tries.count(), 2);
    }
}
