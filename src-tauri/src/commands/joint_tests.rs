//! „Alle Konten“: zwei Konten mit absichtlich gleichen IDs für Mails, Ordner
//! und Konversationen.

use wiremock::{Request, ResponseTemplate};

use super::accounts_tests::Pair;
use super::*;
use crate::db::MailboxOptions;

fn no_graph(_: &str, _: &Request) -> ResponseTemplate {
    ResponseTemplate::new(200)
}

async fn receive(pair: &Pair, account_id: &str, id: &str, at: &str) {
    let message = Message {
        id: id.into(),
        folder_id: "inbox".into(),
        conversation_id: Some(format!("c-{id}")),
        received_at: Some(at.into()),
        is_read: Some(true),
        ..Message::default()
    };
    let mut conn = pair.state.db.acquire().await.unwrap();
    db::upsert_message(&mut conn, account_id, &message)
        .await
        .unwrap();
}

fn rows(messages: &[MessageSummary]) -> Vec<(&str, &str)> {
    messages
        .iter()
        .map(|m| (m.account_id.as_str(), m.id.as_str()))
        .collect()
}

#[tokio::test]
async fn joint_inbox_mixes_accounts_by_time_and_keeps_equal_ids_apart() {
    let pair = Pair::new("gemeinsam", no_graph).await;
    let (a, b) = (pair.a.as_str(), pair.b.as_str());
    receive(&pair, a, "neu", "2026-12-21T08:00:00Z").await;
    receive(&pair, b, "neuer", "2026-12-22T08:00:00Z").await;
    receive(&pair, b, "alt", "2026-12-01T08:00:00Z").await;

    let single = pair.state.joint_messages(10).await.unwrap();
    assert_eq!(
        rows(&single),
        [
            (b, "neuer"),
            (a, "neu"),
            (a, "m-1"),
            (a, "m-2"),
            (b, "m-1"),
            (b, "m-2"),
            (b, "alt"),
        ]
    );

    let threads = pair.state.joint_conversations(10).await.unwrap();
    let threads: Vec<_> = threads
        .iter()
        .map(|c| (c.latest.account_id.as_str(), c.message_count))
        .collect();
    assert_eq!(threads, [(b, 1), (a, 1), (a, 2), (b, 2), (b, 1)]);

    let newest = pair.state.joint_messages(2).await.unwrap();
    assert_eq!(rows(&newest), [(b, "neuer"), (a, "neu")]);
    pair.close().await;
}

#[tokio::test]
async fn shared_mailboxes_join_only_when_switched_on() {
    let pair = Pair::new("gemeinsam-geteilt", no_graph).await;
    let mailbox = pair
        .state
        .add_mailbox(&pair.a, "info@example.org")
        .await
        .unwrap();
    let ids = || -> Vec<String> {
        let accounts = pair.state.joint_accounts();
        accounts.iter().map(|a| a.id().to_owned()).collect()
    };
    assert_eq!(ids(), [pair.a.clone(), pair.b.clone()]);

    let options = MailboxOptions {
        joint: true,
        ..MailboxOptions::default()
    };
    pair.state
        .change_mailbox(mailbox.id(), options)
        .await
        .unwrap();
    assert_eq!(ids(), [&pair.a, &pair.b, mailbox.id()]);

    // Auch nach einem Neustart.
    let stored = db::list_accounts(&pair.state.db).await.unwrap();
    let stored = stored.into_iter().find_map(|s| s.mailbox).unwrap();
    assert_eq!(stored.options, options);
    // Ohne Ordner fehlt es, statt die anderen aufzuhalten.
    assert_eq!(pair.state.joint_messages(10).await.unwrap().len(), 4);

    pair.state.dismiss(&pair.a).await.unwrap();
    assert_eq!(ids(), [pair.b.as_str()]);
    pair.close().await;
}
