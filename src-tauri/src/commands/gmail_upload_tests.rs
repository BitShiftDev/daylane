//! Fertige Mails zu Gmail hochladen. Gmail ist nachgebaut (`google::test_server`), die Mails
//! sind erfunden.

use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant};

use reqwest::Method;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;
use url::Url;
use wiremock::ResponseTemplate;

use super::google_tests::Setup;
use super::*;
use crate::google::GoogleClient;
use crate::google::test_server::refusal;

/// So viel nimmt Gmail laut Google an.
const LIMIT: usize = 36_700_160;

/// So groß ist der kleinste Teil, in dem eine Mail hinausgeht.
const PART: usize = 256 * 1024;

const MAIL: &[u8] = b"Bcc: doris@example.org\r\nSubject: Hallo\r\n\r\nText\r\n--\r\nJana\r\n";

async fn upload(client: &GoogleClient, mail: &[u8]) -> Result<Value, ProviderError> {
    let about = json!({ "message": { "threadId": "t-1" } });
    let path = ["drafts", "r-1"];
    let mut upload = client.upload(Method::PUT, 15, &path, &about, mail)?;
    loop {
        upload.send_ahead().await?;
        if let Some(answer) = upload.finish().await? {
            return Ok(answer);
        }
    }
}

/// Im Postfach liegt dazu der Entwurf `r-1` in der Unterhaltung `t-1`.
async fn client(setup: &Setup) -> GoogleClient {
    setup.gmail.add("1", &["INBOX"]);
    assert_eq!(setup.gmail.write_draft(Some("1"), MAIL), "r-1");
    setup.added().await.gmail().unwrap()
}

#[tokio::test]
async fn a_mail_arrives_unchanged_with_what_belongs_to_it() {
    let setup = Setup::new("hochladen").await;
    let client = client(&setup).await;
    assert_eq!(upload(&client, MAIL).await.unwrap()["id"], "r-1");
    let uploads = setup.gmail.take_uploads();
    assert_eq!(uploads.len(), 1);
    assert_eq!(uploads[0].request, "PUT drafts/r-1");
    assert_eq!(uploads[0].about["message"]["threadId"], "t-1");
    assert_eq!(uploads[0].mail, MAIL);
    setup.pair.close().await;
}

#[tokio::test]
async fn only_a_mail_that_fits_leaves_daylane() {
    let setup = Setup::new("hochladen-gross").await;
    let client = client(&setup).await;
    let mut mail = vec![b'x'; LIMIT];
    upload(&client, &mail).await.unwrap();
    assert_eq!(setup.gmail.take_uploads()[0].mail.len(), LIMIT);

    mail.push(b'x');
    let error = upload(&client, &mail).await.unwrap_err();
    let ProviderError::Rejected(text) = error else {
        panic!("{error:?}");
    };
    assert!(text.contains("36 MB") && text.contains("35 MB"), "{text}");
    assert_eq!(setup.gmail.take_uploads(), []);

    // Ein Admin erlaubt weniger.
    let too_large = |_: &str| Some(ResponseTemplate::new(413).set_body_string("<html>"));
    setup.gmail.mailbox().refuse = Some(Box::new(too_large));
    let error = upload(&client, MAIL).await.unwrap_err();
    let ProviderError::Rejected(text) = error else {
        panic!("{error:?}");
    };
    assert_eq!(text, texts::provider::too_large_for_gmail());
    setup.pair.close().await;
}

#[tokio::test]
async fn an_expired_token_is_replaced_once() {
    let setup = Setup::new("hochladen-401").await;
    let client = client(&setup).await;
    let asked = setup.token_requests().await;
    setup.gmail.mailbox().refuse = Some(Box::new(|_| Some(refusal(401, "authError"))));
    let error = upload(&client, MAIL).await.unwrap_err();
    assert!(matches!(error, ProviderError::Unauthorized(_)), "{error:?}");
    let uploads = setup.gmail.take_uploads();
    assert!(uploads.len() == 2 && uploads[0] == uploads[1]);
    assert_eq!(setup.token_requests().await, asked + 1);
    setup.pair.close().await;
}

/// Eine Mail mit `size` Bytes, an der jede vertauschte Stelle auffiele.
fn long_mail(size: usize) -> Vec<u8> {
    let lines = (0..).flat_map(|n| format!("Zeile {n}\r\n").into_bytes());
    MAIL.iter().copied().chain(lines).take(size).collect()
}

/// Die Anfragen nach Teilen seit dem letzten Aufruf: das erste Byte oder `?`.
fn take_parts(setup: &Setup) -> Vec<String> {
    let requests = setup.gmail.take_requests();
    let parts = requests.iter().filter_map(|r| r.strip_prefix("parts/"));
    parts.map(str::to_owned).collect()
}

/// Lässt die erste Anfrage nach dem Teil ab `start` scheitern: bevor sie etwas bewirkt oder
/// danach.
fn interrupt(setup: &Setup, start: usize, is_kept: bool) {
    let request = format!("parts/{start}");
    let count = AtomicUsize::new(0);
    let is_hit = move |path: &str| path == request && count.fetch_add(1, Relaxed) == 0;
    let mut mailbox = setup.gmail.mailbox();
    if is_kept {
        mailbox.rewrite = Some(Box::new(move |path, answer| match is_hit(path) {
            true => ResponseTemplate::new(503),
            false => answer,
        }));
    } else {
        mailbox.refuse = Some(Box::new(move |path| {
            is_hit(path).then(|| ResponseTemplate::new(503))
        }));
    }
}

#[tokio::test]
async fn a_long_mail_arrives_in_parts() {
    let setup = Setup::new("hochladen-teile").await;
    let client = client(&setup).await;
    for size in [PART, PART + 1, 2 * PART, 7 * PART + 5, 40 * PART] {
        let mail = long_mail(size);
        upload(&client, &mail).await.unwrap();
        let uploads = setup.gmail.take_uploads();
        assert_eq!(uploads.len(), 1);
        assert_eq!(uploads[0].request, "PUT drafts/r-1");
        assert_eq!(uploads[0].about["message"]["threadId"], "t-1");
        assert!(uploads[0].mail == mail, "{size}");
        let parts = take_parts(&setup);
        // Der letzte ist immer klein, die davor werden größer.
        assert_eq!(parts.is_empty(), size == PART);
        if let Some(last) = parts.last() {
            assert!(size - last.parse::<usize>().unwrap() <= PART);
            assert!(parts.len() <= 10, "{parts:?}");
        }
    }
    setup.pair.close().await;
}

/// Solange der letzte Teil fehlt, merkt bei Gmail niemand etwas.
#[tokio::test]
async fn nothing_changes_before_the_last_part() {
    let setup = Setup::new("hochladen-vorher").await;
    let client = client(&setup).await;
    let (before, mail) = (setup.gmail.drafts(), long_mail(3 * PART));
    let path = ["drafts", "r-1"];
    let about = json!({});
    let mut upload = client
        .upload(Method::PUT, 15, &path, &about, &mail)
        .unwrap();
    upload.send_ahead().await.unwrap();
    assert_eq!(setup.gmail.drafts(), before);
    let answer: Option<Value> = upload.finish().await.unwrap();
    assert_eq!(answer.unwrap()["id"], "r-1");
    assert_ne!(setup.gmail.drafts(), before);
    setup.pair.close().await;
}

#[tokio::test]
async fn a_long_mail_continues_where_it_stopped() {
    let setup = Setup::new("hochladen-weiter").await;
    let client = client(&setup).await;
    let mail = long_mail(4 * PART);
    let at = |n: usize| (n * PART).to_string();
    for (start, is_kept, expected) in [
        (0, false, vec![at(0), "?".into(), at(0), at(1), at(3)]),
        (
            1,
            false,
            vec![at(0), at(1), "?".into(), at(1), at(2), at(3)],
        ),
        (1, true, vec![at(0), at(1), "?".into(), at(3)]),
        (3, false, vec![at(0), at(1), at(3), "?".into(), at(3)]),
    ] {
        interrupt(&setup, start * PART, is_kept);
        upload(&client, &mail).await.unwrap();
        assert_eq!(take_parts(&setup), expected, "{start} {is_kept}");
        assert!(setup.gmail.take_uploads()[0].mail == mail);
        setup.gmail.mailbox().refuse = None;
        setup.gmail.mailbox().rewrite = None;
    }

    // Gmail behält nicht immer den ganzen Teil.
    setup.gmail.mailbox().keeps = PART;
    upload(&client, &mail).await.unwrap();
    assert_eq!(take_parts(&setup), [at(0), at(1), at(2), at(3)]);
    assert!(setup.gmail.take_uploads()[0].mail == mail);
    setup.pair.close().await;
}

/// Die letzte Antwort geht verloren. Meist sagt Gmail auf Nachfrage, was daraus wurde.
#[tokio::test]
async fn a_lost_last_answer_is_asked_for() {
    let setup = Setup::new("hochladen-antwort").await;
    let client = client(&setup).await;
    setup.gmail.mailbox().rewrite = Some(Box::new(|path, answer| match path {
        "upload/drafts/r-1" => ResponseTemplate::new(503),
        _ => answer,
    }));
    let mail = long_mail(2 * PART);
    assert_eq!(upload(&client, &mail).await.unwrap()["id"], "r-1");
    setup.gmail.mailbox().forgets_uploads = true;
    let error = upload(&client, &mail).await.unwrap_err();
    assert!(matches!(error, ProviderError::Unavailable(_)), "{error:?}");
    assert_eq!(setup.gmail.take_uploads().len(), 2);
    setup.pair.close().await;
}

/// Eine Minute ohne Fortschritt genügt; eine Sekunde dauert hier ein Zehntel.
#[tokio::test]
async fn an_upload_without_progress_ends_after_a_minute() {
    let setup = Setup::new("hochladen-steht").await;
    let client = client(&setup).await;
    let mail = long_mail(3 * PART);
    for is_silent in [false, true] {
        let answer = move || {
            let delay = Duration::from_secs(if is_silent { 60 } else { 0 });
            ResponseTemplate::new(503).set_delay(delay)
        };
        setup.gmail.mailbox().refuse = Some(Box::new(move |path| {
            let is_stuck = path.starts_with("parts/") && !matches!(path, "parts/0" | "parts/new");
            is_stuck.then(answer)
        }));
        let start = Instant::now();
        let error = upload(&client, &mail).await.unwrap_err();
        let seconds = start.elapsed().as_secs_f64() * 10.0;
        assert!((55.0..120.0).contains(&seconds), "{seconds}");
        let is_outage = matches!(
            error,
            ProviderError::Unavailable(_) | ProviderError::Network(_)
        );
        assert!(is_outage, "{error:?}");
        assert_eq!(setup.gmail.take_uploads(), []);
    }
    setup.pair.close().await;
}

/// Was der Server tut, sobald der Anfang einer Mail da ist.
#[derive(Clone, Copy)]
enum Midway {
    Unauthorized,
    HangUp,
}

/// Ein Server, der die erste Mail mittendrin unterbricht und die zweite annimmt. Liefert, was
/// von der zweiten ankam.
async fn interrupting(midway: Midway) -> (Url, JoinHandle<Vec<u8>>) {
    async fn head(stream: &mut TcpStream) -> usize {
        let mut head = Vec::new();
        while !head.ends_with(b"\r\n\r\n") {
            head.push(stream.read_u8().await.unwrap());
        }
        let head = String::from_utf8(head).unwrap().to_lowercase();
        let (_, length) = head.split_once("content-length: ").unwrap();
        length.lines().next().unwrap().parse().unwrap()
    }
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        let (mut first, _) = listener.accept().await.unwrap();
        let length = head(&mut first).await;
        let mut start = vec![0; 100_000];
        assert!(length > start.len());
        first.read_exact(&mut start).await.unwrap();
        match midway {
            Midway::Unauthorized => {
                let answer = b"HTTP/1.1 401 Unauthorized\r\nContent-Length: 2\r\n\
                    Connection: close\r\n\r\n{}";
                first.write_all(answer).await.unwrap();
                // Ohne den Rest zu lesen, risse das Betriebssystem auch die Antwort weg.
                tokio::spawn(async move {
                    let _ = tokio::io::copy(&mut first, &mut tokio::io::sink()).await;
                });
            }
            Midway::HangUp => drop(first),
        }
        let (mut second, _) = listener.accept().await.unwrap();
        let mut body = vec![0; head(&mut second).await];
        second.read_exact(&mut body).await.unwrap();
        let answer = b"HTTP/1.1 200 OK\r\nContent-Length: 12\r\n\r\n{\"id\":\"r-1\"}";
        second.write_all(answer).await.unwrap();
        body
    });
    (Url::parse(&url).unwrap(), server)
}

#[tokio::test]
async fn an_interrupted_upload_starts_over() {
    let mail = vec![b'x'; 200_000];
    let has_mail = |body: &[u8]| body.iter().filter(|byte| **byte == b'x').count() >= mail.len();
    for (test, midway) in [
        ("hochladen-mitten-401", Midway::Unauthorized),
        ("hochladen-abbruch", Midway::HangUp),
    ] {
        let mut setup = Setup::new(test).await;
        let (url, server) = interrupting(midway).await;
        setup.pair.state.google.as_mut().unwrap().gmail_url = url;
        let client = client(&setup).await;
        let asked = setup.token_requests().await;
        let first = upload(&client, &mail).await;
        match midway {
            Midway::Unauthorized => {
                first.unwrap();
                assert_eq!(setup.token_requests().await, asked + 1);
            }
            Midway::HangUp => {
                let error = first.unwrap_err();
                assert!(matches!(error, ProviderError::Network(_)), "{error:?}");
                upload(&client, &mail).await.unwrap();
            }
        }
        assert!(has_mail(&server.await.unwrap()));
        setup.pair.close().await;
    }
}
