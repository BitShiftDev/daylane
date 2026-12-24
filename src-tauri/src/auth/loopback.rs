//! Kurzlebiger HTTP-Empfänger auf `localhost`, an den der Browser nach der
//! Anmeldung zurückleitet.
//!
//! Lauscht auf 127.0.0.1 und, wenn möglich, auf demselben Port unter ::1, weil
//! Browser `localhost` auch zu IPv6 auflösen. Jede Verbindung läuft in einer
//! eigenen Aufgabe, damit leere Vorab-Verbindungen des Browsers nichts blockieren.
//! Anfragen ohne passenden `state` werden abgewiesen und ändern nichts.

use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use url::Url;

use super::AuthError;
use crate::texts::{self, auth as t};

const MAX_REQUEST: usize = 8 * 1024;
const READ_TIMEOUT: Duration = Duration::from_secs(10);

pub struct Loopback {
    v4: TcpListener,
    v6: Option<TcpListener>,
    port: u16,
}

/// Ergebnis einer Rückleitung mit gültigem `state`.
type Outcome = Result<String, AuthError>;

impl Loopback {
    pub async fn bind() -> Result<Self, AuthError> {
        let v4 = TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))
            .await
            .map_err(|e| AuthError::Io(e.to_string()))?;
        let port = v4
            .local_addr()
            .map_err(|e| AuthError::Io(e.to_string()))?
            .port();
        // Ohne IPv6 oder bei belegtem Port bleibt es bei IPv4.
        let v6 = TcpListener::bind(SocketAddr::from((Ipv6Addr::LOCALHOST, port)))
            .await
            .ok();
        Ok(Self { v4, v6, port })
    }

    /// Muss zur Registrierung passen: Entra erlaubt bei `http://localhost` jeden Port.
    pub fn redirect_uri(&self) -> String {
        format!("http://localhost:{}", self.port)
    }

    /// Wartet auf die Rückleitung mit `expected_state` und liefert den Autorisierungscode.
    pub async fn wait(self, expected_state: &str, timeout: Duration) -> Outcome {
        let (tx, mut rx) = mpsc::channel::<Outcome>(1);
        let deadline = tokio::time::sleep(timeout);
        tokio::pin!(deadline);

        loop {
            let accepted = tokio::select! {
                () = &mut deadline => {
                    return Err(AuthError::TimedOut(timeout.as_secs().div_ceil(60)));
                }
                Some(outcome) = rx.recv() => return outcome,
                accepted = self.v4.accept() => accepted,
                accepted = accept_optional(self.v6.as_ref()) => accepted,
            };
            // Einzelne fehlerhafte Verbindungen beenden das Warten nicht.
            let Ok((stream, _)) = accepted else { continue };
            let tx = tx.clone();
            let state = expected_state.to_owned();
            tokio::spawn(async move {
                if let Some(outcome) = handle(stream, &state).await {
                    let _ = tx.send(outcome).await;
                }
            });
        }
    }
}

async fn accept_optional(
    listener: Option<&TcpListener>,
) -> std::io::Result<(TcpStream, SocketAddr)> {
    match listener {
        Some(l) => l.accept().await,
        None => std::future::pending().await,
    }
}

async fn handle(mut stream: TcpStream, expected_state: &str) -> Option<Outcome> {
    let target = tokio::time::timeout(READ_TIMEOUT, read_request_target(&mut stream))
        .await
        .ok()
        .flatten();
    let (response, outcome) = match target {
        Some(target) => evaluate(&target, expected_state),
        None => (Response::BadRequest, None),
    };
    let _ = stream.write_all(response.render().as_bytes()).await;
    let _ = stream.shutdown().await;
    outcome
}

/// Liest den Anfragekopf und gibt das Ziel einer GET-Anfrage zurück, z. B. `/?code=…`.
async fn read_request_target(stream: &mut TcpStream) -> Option<String> {
    let mut buf = Vec::with_capacity(1024);
    let mut chunk = [0u8; 1024];
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
        if buf.len() >= MAX_REQUEST {
            return None;
        }
        let n = stream.read(&mut chunk).await.ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    let head = std::str::from_utf8(&buf).ok()?;
    let mut parts = head.lines().next()?.split(' ');
    match (parts.next(), parts.next()) {
        (Some("GET"), Some(target)) => Some(target.to_owned()),
        _ => None,
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Response {
    Success,
    Denied,
    NotFound,
    BadRequest,
}

fn evaluate(target: &str, expected_state: &str) -> (Response, Option<Outcome>) {
    let Ok(url) = Url::parse("http://localhost").and_then(|base| base.join(target)) else {
        return (Response::BadRequest, None);
    };
    if url.path() != "/" {
        return (Response::NotFound, None);
    }
    let param = |name: &str| {
        url.query_pairs()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.into_owned())
    };
    if param("state").as_deref() != Some(expected_state) {
        return (Response::BadRequest, None);
    }
    if let Some(error) = param("error") {
        // Die erste Zeile genügt; danach folgen Trace- und Korrelations-IDs.
        let description = param("error_description").unwrap_or_default();
        let description = description.lines().next().unwrap_or_default().to_owned();
        return (
            Response::Denied,
            Some(Err(AuthError::Denied { error, description })),
        );
    }
    match param("code") {
        Some(code) if !code.is_empty() => (Response::Success, Some(Ok(code))),
        _ => (Response::BadRequest, None),
    }
}

impl Response {
    fn render(&self) -> String {
        let (status, (title, text)) = match self {
            Response::Success => ("200 OK", t::page_success()),
            Response::Denied => ("200 OK", t::page_denied()),
            Response::NotFound => ("404 Not Found", t::page_not_found()),
            Response::BadRequest => ("400 Bad Request", t::page_bad_request()),
        };
        let lang = texts::language().tag();
        // Bewusst keine Werte aus der Anfrage im HTML, damit nichts zurückgespiegelt wird.
        let body = format!(
            "<!doctype html><html lang=\"{lang}\"><meta charset=\"utf-8\"><title>Daylane</title>\
             <body style=\"font-family:system-ui,sans-serif;max-width:32rem;margin:4rem auto\">\
             <h1>{title}</h1><p>{text}</p></body></html>"
        );
        format!(
            "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\n\
             Content-Length: {}\r\nCache-Control: no-store\r\n\
             Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'\r\n\
             Referrer-Policy: no-referrer\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STATE: &str = "s-123";

    #[test]
    fn accepts_code_with_matching_state() {
        let (response, outcome) = evaluate("/?code=abc&state=s-123", STATE);
        assert_eq!(response, Response::Success);
        assert_eq!(outcome.unwrap().unwrap(), "abc");
    }

    #[test]
    fn ignores_wrong_or_missing_state() {
        for target in [
            "/?code=abc&state=other",
            "/?code=abc",
            "/?error=access_denied",
        ] {
            let (response, outcome) = evaluate(target, STATE);
            assert_eq!(response, Response::BadRequest, "{target}");
            assert!(outcome.is_none(), "{target}");
        }
    }

    #[test]
    fn other_paths_are_not_found() {
        let (response, outcome) = evaluate("/favicon.ico", STATE);
        assert_eq!(response, Response::NotFound);
        assert!(outcome.is_none());
    }

    #[test]
    fn reports_denial() {
        let (_, outcome) = evaluate(
            "/?error=access_denied&error_description=Der%20Benutzer%20hat%20abgebrochen&state=s-123",
            STATE,
        );
        match outcome {
            Some(Err(AuthError::Denied { error, description })) => {
                assert_eq!(error, "access_denied");
                assert_eq!(description, "Der Benutzer hat abgebrochen");
            }
            other => panic!("erwartet Denied, war {other:?}"),
        }
    }

    #[test]
    fn page_speaks_the_language_of_the_app() {
        let page = Response::Success.render();
        assert!(page.contains("<html lang=\"de\">"), "{page}");
        assert!(page.contains("<h1>Anmeldung abgeschlossen</h1>"), "{page}");

        let _english = texts::tests_support::in_english();
        let page = Response::Success.render();
        assert!(page.contains("<html lang=\"en\">"), "{page}");
        assert!(page.contains("<h1>Sign-in complete</h1>"), "{page}");
        let (head, body) = page.split_once("\r\n\r\n").unwrap();
        assert!(head.contains(&format!("Content-Length: {}\r\n", body.len())));
    }

    #[tokio::test]
    async fn waits_through_noise_until_valid_redirect() {
        let loopback = Loopback::bind().await.unwrap();
        let base = loopback.redirect_uri().replace("localhost", "127.0.0.1");
        let waiter = tokio::spawn(loopback.wait(STATE, Duration::from_secs(10)));

        // Leere Vorab-Verbindung wie bei Browsern: darf nichts blockieren.
        let _idle = TcpStream::connect(base.trim_start_matches("http://"))
            .await
            .unwrap();
        let http = crate::auth::tests_support::http_client();
        let status = |url: String| {
            let http = http.clone();
            async move { http.get(url).send().await.unwrap().status().as_u16() }
        };
        assert_eq!(status(format!("{base}/favicon.ico")).await, 404);
        assert_eq!(status(format!("{base}/?code=x&state=falsch")).await, 400);
        assert_eq!(
            status(format!("{base}/?code=richtig&state={STATE}")).await,
            200
        );

        assert_eq!(waiter.await.unwrap().unwrap(), "richtig");
    }

    #[tokio::test]
    async fn gives_up_after_timeout() {
        let loopback = Loopback::bind().await.unwrap();
        let result = loopback.wait(STATE, Duration::from_millis(50)).await;
        assert!(matches!(result, Err(AuthError::TimedOut(_))));
    }
}
