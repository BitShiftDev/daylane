//! Eigene Änderungen gegen einen echten Server: Sie laufen wie in der App durch die Outbox
//! bzw. durch `folder_ops`, und danach zählt, was auf dem Server steht.

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Duration;

use super::mailbox_tests::{ACCOUNT, NOTHING, PLAIN, Setup, mail, mailbox};
use super::test_proxy::Quirks;
use super::test_server::USER;
use super::{Command, ImapMailbox, proto};
use crate::db;
use crate::graph::scripted::ScriptedProvider;
use crate::model::{MailAction, Message};
use crate::provider::{MailProvider, Provider, ProviderError};
use crate::rules::{Condition, Definition, RuleAction, TextMatch};
use crate::sync::folder_ops::{self, FolderError};
use crate::sync::mail_ops::queue_action;
use crate::sync::{self, PendingReport};

/// Ein Server, der verschieben kann, die neue Nummer aber verschweigt.
const WITHOUT_NUMBERS: &str = "imap_capability = IMAP4rev1 SASL-IR LITERAL+ MOVE\n";
/// Alle Ordner liegen unter dem Posteingang.
const BELOW_INBOX: &str = "namespace inbox {\n  prefix = INBOX.\n  separator = .\n}\n";

/// Nur Mail, wie es ein IMAP-Konto in der App sein wird.
impl Provider for ImapMailbox {
    type Calendar = ScriptedProvider;
    type Contacts = ScriptedProvider;

    fn calendar(&self) -> Option<&ScriptedProvider> {
        None
    }

    fn contacts(&self) -> Option<&ScriptedProvider> {
        None
    }
}

fn next_id() -> String {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    format!("op-{}", NEXT.fetch_add(1, Ordering::Relaxed))
}

/// Lässt `COPYUID` weg.
fn without_numbers(line: String) -> Option<String> {
    Some(match line.split_once(" [COPYUID ") {
        Some((start, _)) => format!("{start} Erledigt."),
        None => line,
    })
}

impl Setup {
    /// Posteingang mit den Mails 1 bis `count`, dazu die Ordner `Projekte` und `Archive`.
    async fn with_mails(settings: &str, count: u32) -> Option<Self> {
        let setup = Self::new(settings).await?;
        for n in 1..=count {
            setup.server.deliver("", &mail(n, &[]));
        }
        setup
            .elsewhere(&["CREATE Projekte", "CREATE Archive"])
            .await;
        setup.folders().await;
        setup.sync("INBOX").await;
        Some(setup)
    }

    async fn message(&self, folder: &str, n: u32) -> Message {
        self.mails(folder).await[&format!("Mail {n}")].clone()
    }

    async fn queue(&self, mails: &[Message], action: MailAction) {
        let count = queue_action(&self.db, ACCOUNT, mails, &action, next_id).await;
        assert_eq!(count.unwrap(), mails.len());
    }

    async fn process(&self) -> PendingReport {
        sync::process_pending_ops(&self.db, &self.mailbox, ACCOUNT)
            .await
            .unwrap()
    }

    async fn act(&self, mails: &[Message], action: MailAction) {
        self.queue(mails, action).await;
        let report = self.process().await;
        assert_eq!((report.done, report.failed), (mails.len(), 0), "{report:?}");
    }

    async fn move_to(&self, message: &Message, folder: &str) {
        let folder_id = self.folder_id(folder).await;
        self.act(
            std::slice::from_ref(message),
            MailAction::Move { folder_id },
        )
        .await;
    }

    /// Die Nummern der Mails, auf die `criteria` zutrifft, wie ein anderes Programm sie sieht.
    pub(super) async fn on_server(&self, folder: &str, criteria: &str) -> Vec<u32> {
        let mut other = self.other().await;
        let open = Command::new("EXAMINE").string(folder);
        other.command(open).await.unwrap();
        let search = Command::new("SEARCH").raw(criteria);
        let reply = other.command(search).await.unwrap();
        let found = reply
            .responses
            .iter()
            .filter_map(|response| match response {
                proto::Response::MailboxData(proto::MailboxDatum::Search(found)) => {
                    Some(found.clone())
                }
                _ => None,
            });
        found.flatten().collect()
    }

    /// Wie viele Mails es im Ordner auf dem Server gibt; vorgemerkte zählen nicht.
    async fn count(&self, folder: &str) -> usize {
        self.on_server(folder, "UNDELETED").await.len()
    }

    async fn role(&self, role: &str) -> String {
        let id = db::well_known_folder(&self.db, ACCOUNT, role).await;
        id.unwrap().unwrap()
    }
}

// ---------- Markierungen ----------

#[tokio::test]
async fn flags_reach_the_server() {
    for settings in ["", PLAIN] {
        let Some(setup) = Setup::with_mails(settings, 3).await else {
            return;
        };
        let mails: Vec<Message> = setup.mails("INBOX").await.into_values().collect();
        setup.act(&mails[..2], MailAction::MarkRead).await;
        setup.act(&mails[1..], MailAction::Flag).await;
        assert_eq!(setup.on_server("INBOX", "SEEN").await, [1, 2]);
        assert_eq!(setup.on_server("INBOX", "FLAGGED").await, [2, 3]);

        let mails: Vec<Message> = setup.mails("INBOX").await.into_values().collect();
        setup.act(&mails[..1], MailAction::MarkUnread).await;
        setup.act(&mails[1..2], MailAction::Unflag).await;
        assert_eq!(setup.on_server("INBOX", "SEEN").await, [2]);
        assert_eq!(setup.on_server("INBOX", "FLAGGED").await, [3]);

        // Der Abgleich hat dem nichts hinzuzufügen.
        let before = setup.mails("INBOX").await;
        assert_eq!(before["Mail 2"].is_read, Some(true));
        assert_eq!(before["Mail 3"].flag_status.as_deref(), Some("flagged"));
        assert_eq!(setup.sync("INBOX").await, NOTHING);
        assert_eq!(setup.mails("INBOX").await, before);
    }
}

/// Mancher Server antwortet auf `STORE` nicht mit den neuen Markierungen.
#[tokio::test]
async fn flags_work_without_an_answer_and_on_vanished_mails() {
    let Some(mut setup) = Setup::with_mails(PLAIN, 2).await else {
        return;
    };
    static SILENT: AtomicBool = AtomicBool::new(true);
    let proxy = setup
        .with(Quirks {
            change: |line| {
                // Nur die Antwort auf `STORE` fehlt, nicht die auf die Nachfrage.
                let is_flags = line.contains("FETCH (UID") || line.contains("FLAGS (");
                let drop =
                    is_flags && line.contains(" FETCH ") && SILENT.swap(false, Ordering::Relaxed);
                (!drop).then_some(line)
            },
            ..Quirks::default()
        })
        .await;
    setup
        .elsewhere(&["SELECT INBOX", "STORE 2 +FLAGS (\\Deleted)", "EXPUNGE"])
        .await;
    let mails: Vec<Message> = setup.mails("INBOX").await.into_values().collect();
    setup.act(&mails, MailAction::MarkRead).await;
    let commands = proxy.commands();
    assert!(
        commands.iter().any(|c| c == "UID FETCH 1 (UID FLAGS)"),
        "{commands:?}"
    );
    assert_eq!(setup.on_server("INBOX", "SEEN").await, [1]);
    // Die andere gibt es nicht mehr, also auch lokal nicht.
    assert_eq!(setup.subjects("INBOX").await, ["Mail 1"]);
}

#[tokio::test]
async fn a_read_only_folder_refuses_changes() {
    let Some(mut setup) = Setup::with_mails("", 1).await else {
        return;
    };
    setup
        .with(Quirks {
            change: |line| Some(line.replace("[READ-WRITE]", "[READ-ONLY]")),
            ..Quirks::default()
        })
        .await;
    let mail = setup.message("INBOX", 1).await;
    setup
        .queue(std::slice::from_ref(&mail), MailAction::MarkRead)
        .await;
    assert_eq!(setup.process().await.failed, 1);
    let ops = db::list_pending_ops(&setup.db, ACCOUNT).await.unwrap();
    assert!(
        sync::mail_ops::discard(&setup.db, &setup.mailbox, ACCOUNT, &ops[0].id)
            .await
            .unwrap()
    );
    assert_eq!(setup.message("INBOX", 1).await.is_read, Some(false));
}

// ---------- Verschieben ----------

/// Was an der ID einer Mail hängt, übersteht Verschieben und „Rückgängig“, gleich was der
/// Server dafür anbietet.
#[tokio::test]
async fn moving_and_undoing_keep_id_text_and_plan() {
    for (settings, hides_numbers) in [
        ("", false),
        (PLAIN, false),
        (PLAIN, true),
        (WITHOUT_NUMBERS, true),
    ] {
        let Some(mut setup) = Setup::with_mails(settings, 3).await else {
            return;
        };
        if hides_numbers {
            setup
                .with(Quirks {
                    change: without_numbers,
                    ..Quirks::default()
                })
                .await;
        }
        // Schon abgeglichen oder nicht, macht keinen Unterschied.
        setup.server.deliver("Projekte", &mail(8, &[]));
        setup.sync("Projekte").await;
        let mail = setup.message("INBOX", 2).await;
        sync::message_body(&setup.db, &setup.mailbox, ACCOUNT, &mail.id)
            .await
            .unwrap()
            .unwrap();
        let mut conn = setup.db.acquire().await.unwrap();
        db::set_mail_plan(&mut conn, ACCOUNT, &mail.id, "2026-12-28T09:00:00Z", false)
            .await
            .unwrap();
        drop(conn);

        for (from, to) in [
            ("INBOX", "Projekte"),
            ("Projekte", "INBOX"),
            ("INBOX", "Sent"),
        ] {
            // „Rückgängig“ legt die Mail mit ihrer ID von vorher zurück.
            let current = db::get_message(&setup.db, ACCOUNT, &mail.id)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(current.folder_id, setup.folder_id(from).await);
            setup.move_to(&current, to).await;
            let moved = db::get_message(&setup.db, ACCOUNT, &mail.id)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(moved.folder_id, setup.folder_id(to).await);
            assert_eq!(moved.body_preview.as_deref(), Some("Text 2"));
            for folder in ["INBOX", "Projekte", "Sent"] {
                let is_here = folder == to;
                let expected = match folder {
                    "INBOX" => 2,
                    "Projekte" => 1,
                    _ => 0,
                } + usize::from(is_here);
                assert_eq!(
                    setup.count(folder).await,
                    expected,
                    "{folder} nach {to}, {settings}"
                );
                setup.sync(folder).await;
                let mails = setup.mails(folder).await;
                assert_eq!(mails.len(), expected, "{folder} nach {to}, {settings}");
                assert_eq!(
                    mails.get("Mail 2").map(|m| &m.id),
                    is_here.then_some(&mail.id)
                );
                assert_eq!(
                    setup.sync(folder).await,
                    NOTHING,
                    "{folder} nach {to}, {settings}"
                );
            }
        }
        // Auch die Mail selbst ist noch zu erreichen.
        let body = db::message_body(&setup.db, ACCOUNT, &mail.id)
            .await
            .unwrap();
        assert_eq!(body.unwrap().content, "Text 2\r\n");
        let remote = setup.mailbox.message_body(&mail.id).await.unwrap();
        assert_eq!(remote.unwrap().content, "Text 2\r\n");
    }
}

#[tokio::test]
async fn archiving_and_deleting_use_the_standard_folders() {
    let Some(setup) = Setup::with_mails("", 2).await else {
        return;
    };
    let archived = setup.message("INBOX", 1).await;
    let deleted = setup.message("INBOX", 2).await;
    setup.act(&[archived], MailAction::Archive).await;
    setup.act(&[deleted], MailAction::Delete).await;
    assert_eq!(setup.count("INBOX").await, 0);
    assert_eq!(setup.count("Archive").await, 1);
    assert_eq!(setup.count("Trash").await, 1);
}

/// „Erledigt“ bei einer eingeplanten Mail, die schon im Archiv liegt: Die Markierung geht auch
/// auf dem Server weg, und die Mail bleibt liegen.
#[tokio::test]
async fn done_unflags_planned_mail_that_is_already_archived() {
    let Some(setup) = Setup::with_mails("", 1).await else {
        return;
    };
    let mail = setup.message("INBOX", 1).await;
    setup.act(&[mail], MailAction::Archive).await;
    let archived = setup.message("Archive", 1).await;
    setup.act(&[archived], MailAction::Flag).await;
    let archived = setup.message("Archive", 1).await;
    let mut conn = setup.db.acquire().await.unwrap();
    db::set_mail_plan(
        &mut conn,
        ACCOUNT,
        &archived.id,
        "2026-12-28T09:00:00Z",
        true,
    )
    .await
    .unwrap();
    drop(conn);
    assert_eq!(setup.on_server("Archive", "FLAGGED").await, [1]);

    setup.act(&[archived], MailAction::Archive).await;
    assert!(setup.on_server("Archive", "FLAGGED").await.is_empty());
    assert_eq!(setup.count("Archive").await, 1);
    let planned = db::planned_messages(&setup.db, ACCOUNT).await.unwrap();
    assert!(planned.is_empty());
}

/// Der Server hat verschoben, aber seine Antwort kam nie an: Der zweite Versuch findet die
/// Mail nicht mehr, wo sie war.
#[tokio::test]
async fn a_move_the_answer_to_which_got_lost_still_keeps_the_id() {
    let Some(setup) = Setup::with_mails("", 2).await else {
        return;
    };
    let mail = setup.message("INBOX", 1).await;
    setup
        .elsewhere(&["SELECT INBOX", "UID MOVE 1 Projekte"])
        .await;
    setup.move_to(&mail, "Projekte").await;
    assert_eq!(setup.message("Projekte", 1).await.id, mail.id);
    assert_eq!(setup.sync("Projekte").await.removed, 0);
    assert_eq!(setup.message("Projekte", 1).await.id, mail.id);
    assert_eq!(setup.count("Projekte").await, 1);
}

/// Ohne MOVE besteht das Verschieben aus zwei Schritten. Scheitert der zweite, entsteht beim
/// nächsten Versuch keine weitere Kopie.
#[tokio::test]
async fn an_interrupted_copy_is_not_made_twice() {
    let Some(mut setup) = Setup::with_mails(PLAIN, 2).await else {
        return;
    };
    static BUSY: AtomicBool = AtomicBool::new(true);
    let proxy = setup
        .with(Quirks {
            answer: |command| {
                let refused = command.contains("STORE") && BUSY.load(Ordering::Relaxed);
                refused.then_some("NO [UNAVAILABLE] Später")
            },
            ..Quirks::default()
        })
        .await;
    let mail = setup.message("INBOX", 1).await;
    let folder = setup.folder_id("Projekte").await;
    let error = setup.mailbox.move_message(&mail.id, &folder).await;
    assert!(
        matches!(error, Err(ProviderError::Unavailable(_))),
        "{error:?}"
    );
    assert_eq!(setup.count("Projekte").await, 1);

    BUSY.store(false, Ordering::Relaxed);
    let moved = setup.mailbox.move_message(&mail.id, &folder).await.unwrap();
    assert_eq!(moved.unwrap().id, mail.id);
    assert_eq!(
        (setup.count("INBOX").await, setup.count("Projekte").await),
        (1, 1)
    );
    let copies = proxy.commands();
    assert_eq!(
        copies.iter().filter(|c| c.starts_with("UID COPY")).count(),
        1
    );
}

#[tokio::test]
async fn a_missing_target_leaves_the_mail_where_it_is() {
    let Some(setup) = Setup::with_mails("", 1).await else {
        return;
    };
    setup.elsewhere(&["DELETE Projekte"]).await;
    let mail = setup.message("INBOX", 1).await;
    let folder_id = setup.folder_id("Projekte").await;
    setup.queue(&[mail], MailAction::Move { folder_id }).await;
    let report = setup.process().await;
    assert_eq!((report.done, report.failed), (0, 1));
    assert_eq!(setup.count("INBOX").await, 1);
}

/// Bis der nächste Abgleich den neuen Namen kennt, wartet die Änderung.
#[tokio::test]
async fn a_change_in_a_folder_renamed_elsewhere_waits() {
    let Some(setup) = Setup::with_mails("", 1).await else {
        return;
    };
    let mail = setup.message("INBOX", 1).await;
    setup.move_to(&mail, "Projekte").await;
    setup.sync("Projekte").await;
    setup.elsewhere(&["RENAME Projekte Vorhaben"]).await;
    let mail = setup.message("Projekte", 1).await;
    setup.queue(&[mail], MailAction::MarkRead).await;
    assert_eq!(setup.process().await.deferred, 1);

    setup.folders().await;
    let op = db::list_pending_ops(&setup.db, ACCOUNT)
        .await
        .unwrap()
        .remove(0);
    db::requeue_op(&setup.db, ACCOUNT, &op.id).await.unwrap();
    assert_eq!(setup.process().await.done, 1);
    assert_eq!(setup.on_server("Vorhaben", "SEEN").await, [1]);
}

/// Eine Mail ohne Nummer, die der Abgleich im Ordner nicht findet, gibt es nicht mehr.
#[tokio::test]
async fn a_moved_mail_that_vanished_does_not_stay_forever() {
    let Some(setup) = Setup::with_mails("", 1).await else {
        return;
    };
    let mail = setup.message("INBOX", 1).await;
    setup.sync("Projekte").await;
    setup.move_to(&mail, "Projekte").await;
    let folder = setup.folder_id("Projekte").await;
    db::place_imap_message(&setup.db, ACCOUNT, &mail.id, &folder, None, None)
        .await
        .unwrap();
    setup
        .elsewhere(&["SELECT Projekte", "STORE 1 +FLAGS (\\Deleted)", "EXPUNGE"])
        .await;
    assert_eq!(setup.sync("Projekte").await.removed, 1);
    assert_eq!(setup.sync("Projekte").await, NOTHING);
    assert!(setup.mails("Projekte").await.is_empty());
}

// ---------- Endgültig löschen ----------

#[tokio::test]
async fn deleting_forever_removes_only_the_named_mail() {
    for (settings, left) in [("", 2), (PLAIN, 3)] {
        let Some(setup) = Setup::with_mails(settings, 0).await else {
            return;
        };
        for n in 1..=3 {
            setup.server.deliver("Trash", &mail(n, &[]));
        }
        setup.sync("Trash").await;
        // Hier will ein anderes Programm noch aufräumen.
        setup
            .elsewhere(&["SELECT Trash", "STORE 3 +FLAGS (\\Deleted)"])
            .await;
        let mail = setup.message("Trash", 1).await;
        setup
            .act(std::slice::from_ref(&mail), MailAction::Delete)
            .await;

        assert_eq!(setup.count("Trash").await, 1);
        // Ohne UIDPLUS bleibt sie vorgemerkt liegen.
        assert_eq!(
            setup.on_server("Trash", "ALL").await.len(),
            left,
            "{settings}"
        );
        let location = db::imap_location(&setup.db, ACCOUNT, &mail.id)
            .await
            .unwrap();
        assert_eq!(location, None);
        setup.sync("Trash").await;
        assert_eq!(setup.subjects("Trash").await, ["Mail 2"]);
        assert_eq!(setup.sync("Trash").await, NOTHING);
        // Zweimal ist kein Fehler.
        setup.mailbox.delete_message(&mail.id).await.unwrap();
    }
}

// ---------- Ordner ----------

impl Setup {
    async fn create(&self, parent: Option<&str>, name: &str) -> Result<String, FolderError> {
        folder_ops::create(&self.db, &self.mailbox, ACCOUNT, parent, name)
            .await
            .map(|folder| folder.id)
    }

    async fn rename(&self, id: &str, name: &str) -> Result<(), FolderError> {
        folder_ops::rename(&self.db, &self.mailbox, ACCOUNT, id, name).await
    }

    /// Namen aller Ordner auf dem Server.
    async fn names(&self) -> BTreeSet<String> {
        let mut other = self.other().await;
        let list = Command::new("LIST").string("").string("*");
        let reply = other.command(list).await.unwrap();
        let names = reply
            .responses
            .iter()
            .filter_map(|response| match response {
                proto::Response::MailboxData(proto::MailboxDatum::List(entry)) => {
                    Some(entry.name.to_string())
                }
                _ => None,
            });
        names.collect()
    }

    /// Alle Ordner, wie die Oberfläche sie kennt: ID, Elternordner, Name.
    async fn shown(&self) -> BTreeSet<(String, String, String)> {
        let folders = db::list_folders(&self.db, ACCOUNT).await.unwrap();
        folders
            .into_iter()
            .map(|f| {
                let parent = f.parent_id.unwrap_or_default();
                (f.id, parent, f.display_name.unwrap_or_default())
            })
            .collect()
    }

    /// Der nächste Abgleich sieht die Ordner genauso.
    async fn assert_folders_are_settled(&self) {
        let before = self.shown().await;
        self.folders().await;
        assert_eq!(self.shown().await, before);
        assert_eq!(self.folders().await, NOTHING);
    }
}

#[tokio::test]
async fn folders_are_created_renamed_trashed_and_restored() {
    for (settings, prefix) in [("", ""), (PLAIN, ""), (BELOW_INBOX, "INBOX.")] {
        let Some(setup) = Setup::new(settings).await else {
            return;
        };
        let server_name = |name: &str| format!("{prefix}{name}");
        setup.folders().await;
        let garden = setup.create(None, "Gärten & Höfe").await.unwrap();
        let below = setup.create(Some(&garden), "2026").await.unwrap();
        assert!(
            setup
                .names()
                .await
                .contains(&server_name("G&AOQ-rten &- H&APY-fe.2026"))
        );
        setup.assert_folders_are_settled().await;

        setup.server.deliver(
            &server_name("G&AOQ-rten &- H&APY-fe.2026").replace("INBOX.", ""),
            &mail(1, &[]),
        );
        setup
            .sync(&server_name("G&AOQ-rten &- H&APY-fe.2026"))
            .await;

        // Die Mails darunter kommen mit und behalten alles.
        setup.rename(&garden, "Garten").await.unwrap();
        let names = setup.names().await;
        assert!(names.contains(&server_name("Garten.2026")), "{names:?}");
        assert_eq!(setup.folder_id(&server_name("Garten.2026")).await, below);
        setup.assert_folders_are_settled().await;
        assert_eq!(setup.sync(&server_name("Garten.2026")).await, NOTHING);

        let trashed = folder_ops::trash(&setup.db, &setup.mailbox, ACCOUNT, &garden)
            .await
            .unwrap();
        assert!(
            setup
                .names()
                .await
                .contains(&server_name("Trash.Garten.2026"))
        );
        setup.assert_folders_are_settled().await;

        // Der zweite mit demselben Namen bekommt im Papierkorb eine Zahl.
        let second = setup.create(None, "Garten").await.unwrap();
        folder_ops::trash(&setup.db, &setup.mailbox, ACCOUNT, &second)
            .await
            .unwrap();
        assert!(
            setup
                .names()
                .await
                .contains(&server_name("Trash.Garten (2)"))
        );

        folder_ops::restore(
            &setup.db,
            &setup.mailbox,
            ACCOUNT,
            &garden,
            trashed.parent_id.as_deref(),
            &trashed.name,
        )
        .await
        .unwrap();
        assert!(setup.names().await.contains(&server_name("Garten.2026")));
        setup.assert_folders_are_settled().await;
        assert_eq!(setup.sync(&server_name("Garten.2026")).await, NOTHING);

        folder_ops::trash(&setup.db, &setup.mailbox, ACCOUNT, &garden)
            .await
            .unwrap();
        folder_ops::delete_forever(&setup.db, &setup.mailbox, ACCOUNT, &garden)
            .await
            .unwrap();
        let names = setup.names().await;
        assert!(!names.iter().any(|n| n.contains("2026")), "{names:?}");
        setup.assert_folders_are_settled().await;
        // Fehlt er schon, ist das kein Fehler.
        setup.mailbox.delete_mail_folder(&garden).await.unwrap();
    }
}

#[tokio::test]
async fn impossible_folder_names_are_refused() {
    let Some(setup) = Setup::new("").await else {
        return;
    };
    setup.folders().await;
    let folder = setup.create(None, "Projekte").await.unwrap();
    // Der Punkt trennt auf diesem Server die Ebenen.
    let error = setup.create(None, "2026.12").await.unwrap_err();
    assert!(
        matches!(error, FolderError::Provider(ProviderError::Rejected(_))),
        "{error:?}"
    );
    // Den kennt nur der Server.
    setup
        .elsewhere(&["CREATE Neu", "CREATE Projekte.Alt"])
        .await;
    for result in [
        setup.create(None, "Neu").await.map(|_| ()),
        setup.rename(&folder, "Neu").await,
    ] {
        assert!(matches!(result, Err(FolderError::Invalid(_))), "{result:?}");
    }
    setup
        .elsewhere(&["DELETE Projekte.Alt", "DELETE Projekte"])
        .await;
    let error = setup.rename(&folder, "Vorhaben").await.unwrap_err();
    assert!(matches!(error, FolderError::Missing), "{error:?}");
    let error = setup.create(Some(&folder), "Garten").await.unwrap_err();
    assert!(matches!(error, FolderError::Missing), "{error:?}");
}

/// Der Name gehörte lokal noch einem Ordner, den ein anderes Programm gelöscht hat.
#[tokio::test]
async fn a_name_can_pass_to_another_folder() {
    let Some(setup) = Setup::new("").await else {
        return;
    };
    setup.elsewhere(&["CREATE Alt", "CREATE Neu"]).await;
    setup.folders().await;
    let (old, renamed) = (setup.folder_id("Alt").await, setup.folder_id("Neu").await);
    setup.elsewhere(&["DELETE Alt"]).await;
    setup
        .mailbox
        .rename_mail_folder(&renamed, "Alt")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(setup.folder_id("Alt").await, renamed);
    assert_eq!(setup.folders().await.removed, 1);
    assert!(!setup.shown().await.iter().any(|(id, ..)| *id == old));
    assert_eq!(setup.folders().await, NOTHING);
}

#[tokio::test]
async fn a_mail_moved_into_a_folder_that_is_still_loading_stays_there() {
    let Some(mut setup) = Setup::with_mails("", 1).await else {
        return;
    };
    // Mehr als eine Seite.
    setup
        .server
        .fill("Projekte", (100..400).map(|n| mail(n, &[])));
    let message = setup.message("INBOX", 1).await;
    sync::message_body(&setup.db, &setup.mailbox, ACCOUNT, &message.id)
        .await
        .unwrap();
    let quirks = Quirks {
        delay: Duration::from_millis(100),
        ..Quirks::default()
    };
    setup.with(quirks).await;

    let moving = async {
        while setup.subjects("Projekte").await.is_empty() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert!(setup.subjects("Projekte").await.len() < 300);
        setup.move_to(&message, "Projekte").await;
    };
    let (report, ()) = tokio::join!(setup.sync("Projekte"), moving);
    assert!(report.full);
    for _ in 0..2 {
        let mails = setup.mails("Projekte").await;
        assert_eq!(mails.len(), 301);
        assert_eq!(mails["Mail 1"].id, message.id);
        let body = db::message_body(&setup.db, ACCOUNT, &message.id).await;
        assert!(body.unwrap().is_some());
        setup.sync("Projekte").await;
    }

    // Verschwindet sie danach wieder, merkt es der nächste Abgleich.
    let gone = ["SELECT Projekte", "STORE 301 +FLAGS (\\Deleted)", "EXPUNGE"];
    setup.elsewhere(&gone).await;
    assert_eq!(setup.sync("Projekte").await.removed, 1);
    assert_eq!(setup.subjects("Projekte").await.len(), 300);
}

/// „System Error“ schreibt Gmail auch, wenn es einen Moment später wieder geht.
#[tokio::test]
async fn a_refusal_without_a_reason_is_tried_again() {
    let Some(mut setup) = Setup::with_mails("", 1).await else {
        return;
    };
    let port = setup.server.port;
    let quirks = Quirks {
        answer: |command| {
            let changes = command.starts_with("UID STORE");
            changes.then_some("NO System Error (Failure)")
        },
        ..Quirks::default()
    };
    setup.with(quirks).await;
    let message = setup.message("INBOX", 1).await;
    setup.queue(&[message], MailAction::MarkRead).await;
    let report = setup.process().await;
    assert_eq!((report.deferred, report.failed), (1, 0));

    setup.mailbox = mailbox(&setup.server, port, &setup.db);
    let waiting = db::list_pending_ops(&setup.db, ACCOUNT).await.unwrap();
    db::requeue_op(&setup.db, ACCOUNT, &waiting[0].id)
        .await
        .unwrap();
    assert_eq!(setup.process().await.done, 1);
    assert_eq!(setup.on_server("INBOX", "SEEN").await, [1]);
}

// ---------- Suche ----------

impl Setup {
    async fn search(&self, query: &str) -> Vec<String> {
        let found = self.mailbox.search_messages(query).await.unwrap().messages;
        let stored = db::store_found_messages(&self.db, ACCOUNT, &found)
            .await
            .unwrap();
        assert_eq!(stored.len(), found.len());
        let mut subjects: Vec<String> = stored.into_iter().filter_map(|m| m.subject).collect();
        subjects.sort();
        subjects
    }
}

#[tokio::test]
async fn searches_all_folders_for_every_word() {
    let Some(mut setup) = Setup::with_mails("", 2).await else {
        return;
    };
    let letter = |n: u32, subject: &str, text: &str| {
        format!(
            "Received: from mail.suchwort.example\nFrom: Carla <carla@example.org>\n\
             To: anna@example.org\nSubject: {subject}\nMessage-ID: <s{n}@example.org>\n\
             Content-Type: text/plain; charset=utf-8\n\n{text}\n"
        )
    };
    setup
        .server
        .deliver("", &letter(1, "Angebot", "Die Möbel kommen am Montag"));
    setup.server.deliver(
        "Projekte",
        &letter(2, "=?utf-8?q?M=C3=B6bel?=", "Neues Angebot"),
    );
    setup
        .server
        .deliver("Projekte", &letter(3, "Rechnung", "Ohne Belang"));
    let proxy = setup.with(Quirks::default()).await;

    assert_eq!(setup.search("angebot").await, ["Angebot", "Möbel"]);
    assert_eq!(
        setup.search("möbel \"Angebot\"").await,
        ["Angebot", "Möbel"]
    );
    assert_eq!(setup.search("angebot montag").await, ["Angebot"]);
    assert_eq!(
        setup.search("carla").await,
        ["Angebot", "Möbel", "Rechnung"]
    );
    // Nur Kopfzeilen, die niemand sieht.
    assert_eq!(setup.search("suchwort").await, [""; 0]);
    assert_eq!(setup.search("\"").await, [""; 0]);

    // Beim zweiten Mal kommt nichts mehr vom Server als die Nummern.
    proxy.commands();
    setup.search("carla").await;
    let commands = proxy.commands();
    assert!(
        !commands.iter().any(|c| c.contains("FETCH")),
        "{commands:?}"
    );

    // Der Abgleich danach erkennt die Treffer wieder.
    let ids = setup.mails("Projekte").await;
    assert_eq!(ids["Möbel"].body_preview.as_deref(), Some("Neues Angebot"));
    setup.sync("Projekte").await;
    assert_eq!(setup.mails("Projekte").await, ids);

    // Gelöschtes fehlt, auch wenn es auf dem Server noch liegt.
    setup
        .elsewhere(&["SELECT Projekte", "STORE 1 +FLAGS (\\Deleted)"])
        .await;
    assert_eq!(setup.search("angebot").await, ["Angebot"]);
}

/// „Alle Nachrichten“ zeigt nur, was sonst nirgends liegt.
#[tokio::test]
async fn search_finds_archived_mails_once() {
    let all = "namespace inbox {\n  mailbox Alles {\n    special_use = \\All\n    auto = create\n  }\n}\n\
               imap_capability = +X-GM-EXT-1\n";
    let Some(setup) = Setup::new(all).await else {
        return;
    };
    setup.server.deliver("", &mail(1, &[]));
    setup.server.deliver("Alles", &mail(1, &[]));
    setup.server.deliver("Alles", &mail(2, &[]));
    setup.folders().await;
    assert_eq!(setup.role("archive").await, setup.folder_id("Alles").await);
    assert_eq!(setup.search("Text").await, ["Mail 1", "Mail 2"]);
}

#[tokio::test]
async fn a_folder_the_server_cannot_search_does_not_stop_the_search() {
    let Some(mut setup) = Setup::with_mails("", 2).await else {
        return;
    };
    setup.elsewhere(&["DELETE Projekte"]).await;
    assert_eq!(setup.search("Text").await, ["Mail 1", "Mail 2"]);
    setup
        .with(Quirks {
            answer: |command| command.contains("SEARCH").then_some("NO [BADCHARSET] Nein"),
            ..Quirks::default()
        })
        .await;
    let error = setup.mailbox.search_messages("Text").await.unwrap_err();
    assert!(matches!(error, ProviderError::Rejected(_)), "{error:?}");
}

/// Zwischen den Treffern und dem Speichern liegen bei vielen Ordnern Sekunden.
#[tokio::test]
async fn a_search_does_not_undo_what_happened_meanwhile() {
    let Some(setup) = Setup::with_mails("", 4).await else {
        return;
    };
    let before = setup.mails("INBOX").await;
    let projects = setup.folder_id("Projekte").await;
    let found = setup
        .mailbox
        .search_messages("Text")
        .await
        .unwrap()
        .messages;
    assert_eq!(found.len(), 4);

    setup.move_to(&before["Mail 1"], "Projekte").await;
    setup
        .act(&[before["Mail 2"].clone()], MailAction::MarkRead)
        .await;
    setup
        .queue(&[before["Mail 3"].clone()], MailAction::Delete)
        .await;
    let stored = db::store_found_messages(&setup.db, ACCOUNT, &found)
        .await
        .unwrap();

    let place = |id: &str| {
        stored
            .iter()
            .find(|m| m.id == id)
            .unwrap()
            .folder_id
            .clone()
    };
    assert_eq!(place(&before["Mail 1"].id), projects);
    assert_eq!(setup.subjects("Projekte").await, ["Mail 1"]);
    let inbox = setup.mails("INBOX").await;
    assert_eq!(inbox.keys().collect::<Vec<_>>(), ["Mail 2", "Mail 4"]);
    assert_eq!(inbox["Mail 2"].is_read, Some(true));
}

/// Der Server hat neu nummeriert, und der Abgleich merkt es, während die Suche noch in einem
/// anderen Ordner ist.
#[tokio::test]
async fn a_search_keeps_the_numbers_the_sync_learns_meanwhile() {
    let Some(mut setup) = Setup::with_mails("", 1).await else {
        return;
    };
    setup.server.deliver("Projekte", &mail(2, &[]));
    setup.server.deliver("Projekte", &mail(3, &[]));
    setup.sync("Projekte").await;
    let projects = setup.folder_id("Projekte").await;
    db::renumber_imap_folder(&setup.db, ACCOUNT, &projects, 1)
        .await
        .unwrap();
    // So kommt der Abgleich mit einem Mal durch, statt erst den alten Stand zu verwerfen.
    db::clear_delta_link(&setup.db, ACCOUNT, &db::messages_resource(&projects))
        .await
        .unwrap();
    let quirks = Quirks {
        delay: Duration::from_millis(50),
        ..Quirks::default()
    };
    setup.with(quirks).await;

    let (found, report) = tokio::join!(setup.mailbox.search_messages("3"), setup.sync("Projekte"));
    assert_eq!(found.unwrap().messages.len(), 1);
    assert!(report.full);
    assert_eq!(setup.sync("Projekte").await, NOTHING);
    assert_eq!(setup.subjects("Projekte").await, ["Mail 2", "Mail 3"]);
}

// ---------- Regeln ----------

#[tokio::test]
async fn rules_sort_new_mail_on_the_server() {
    let Some(setup) = Setup::with_mails("", 1).await else {
        return;
    };
    let inbox = setup.role("inbox").await;
    db::advance_rules_since(&setup.db, ACCOUNT, &inbox)
        .await
        .unwrap();
    let rule = Definition {
        version: 1,
        when: Condition::From {
            matching: TextMatch::Domain,
            values: vec!["example.org".into()],
        },
        actions: vec![
            RuleAction::MarkRead,
            RuleAction::Move {
                folder_id: setup.folder_id("Projekte").await,
            },
        ],
        stop: false,
        wait: None,
    };
    db::insert_mail_rule(&setup.db, ACCOUNT, "r", "r", &rule)
        .await
        .unwrap();

    let new = mail(2, &[]).replace("Fri, 25 Dec 2026", "Sat, 26 Dec 2026");
    setup.server.deliver("", &new);
    setup.sync("INBOX").await;
    let sorted = sync::rules::run_rules(
        &setup.db,
        &setup.mailbox,
        ACCOUNT,
        USER,
        crate::civil::now_seconds(),
        next_id,
    )
    .await
    .unwrap();
    assert_eq!(sorted, 1);
    let report = setup.process().await;
    assert_eq!((report.done, report.failed), (2, 0));
    assert_eq!(setup.on_server("Projekte", "SEEN").await, [1]);
    assert_eq!(setup.count("INBOX").await, 1);
}
