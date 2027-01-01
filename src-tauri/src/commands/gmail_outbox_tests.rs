//! Ein großer Entwurf ist zu Gmail unterwegs, und niemand wartet darauf. Gmail ist nachgebaut
//! (`google::test_server`), die Entwürfe sind erfunden.

use std::time::{Duration, Instant};

use tauri::Manager;
use tauri::test::MockRuntime;
use tokio::sync::oneshot;
use wiremock::ResponseTemplate;

use super::accounts_tests::{app_state, content};
use super::drafts::change_draft_sender;
use super::gmail_drafts_tests::{Drafts, text_of};
use super::*;
use crate::db::OutboxStatus;

/// Viel kürzer, als der Upload hängt, und länger, als eine volle Maschine braucht.
const SOON: Duration = Duration::from_secs(2);

/// Ein großer Entwurf `a`; mit `is_known` hat Gmail schon einen früheren Stand.
async fn large_draft(test: &str, is_known: bool) -> Drafts {
    let drafts = Drafts::new(test).await;
    drafts.write("a", "Erster Stand").await;
    drafts.attach_large("a").await;
    if is_known {
        drafts.upload().await;
        drafts.write("a", "Zweiter Stand").await;
    }
    drafts.gmail.take_uploads();
    drafts.gmail.take_requests();
    drafts
}

/// Lädt Entwürfe hoch und führt `action` aus, während der zweite Teil von `a` hängt. Liefert, wie
/// lange die Aktion und der Upload danach noch brauchten.
async fn while_stuck(drafts: &Drafts, action: impl Future<Output = ()>) -> (Duration, Duration) {
    drafts.gmail.mailbox().refuse = Some(Box::new(|path| {
        let is_part = path.starts_with("parts/") && !matches!(path, "parts/0" | "parts/new");
        is_part.then(|| ResponseTemplate::new(503).set_delay(Duration::from_secs(60)))
    }));
    let uploading = drafts.state.clone();
    let upload = tokio::spawn(async move { uploading.upload_drafts_now().await });
    let has_begun = || {
        let requests = drafts.gmail.take_requests();
        requests.iter().filter(|r| r.starts_with("parts/")).count() > 1
            || requests
                .iter()
                .any(|r| r.starts_with("parts/") && r != "parts/0")
    };
    while !has_begun() {
        assert!(!upload.is_finished());
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let start = Instant::now();
    action.await;
    let acted = start.elapsed();
    upload.await.unwrap().unwrap();
    drafts.go_online();
    (acted, start.elapsed())
}

#[tokio::test]
async fn sending_or_discarding_a_draft_ends_its_upload() {
    for is_known in [false, true] {
        let drafts = large_draft(&format!("neben-verwerfen-{is_known}"), is_known).await;
        let discard = async { drafts.state.discard_mail("a").await.unwrap() };
        let (acted, ended) = while_stuck(&drafts, discard).await;
        assert!(acted < SOON && ended < SOON, "{acted:?} {ended:?}");
        assert_eq!(drafts.entry("a").await, None);
        assert_eq!(drafts.gmail.drafts(), []);
        drafts.sync().await;
        assert_eq!(drafts.folder().await, Vec::<String>::new());
        drafts.setup.pair.close().await;

        let drafts = large_draft(&format!("neben-senden-{is_known}"), is_known).await;
        let send = async {
            let (db, id) = (drafts.setup.db(), &drafts.setup.id);
            let content = content("Fertig");
            assert!(db::queue_draft(db, id, "a", &content, None).await.unwrap());
            drafts.state.turns.changed("a");
            drafts.state.send_mails_now().await.unwrap();
        };
        let (acted, ended) = while_stuck(&drafts, send).await;
        assert!(acted < SOON && ended < SOON, "{acted:?} {ended:?}");
        // Senden kann Gmail noch nicht, versucht wurde es aber gleich.
        let entry = drafts.entry("a").await.unwrap();
        assert_eq!(entry.status, OutboxStatus::Failed);
        assert_eq!(entry.draft_attempt, None);
        assert_eq!(drafts.gmail.drafts().len(), usize::from(is_known));
        assert_eq!(drafts.gmail.take_uploads(), []);
        drafts.setup.pair.close().await;
    }
}

#[tokio::test]
async fn a_draft_changes_its_sender_during_the_upload() {
    let mut drafts = large_draft("neben-absender", true).await;
    let other = drafts.setup.pair.a.clone();
    let spare = app_state(&drafts.setup.pair.server, drafts.setup.db().clone()).await;
    let app: tauri::App<MockRuntime> = tauri::test::mock_app();
    app.manage(std::mem::replace(&mut drafts.setup.pair.state, spare));
    let change = async {
        let (from, to) = (drafts.setup.id.clone(), other.clone());
        change_draft_sender(app.state::<AppState>(), from, "a".into(), to)
            .await
            .unwrap();
    };
    let (acted, ended) = while_stuck(&drafts, change).await;
    assert!(acted < SOON && ended < SOON, "{acted:?} {ended:?}");
    assert_eq!(drafts.entry("a").await, None);
    assert_eq!(drafts.gmail.drafts(), []);
    let moved = db::get_outbox(drafts.setup.db(), &other, "a").await;
    assert!(moved.unwrap().is_some());
    drafts.setup.pair.close().await;
}

#[tokio::test]
async fn a_newer_version_ends_the_upload_of_the_older_one() {
    for is_known in [false, true] {
        let drafts = large_draft(&format!("neben-neuer-{is_known}"), is_known).await;
        let change = async {
            drafts.write("a", "Neuer Stand").await;
            drafts.state.turns.changed("a");
        };
        let (_, ended) = while_stuck(&drafts, change).await;
        assert!(ended < SOON, "{ended:?}");
        assert_eq!(drafts.gmail.take_uploads(), []);
        let entry = drafts.entry("a").await.unwrap();
        assert_eq!((entry.draft_attempt, entry.last_error), (None, None));

        assert_eq!(drafts.upload().await.drafts_uploaded, 1);
        assert_eq!(text_of(&drafts.gmail, "r-1").await, "Neuer Stand");
        assert_eq!(drafts.gmail.drafts().len(), 1);
        drafts.setup.pair.close().await;
    }
}

#[tokio::test]
async fn other_mails_do_not_wait_for_an_upload() {
    let drafts = large_draft("neben-andere", false).await;
    let (db, id) = (drafts.setup.db(), &drafts.setup.id);
    let others = async {
        let (kind, content) = (ComposeKind::New, content("Eilig"));
        db::insert_outbox(db, id, "b", kind, None, &content, None)
            .await
            .unwrap();
        drafts.state.send_mails_now().await.unwrap();
        let status = drafts.entry("b").await.unwrap().status;
        assert_eq!(status, OutboxStatus::Failed);
        drafts.state.discard_mail("b").await.unwrap();
        drafts.write("c", "Kleiner Entwurf").await;
        drafts.state.discard_mail("c").await.unwrap();
        drafts.sync().await;
    };
    let (acted, ended) = while_stuck(&drafts, others).await;
    assert!(acted < SOON, "{acted:?}");
    // Der Upload selbst lief weiter, bis ihm die Geduld ausging.
    assert!(ended > SOON, "{ended:?}");
    assert_eq!(drafts.upload().await.drafts_uploaded, 1);
    assert_eq!(drafts.gmail.drafts().len(), 1);
    drafts.setup.pair.close().await;
}

/// Ist der letzte Teil schon unterwegs, wartet „Verwerfen“ kurz auf die Antwort, aber nicht lange.
#[tokio::test]
async fn discarding_during_the_last_part_leaves_nothing_behind() {
    for (test, millis) in [("neben-ende", 200), ("neben-ende-langsam", 5_000)] {
        for is_known in [false, true] {
            let drafts = large_draft(&format!("{test}-{is_known}"), is_known).await;
            drafts.gmail.mailbox().rewrite = Some(Box::new(move |path, answer| {
                let is_last = path.starts_with("upload/drafts");
                answer.set_delay(Duration::from_millis(if is_last { millis } else { 0 }))
            }));
            let uploading = drafts.state.clone();
            let upload = tokio::spawn(async move { uploading.upload_drafts_now().await });
            while drafts.gmail.take_uploads().is_empty() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            let start = Instant::now();
            drafts.state.discard_mail("a").await.unwrap();
            assert!(start.elapsed() < SOON, "{:?}", start.elapsed());
            upload.await.unwrap().unwrap();
            assert_eq!(drafts.gmail.drafts(), [], "{test} {is_known}");
            drafts.sync().await;
            assert_eq!(drafts.folder().await, Vec::<String>::new());
            drafts.setup.pair.close().await;
        }
    }
}

/// Einer lädt hoch, einer wartet; mehr braucht es nicht. Was währenddessen dazukommt, sieht der
/// zweite. Mit dem Abmelden enden beide.
#[tokio::test]
async fn one_waiting_upload_is_enough() {
    let drafts = large_draft("neben-schlange", false).await;
    let next = async {
        drafts.write("b", "Kam dazu").await;
        let waiting = drafts.state.clone();
        let waiting = tokio::spawn(async move { waiting.upload_drafts_now().await });
        while drafts.state.next_upload.try_lock().is_ok() {
            tokio::task::yield_now().await;
        }
        assert_eq!(drafts.state.upload_drafts_now().await.unwrap(), 0);
        drafts.go_online();
        drafts.state.discard_mail("a").await.unwrap();
        assert_eq!(waiting.await.unwrap().unwrap(), 1);
    };
    while_stuck(&drafts, next).await;
    assert_eq!(drafts.gmail.drafts().len(), 1);

    drafts.write("a", "Wieder da").await;
    drafts.attach_large("a").await;
    drafts.gmail.take_requests();
    drafts.gmail.mailbox().refuse = Some(Box::new(|path| {
        let is_part = path.starts_with("parts/") && path != "parts/new";
        is_part.then(|| ResponseTemplate::new(503).set_delay(Duration::from_secs(60)))
    }));
    let start = Instant::now();
    let sign_out = async {
        while drafts.gmail.take_requests().is_empty() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        drafts.state.sign_out_signal.raise();
    };
    let (ended, ()) = tokio::join!(drafts.state.upload_drafts_now(), sign_out);
    assert_eq!(ended.unwrap_err().kind, ErrorKind::SignedOut);
    assert!(start.elapsed() < SOON);
    drafts.setup.pair.close().await;
}

/// Vor einem Abgleich gehen Mails hinaus, aber er wartet höchstens 30 Sekunden darauf.
#[tokio::test]
async fn a_sync_waits_only_briefly_for_the_outbox() {
    let drafts = Drafts::new("neben-abgleich").await;
    let state = &drafts.state;
    let (finish, finished) = oneshot::channel::<()>();
    let (report, reported) = oneshot::channel();
    tokio::time::pause();
    let start = tokio::time::Instant::now();
    state
        .wait_briefly(async move {
            finished.await.unwrap();
            report.send(()).unwrap();
        })
        .await;
    assert_eq!(start.elapsed().as_secs(), 30);
    // Die Mail geht trotzdem weiter hinaus.
    finish.send(()).unwrap();
    reported.await.unwrap();

    // Ist sie noch vom vorigen Mal unterwegs, wartet er gar nicht.
    let _outbox = state.outbox_lock.lock().await;
    let start = tokio::time::Instant::now();
    state.wait_briefly(async { panic!("zweiter Lauf") }).await;
    assert_eq!(start.elapsed(), Duration::ZERO);
}
