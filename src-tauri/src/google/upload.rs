//! Fertige Mails zu Gmail hochladen.
//!
//! Eine kleine geht in einer Anfrage hinaus, erst die Angaben dazu als JSON, dann die Mail. Eine
//! größere geht in Teilen: Erst mit dem letzten gilt sie, und bis dahin lässt sich der Upload
//! aufgeben, ohne dass bei Gmail etwas geschah. Deshalb ist der letzte Teil immer klein
//! ([`Upload::finish`]).
//!
//! Nach jedem Teil sagt Gmail, wie viel es hat. Bricht die Leitung ab, geht es dort weiter. Kommt
//! so lange nichts Neues an wie in [`PATIENCE`], endet der Upload; der nächste beginnt von vorn.

use std::ops::Range;
use std::time::Duration;

use reqwest::header::{CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE, LOCATION, RANGE};
use reqwest::{Method, RequestBuilder};
use serde::Serialize;
use serde::de::DeserializeOwned;
use tokio::time::{Instant, sleep};
use url::Url;

use super::GoogleClient;
use super::http::parse;
use crate::provider::ProviderError;
use crate::texts;

/// So groß darf eine fertige Mail höchstens sein.
pub(crate) const MAX_MAIL: usize = 36_700_160;

/// Der kleinste Teil; Google verlangt ein Vielfaches davon, außer beim letzten. Was nicht größer
/// ist, geht in einer Anfrage hinaus.
pub(crate) const PART: usize = 256 * 1024;
const MAX_PART: usize = 16 * PART;

/// In den Tests vergeht die Zeit schneller.
const SECOND: Duration = Duration::from_millis(if cfg!(test) { 100 } else { 1_000 });
/// So lange darf ein Teil höchstens brauchen.
const PART_TIMEOUT: Duration = SECOND.saturating_mul(30);
/// Nach dem letzten Teil legt Gmail die ganze Mail ab.
const LAST_TIMEOUT: Duration = SECOND.saturating_mul(60);
/// War ein Teil schneller da, wird der nächste doppelt so groß; so bleibt genug Luft, falls die
/// Leitung langsamer wird.
const FAST: Duration = SECOND.saturating_mul(4);
/// Brauchte er länger, wird der nächste halb so groß.
const SLOW: Duration = SECOND.saturating_mul(12);

/// So lange geht es ohne Fortschritt weiter.
const PATIENCE: Duration = SECOND.saturating_mul(60);
/// Pause, bevor Daylane nach einem Abbruch wieder fragt.
const PAUSE: Duration = SECOND;

/// „Weiter“: Gmail hat den Teil, aber noch nicht alles.
const INCOMPLETE: u16 = 308;

/// Eine Mail auf dem Weg zu Gmail.
pub(crate) struct Upload<'a> {
    client: &'a GoogleClient,
    method: Method,
    units: u32,
    path: &'a [&'a str],
    /// Die Angaben zur Mail.
    about: String,
    mail: &'a [u8],
    /// Wohin die Teile gehen; erst mit dem ersten.
    session: Option<Url>,
    /// So viel hat Gmail.
    arrived: usize,
    /// So viel hatte es schon einmal, und seit wann.
    furthest: usize,
    progress: Instant,
    /// Größe des nächsten Teils.
    part: usize,
}

/// Was Gmail nach einem Teil hat.
enum State {
    Partly(usize),
    /// Alles; die Antwort dazu.
    Whole(String),
}

impl GoogleClient {
    /// Ein Upload von `mail` samt den Angaben `about` zu `users/me/…`. Noch geht nichts hinaus,
    /// und ist sie zu groß, bleibt es dabei.
    pub(crate) fn upload<'a>(
        &'a self,
        method: Method,
        units: u32,
        path: &'a [&'a str],
        about: &impl Serialize,
        mail: &'a [u8],
    ) -> Result<Upload<'a>, ProviderError> {
        require_fit(mail)?;
        Ok(Upload {
            client: self,
            method,
            units,
            path,
            about: serde_json::to_string(about).expect("Angaben mit festen Feldern"),
            mail,
            session: None,
            arrived: 0,
            furthest: 0,
            progress: Instant::now(),
            part: PART,
        })
    }
}

impl Upload<'_> {
    /// Ob sie in Teilen hinausgeht.
    pub(crate) fn is_long(&self) -> bool {
        self.mail.len() > PART
    }

    /// Lädt alles bis auf den letzten Teil hoch. Bei Gmail ändert sich dadurch nichts, auch nicht,
    /// wenn es dabei bleibt.
    pub(crate) async fn send_ahead(&mut self) -> Result<(), ProviderError> {
        if !self.is_long() {
            return Ok(());
        }
        if self.session.is_none() {
            self.session = Some(self.begin().await?);
        }
        let last = (self.mail.len() - 1) / PART * PART;
        while self.arrived < last {
            let end = last.min(self.arrived + self.part);
            match self.send_part(self.arrived..end).await {
                Ok(None) => {}
                Ok(Some(_)) => return Err(unexpected("Content-Range")),
                // Die Adresse für die Teile gilt nicht mehr.
                Err(ProviderError::NotFound(_)) => return Err(ProviderError::Reset),
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    /// Schickt den letzten Teil; damit gilt die Mail. `None`, wenn er nicht ankam: Dann geht es
    /// mit [`Self::send_ahead`] weiter. Nach einem Fehler ist offen, ob sie ankam, außer Gmail
    /// lehnte sie ab.
    pub(crate) async fn finish<T: DeserializeOwned>(&mut self) -> Result<Option<T>, ProviderError> {
        if !self.is_long() {
            return self.send_whole().await.map(Some);
        }
        let body = self.send_part(self.arrived..self.mail.len()).await?;
        body.map(|body| parse(&body)).transpose()
    }

    async fn send_whole<T: DeserializeOwned>(&self) -> Result<T, ProviderError> {
        let boundary = boundary();
        let content_type = format!("multipart/related; boundary={boundary}");
        let request = self.request("multipart").timeout(LAST_TIMEOUT);
        let request = request.header(CONTENT_TYPE, content_type).body(both(
            &boundary,
            &self.about,
            self.mail,
        ));
        let body = self.client.send(self.units, request).await?;
        parse(&body)
    }

    /// Die erste Anfrage.
    fn request(&self, upload_type: &str) -> RequestBuilder {
        let query = [("uploadType", upload_type)];
        let url = self.client.url_below(&["upload"], self.path, &query);
        self.client.login.http().request(self.method.clone(), url)
    }

    /// Schickt einen Teil und fragt nach einem Abbruch, was davon ankam. Liefert die Antwort,
    /// wenn Gmail damit alles hat.
    async fn send_part(&mut self, part: Range<usize>) -> Result<Option<String>, ProviderError> {
        let started = Instant::now();
        let is_last = part.end == self.mail.len();
        let range = format!("{}-{}", part.start, part.end - 1);
        let timeout = if is_last { LAST_TIMEOUT } else { PART_TIMEOUT };
        let content = self.mail[part].to_vec();
        let state = match self.put(&range, content, timeout).await {
            Err(e) if is_outage(&e) => {
                self.part = PART;
                self.ask_after(e).await?
            }
            answer => {
                let took = started.elapsed();
                if took < FAST {
                    self.part = MAX_PART.min(self.part * 2);
                } else if took > SLOW {
                    self.part = PART.max(self.part / 2);
                }
                answer?
            }
        };
        let arrived = match state {
            State::Whole(body) => return Ok(Some(body)),
            State::Partly(arrived) => arrived,
        };
        if arrived >= self.mail.len() {
            return Err(unexpected("Range"));
        }
        self.arrived = arrived;
        if arrived > self.furthest {
            self.furthest = arrived;
            self.progress = Instant::now();
        } else if self.progress.elapsed() >= PATIENCE {
            return Err(ProviderError::Reset);
        } else {
            sleep(PAUSE).await;
        }
        Ok(None)
    }

    /// Fragt nach dem Ausfall `e`, was Gmail hat, bis es antwortet oder die Geduld zu Ende ist.
    /// Weiß es nichts mehr davon, bleibt es bei `e`: Vielleicht kam die Mail noch an.
    async fn ask_after(&self, e: ProviderError) -> Result<State, ProviderError> {
        while self.progress.elapsed() < PATIENCE {
            sleep(PAUSE).await;
            match self.put("*", Vec::new(), PART_TIMEOUT).await {
                Ok(state) => return Ok(state),
                Err(again) if is_outage(&again) => {}
                Err(_) => break,
            }
        }
        Err(e)
    }

    /// Schickt den Teil `range` oder fragt ohne Inhalt, was schon da ist.
    async fn put(
        &self,
        range: &str,
        content: Vec<u8>,
        timeout: Duration,
    ) -> Result<State, ProviderError> {
        let url = self.session.clone().expect("begonnen");
        let request = self.client.login.http().put(url).timeout(timeout);
        let request = request
            .header(CONTENT_RANGE, format!("bytes {range}/{}", self.mail.len()))
            .header(CONTENT_LENGTH, content.len())
            .body(content);
        // Gezählt ist der Upload schon.
        let answer = self.client.exchange(0, request, INCOMPLETE).await?;
        if answer.status != INCOMPLETE {
            return Ok(State::Whole(answer.body));
        }
        // „bytes=0-1023“; ohne die Angabe ist nichts da.
        let Some(known) = answer.header(&RANGE) else {
            return Ok(State::Partly(0));
        };
        let end = known
            .strip_prefix("bytes=0-")
            .and_then(|end| end.parse().ok());
        let end: usize = end.ok_or_else(|| unexpected("Range"))?;
        Ok(State::Partly(end.saturating_add(1)))
    }

    /// Meldet den Upload an. Die Adresse für die Teile kommt aus der Antwort, doch das Token geht
    /// nur an die von Gmail.
    async fn begin(&self) -> Result<Url, ProviderError> {
        let request = self.request("resumable");
        let request = request
            .header(CONTENT_TYPE, "application/json; charset=UTF-8")
            .header("X-Upload-Content-Type", "message/rfc822")
            .header("X-Upload-Content-Length", self.mail.len())
            .body(self.about.clone());
        let answer = self.client.exchange(self.units, request, 200).await?;
        let gmail = self.client.login.gmail_url();
        let told = answer.header(&LOCATION).and_then(|at| gmail.join(at).ok());
        let told = told.ok_or_else(|| unexpected("Location"))?;
        let mut session = gmail.clone();
        session.set_path(told.path());
        session.set_query(told.query());
        Ok(session)
    }
}

/// Ob es nur an der Leitung oder am Server lag.
fn is_outage(e: &ProviderError) -> bool {
    matches!(e, ProviderError::Network(_) | ProviderError::Unavailable(_))
}

/// `header`: woran es liegt.
fn unexpected(header: &str) -> ProviderError {
    ProviderError::InvalidResponse(format!("Upload: {header}"))
}

/// Lehnt eine Mail ab, die Gmail zu groß wäre.
pub(super) fn require_fit(mail: &[u8]) -> Result<(), ProviderError> {
    if mail.len() > MAX_MAIL {
        let reason = texts::provider::over_gmail_limit(mail.len() as u64, MAX_MAIL as u64);
        return Err(ProviderError::Rejected(reason));
    }
    Ok(())
}

/// Trennt die beiden Teile; zufällig, damit es in keiner Mail steht.
fn boundary() -> String {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).expect("Zufall vom System");
    format!("daylane{:032x}", u128::from_be_bytes(bytes))
}

fn both(boundary: &str, about: &str, mail: &[u8]) -> Vec<u8> {
    let head = format!(
        "--{boundary}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n{about}\r\n\
         --{boundary}\r\nContent-Type: message/rfc822\r\n\r\n"
    );
    let tail = format!("\r\n--{boundary}--\r\n");
    [head.as_bytes(), mail, tail.as_bytes()].concat()
}
