//! Anfragen an die Gmail API. Das Access-Token geht nur an ihre Adresse, siehe
//! [`GoogleConfig::gmail_url`](crate::auth::GoogleConfig).

use std::time::Duration;

use reqwest::RequestBuilder;
use reqwest::header::{HeaderMap, HeaderName, RETRY_AFTER};
use serde::Serialize;
use serde::de::DeserializeOwned;
use url::Url;

use super::GoogleClient;
use super::error::{Refusal, classify};
use crate::provider::ProviderError;

/// Frist für große Inhalte statt der kurzen für gewöhnliche Anfragen. Hängt die Leitung, endet es
/// schon früher (`auth::http_client`).
pub(super) const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(60 * 60);

/// Was eine Anfrage kostet, siehe [`super::budget`].
pub(super) mod cost {
    pub const PROFILE: u32 = 1;
    /// Alle Labels oder eines samt der Zahl seiner Mails.
    pub const LABELS: u32 = 1;
    pub const HISTORY: u32 = 2;
    pub const LIST: u32 = 5;
    /// Nur Kopfzeilen.
    pub const METADATA: u32 = 20;
    /// Die ganze Mail, mit oder ohne Anhänge.
    pub const FULL: u32 = 60;
    pub const ATTACHMENT: u32 = 20;
    /// Labels geben und nehmen.
    pub const MODIFY: u32 = 5;
    /// Nur ID und Labels; billiger als mit Kopfzeilen ist das nicht.
    pub const MINIMAL: u32 = 20;
    /// Ein Label anlegen, ändern oder löschen. Für `patch` nennt Google nichts; gerechnet ist es
    /// wie `update`.
    pub const CHANGE_LABEL: u32 = 5;
    pub const CREATE_DRAFT: u32 = 10;
    pub const UPDATE_DRAFT: u32 = 15;
    pub const DELETE_DRAFT: u32 = 10;
    pub const SEND: u32 = 100;
}

/// Eine Antwort, mit der die Anfrage gelang.
pub(super) struct Answer {
    pub status: u16,
    headers: HeaderMap,
    pub body: String,
}

impl Answer {
    pub fn is_success(&self) -> bool {
        (200..300).contains(&self.status)
    }

    pub fn header(&self, name: &HeaderName) -> Option<&str> {
        self.headers.get(name)?.to_str().ok()
    }
}

impl GoogleClient {
    /// Fragt nach `users/me/…`. Lehnt Google das Token ab, holt es einmal ein neues.
    pub(super) async fn get<T: DeserializeOwned>(
        &self,
        units: u32,
        path: &[&str],
        query: &[(&str, &str)],
    ) -> Result<T, ProviderError> {
        self.get_within(None, units, path, query).await
    }

    /// Wie `get`, auf Wunsch mit eigener Frist statt der des Clients.
    pub(super) async fn get_within<T: DeserializeOwned>(
        &self,
        timeout: Option<Duration>,
        units: u32,
        path: &[&str],
        query: &[(&str, &str)],
    ) -> Result<T, ProviderError> {
        let mut request = self.login.http().get(self.url(path, query));
        if let Some(timeout) = timeout {
            request = request.timeout(timeout);
        }
        self.send(units, request)
            .await
            .and_then(|body| parse(&body))
    }

    /// Schickt `body` an `users/me/…`, sonst wie `get`.
    pub(super) async fn post<T: DeserializeOwned>(
        &self,
        units: u32,
        path: &[&str],
        body: &impl Serialize,
    ) -> Result<T, ProviderError> {
        let request = self.login.http().post(self.url(path, &[])).json(body);
        self.send(units, request)
            .await
            .and_then(|body| parse(&body))
    }

    /// Ändert an `users/me/…` nur, was `body` nennt, sonst wie `get`.
    pub(super) async fn patch<T: DeserializeOwned>(
        &self,
        units: u32,
        path: &[&str],
        body: &impl Serialize,
    ) -> Result<T, ProviderError> {
        let request = self.login.http().patch(self.url(path, &[])).json(body);
        self.send(units, request)
            .await
            .and_then(|body| parse(&body))
    }

    /// Löscht `users/me/…`. Die Antwort ist leer.
    pub(super) async fn delete(&self, units: u32, path: &[&str]) -> Result<(), ProviderError> {
        let request = self.login.http().delete(self.url(path, &[]));
        self.send(units, request).await?;
        Ok(())
    }

    pub(super) fn url(&self, path: &[&str], query: &[(&str, &str)]) -> Url {
        self.url_below(&[], path, query)
    }

    /// Wie `url`, mit `prefix` vor dem Pfad.
    pub(super) fn url_below(&self, prefix: &[&str], path: &[&str], query: &[(&str, &str)]) -> Url {
        let mut url = self.login.gmail_url().clone();
        url.path_segments_mut()
            .expect("die Gmail-Adresse ist eine http(s)-Adresse")
            .pop_if_empty()
            .extend(prefix)
            .extend(["gmail", "v1", "users", "me"])
            .extend(path);
        if !query.is_empty() {
            url.query_pairs_mut().extend_pairs(query);
        }
        url
    }

    /// Schickt die Anfrage und liefert den Text der Antwort.
    pub(super) async fn send(
        &self,
        units: u32,
        request: RequestBuilder,
    ) -> Result<String, ProviderError> {
        Ok(self.exchange(units, request, 200).await?.body)
    }

    /// Wie `send`, mit der ganzen Antwort. Außer den üblichen gilt auch `accepted` als gelungen.
    pub(super) async fn exchange(
        &self,
        units: u32,
        request: RequestBuilder,
        accepted: u16,
    ) -> Result<Answer, ProviderError> {
        let answer = self.ask(units, request).await?;
        if answer.is_success() || answer.status == accepted {
            self.budget.answered();
            return Ok(answer);
        }
        let retry_after = answer.header(&RETRY_AFTER);
        Err(match classify(answer.status, retry_after, &answer.body) {
            Refusal::Throttled(told) => ProviderError::Throttled {
                retry_after: self.budget.throttled(told),
            },
            Refusal::Error(e) => e,
        })
    }

    /// Schickt die Anfrage, sobald das Limit es erlaubt, und liefert die Antwort, auch wenn Google
    /// sie ablehnt. Nach `Network` ist offen, ob sie ankam.
    pub(super) async fn ask(
        &self,
        units: u32,
        request: RequestBuilder,
    ) -> Result<Answer, ProviderError> {
        let mut is_retry = false;
        loop {
            self.budget.spend(units).await;
            let token = self.login.access_token().await?;
            // Der Inhalt liegt im Speicher, und die Kopie teilt ihn sich mit dem Original.
            let attempt = request.try_clone().expect("Inhalt im Speicher");
            let response = attempt.bearer_auth(&token).send().await.map_err(network)?;
            let status = response.status().as_u16();
            if status == 401 && !is_retry {
                self.login.invalidate(&token).await;
                is_retry = true;
                continue;
            }
            let headers = response.headers().clone();
            let body = response.text().await.map_err(network)?;
            return Ok(Answer {
                status,
                headers,
                body,
            });
        }
    }
}

pub(super) fn parse<T: DeserializeOwned>(body: &str) -> Result<T, ProviderError> {
    serde_json::from_str(body).map_err(|e| ProviderError::InvalidResponse(e.to_string()))
}

fn network(e: reqwest::Error) -> ProviderError {
    ProviderError::Network(e.without_url().to_string())
}
