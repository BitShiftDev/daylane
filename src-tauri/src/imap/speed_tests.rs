//! Misst, wie lange der Abgleich eines großen Postfachs dauert, mit verschlüsselter
//! Datenbank und einer Leitung wie zu Hause. Läuft nur auf Wunsch, siehe
//! docs/entwicklung.md.

use std::time::{Duration, Instant};

use super::mailbox_tests::{ACCOUNT, mailbox};
use super::test_proxy::{Proxy, Quirks};
use super::test_server::{TestServer, USER};
use crate::db::{self, DbKey};
use crate::model::Change;
use crate::provider::MailProvider;
use crate::sync;

/// So lange ist ein Befehl unterwegs, hin und zurück.
const DELAY: Duration = Duration::from_millis(40);

/// Unterhaltungen aus vier Mails. Die meisten mit HTML, jede zehnte mit Anhang.
fn mail(n: usize) -> String {
    let thread = n - n % 4;
    let references: Vec<String> = (thread..n).map(|n| format!("<{n}@example.org>")).collect();
    let head = format!(
        "Received: from mx.example.org by mail.example.org; Fri, 25 Dec 2026 10:00:00 +0100\n\
         From: \"Absender {}\" <person{}@example.org>\nTo: anna@example.org\n\
         Subject: =?utf-8?q?Gespr=C3=A4ch_{thread}?=\nMessage-ID: <{n}@example.org>\n\
         References: {}\nDate: Fri, 25 Dec 2026 10:00:00 +0100\n",
        n % 300,
        n % 300,
        references.join("\n "),
    );
    let text = format!("Hallo Anna, das ist Mail {n}. Viele Grüße und bis bald.\n").repeat(8);
    if n.is_multiple_of(4) {
        return format!("{head}Content-Type: text/plain; charset=utf-8\n\n{text}");
    }
    let style = "p { margin: 0; font-family: sans-serif; }\n".repeat(40);
    let alternative = format!(
        "Content-Type: multipart/alternative; boundary=b\n\n--b\n\
         Content-Type: text/plain; charset=utf-8\n\n{text}\n--b\n\
         Content-Type: text/html; charset=utf-8\n\n<style>{style}</style><p>{text}</p>\n--b--\n"
    );
    if n % 10 != 5 {
        return head + &alternative;
    }
    let file = format!("{}\n", "QUFB".repeat(18)).repeat(100);
    format!(
        "{head}Content-Type: multipart/mixed; boundary=a\n\n--a\n{alternative}\n--a\n\
         Content-Type: application/pdf; name=\"Rechnung {n}.pdf\"\n\
         Content-Disposition: attachment\nContent-Transfer-Encoding: base64\n\n{file}\n--a--\n"
    )
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "dauert etwa drei Minuten; Aufruf siehe docs/entwicklung.md"]
async fn a_large_mailbox() {
    let count = std::env::var("MAILS").map_or(50_000, |n| n.parse().expect("Zahl der Mails"));
    let server = TestServer::start().expect("Dovecot");
    server.fill("", (1..=count).map(mail));
    let dir = std::env::temp_dir().join(format!("dl-speed-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let db = db::open(&dir.join("mail.db"), &DbKey::random(), true)
        .await
        .unwrap()
        .db;
    db::upsert_account(&db, ACCOUNT, USER, None).await.unwrap();
    let proxy = Proxy::start(
        &server,
        Quirks {
            delay: DELAY,
            ..Quirks::default()
        },
    )
    .await;
    let mailbox = mailbox(&server, proxy.port, &db);
    let report = |what: &str, start: Instant| {
        let commands = proxy.commands().len();
        println!(
            "{what:<44} {:>8.2?}  {commands:>4} Befehle",
            start.elapsed()
        );
    };

    println!("{count} Mails, {DELAY:?} je Befehl");
    let start = Instant::now();
    sync::sync_mail_folders(&db, &mailbox, ACCOUNT)
        .await
        .unwrap();
    report("Anmelden und Ordner", start);
    let inbox = mailbox
        .well_known_folder_id("inbox")
        .await
        .unwrap()
        .unwrap();

    // Was der Server beim ersten Öffnen für sich selbst anlegt, gehört nicht zu Daylane.
    let start = Instant::now();
    mailbox.check_access().await.unwrap();
    report("Server liest das Postfach ein", start);

    let start = Instant::now();
    let page = mailbox.messages_delta(&inbox, None).await.unwrap();
    let mails: Vec<_> = page
        .changes
        .into_iter()
        .filter_map(|change| match change {
            Change::Upsert(mail) | Change::Older(mail) => Some(mail),
            Change::Removed { .. } => None,
        })
        .collect();
    db::upsert_messages(&db, ACCOUNT, &mails).await.unwrap();
    report("Die ersten 200 Mails sind zu sehen", start);

    let sync = async |what: &str| {
        let start = Instant::now();
        let result = sync::sync_messages(&db, &mailbox, ACCOUNT, &inbox)
            .await
            .unwrap();
        report(what, start);
        result
    };
    let first = sync("Alle Mails").await;
    assert_eq!(first.upserted, count);
    sync("500 Vorschauen nachholen").await;
    sync("Noch einmal 500").await;
    server.deliver("", &mail(count + 1));
    let next = sync("Eine neue Mail").await;
    assert_eq!(next.upserted, 1);

    let start = Instant::now();
    let list = db::list_conversations(&db, ACCOUNT, &inbox, 100)
        .await
        .unwrap();
    report("Liste mit 100 Unterhaltungen", start);
    let start = Instant::now();
    let id = &list[0].latest.id;
    db::conversation_messages(&db, ACCOUNT, &inbox, id)
        .await
        .unwrap();
    report("Eine Unterhaltung öffnen", start);
    let start = Instant::now();
    sync::message_body(&db, &mailbox, ACCOUNT, id)
        .await
        .unwrap()
        .unwrap();
    report("Text einer Mail", start);

    // Das erste Wort steht in jeder Mail, die Zahl nur in den vier Mails ihrer Unterhaltung.
    let newest = (count / 4 - 1) * 4;
    let start = Instant::now();
    let found = mailbox
        .search_messages(&format!("Gespräch {newest}"))
        .await
        .unwrap();
    report("Suche nach einer Unterhaltung", start);
    assert_eq!(found.messages.len(), 4);
    let start = Instant::now();
    let found = mailbox.search_messages("gibtesnicht").await.unwrap();
    report("Suche ohne Treffer", start);
    assert!(found.messages.is_empty());

    let start = Instant::now();
    let trash = mailbox
        .well_known_folder_id("deleteditems")
        .await
        .unwrap()
        .unwrap();
    for mail in &mails[..100] {
        let moved = mailbox.move_message(&mail.id, &trash).await.unwrap();
        assert_eq!(moved.unwrap().id, mail.id);
    }
    report("100 Mails löschen", start);
    for mail in &mails[..100] {
        let moved = mailbox.move_message(&mail.id, &inbox).await.unwrap();
        assert_eq!(moved.unwrap().id, mail.id);
    }
    sync("Abgleich danach").await;

    // Ohne den Stand vom letzten Mal, etwa nach einer neuen Nummerierung.
    let resource = db::messages_resource(&inbox);
    db::clear_delta_link(&db, ACCOUNT, &resource).await.unwrap();
    let again = sync("Vollabgleich, alles schon bekannt").await;
    assert_eq!(again.upserted, count + 1);

    db.close().await;
    std::fs::remove_dir_all(dir).unwrap();
}
