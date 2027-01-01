//! Fertige Mails zu Gmail hochladen. Gmail ist nachgebaut (`google::test_server`), die Mails
//! sind erfunden.

use std::time::Duration;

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

const MAIL: &[u8] = b"Bcc: doris@example.org\r\nSubject: Hallo\r\n\r\nText\r\n--\r\nJana\r\n";

async fn upload(client: &GoogleClient, mail: &[u8]) -> Result<Value, ProviderError> {
    let about = json!({ "message": { "threadId": "t-1" } });
    let path = ["drafts", "r-1"];
    client.upload(Method::PUT, 15, &path, &about, mail).await
}

/// Im Postfach liegt dazu der Entwurf `r-1` in der Unterhaltung `t-1`.
async fn client(setup: &Setup) -> GoogleClient {
    setup.gmail.add("1", &["INBOX"]);
    assert_eq!(setup.gmail.write_draft(Some("1"), MAIL), "r-1");
    setup.added().await.google_client().unwrap()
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

/// Solange eine große Mail unterwegs ist, antwortet niemand.
#[tokio::test]
async fn a_slow_line_gets_more_time_than_other_requests() {
    let mut setup = Setup::new("hochladen-langsam").await;
    let impatient = reqwest::Client::builder()
        .no_proxy()
        .read_timeout(Duration::from_secs(1));
    setup.pair.state.http = impatient.build().unwrap();
    let client = client(&setup).await;
    setup.gmail.mailbox().rewrite = Some(Box::new(|_, answer| {
        answer.set_delay(Duration::from_millis(1_500))
    }));
    upload(&client, MAIL).await.unwrap();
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
    let mail = vec![b'x'; 20_000_000];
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
