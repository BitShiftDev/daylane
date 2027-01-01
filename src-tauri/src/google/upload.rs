//! Fertige Mails zu Gmail hochladen: in einer Anfrage erst die Angaben dazu als JSON, dann die
//! Mail.
//!
//! Für große Mails empfiehlt Google einen Upload, der sich fortsetzen lässt. Nötig ist er nicht:
//! Hochgeladen ist noch nichts gesendet, ein abgebrochener Versuch beginnt also einfach von vorn.

use reqwest::Method;
use reqwest::header::CONTENT_TYPE;
use serde::Serialize;
use serde::de::DeserializeOwned;

use super::GoogleClient;
use super::http::{TRANSFER_TIMEOUT, parse};
use crate::provider::ProviderError;
use crate::texts;

/// So groß darf eine fertige Mail höchstens sein.
pub(crate) const MAX_MAIL: usize = 36_700_160;

impl GoogleClient {
    /// Lädt `mail` samt den Angaben `about` zu `users/me/…` hoch, sonst wie `post`. Ist sie zu
    /// groß, geht nichts hinaus.
    pub(crate) async fn upload<T: DeserializeOwned>(
        &self,
        method: Method,
        units: u32,
        path: &[&str],
        about: &impl Serialize,
        mail: &[u8],
    ) -> Result<T, ProviderError> {
        require_fit(mail)?;
        let url = self.url_below(&["upload"], path, &[("uploadType", "multipart")]);
        let boundary = boundary();
        let request = self.login.uploads().request(method, url);
        let request = request
            .timeout(TRANSFER_TIMEOUT)
            .header(
                CONTENT_TYPE,
                format!("multipart/related; boundary={boundary}"),
            )
            .body(both(&boundary, about, mail));
        self.send(units, request)
            .await
            .and_then(|body| parse(&body))
    }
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

fn both(boundary: &str, about: &impl Serialize, mail: &[u8]) -> Vec<u8> {
    let about = serde_json::to_string(about).expect("Angaben mit festen Feldern");
    let head = format!(
        "--{boundary}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n{about}\r\n\
         --{boundary}\r\nContent-Type: message/rfc822\r\n\r\n"
    );
    let tail = format!("\r\n--{boundary}--\r\n");
    [head.as_bytes(), mail, tail.as_bytes()].concat()
}
