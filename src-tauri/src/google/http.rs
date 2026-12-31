//! Anfragen an die Gmail API. Das Access-Token geht nur an ihre Adresse, siehe
//! [`GoogleConfig::gmail_url`](crate::auth::GoogleConfig).

use reqwest::header::RETRY_AFTER;
use serde::de::DeserializeOwned;

use super::GoogleClient;
use super::error::{Refusal, classify};
use crate::provider::ProviderError;

/// Was eine Anfrage kostet, siehe [`super::budget`].
pub(super) mod cost {
    pub const PROFILE: u32 = 1;
    pub const LABELS: u32 = 1;
    pub const HISTORY: u32 = 2;
    pub const LIST: u32 = 5;
    /// Nur Kopfzeilen; die ganze Mail kostet das Dreifache.
    pub const METADATA: u32 = 20;
    /// Nur ID und Labels; billiger als mit Kopfzeilen ist das nicht.
    pub const MINIMAL: u32 = 20;
}

impl GoogleClient {
    /// Fragt nach `users/me/…`. Lehnt Google das Token ab, holt es einmal ein neues.
    pub(super) async fn get<T: DeserializeOwned>(
        &self,
        units: u32,
        path: &[&str],
        query: &[(&str, &str)],
    ) -> Result<T, ProviderError> {
        let mut url = self.login.gmail_url().clone();
        url.path_segments_mut()
            .expect("die Gmail-Adresse ist eine http(s)-Adresse")
            .pop_if_empty()
            .extend(["gmail", "v1", "users", "me"])
            .extend(path);
        if !query.is_empty() {
            url.query_pairs_mut().extend_pairs(query);
        }
        let mut is_retry = false;
        loop {
            self.budget.spend(units).await;
            let token = self.login.access_token().await?;
            let request = self.login.http().get(url.clone()).bearer_auth(&token);
            let response = request.send().await.map_err(network)?;
            let status = response.status().as_u16();
            if status == 401 && !is_retry {
                self.login.invalidate(&token).await;
                is_retry = true;
                continue;
            }
            let retry_after = response.headers().get(RETRY_AFTER).cloned();
            let body = response.text().await.map_err(network)?;
            if (200..300).contains(&status) {
                self.budget.answered();
                return serde_json::from_str(&body)
                    .map_err(|e| ProviderError::InvalidResponse(e.to_string()));
            }
            let retry_after = retry_after.as_ref().and_then(|v| v.to_str().ok());
            return Err(match classify(status, retry_after, &body) {
                Refusal::Throttled(told) => ProviderError::Throttled {
                    retry_after: self.budget.throttled(told),
                },
                Refusal::Error(e) => e,
            });
        }
    }
}

fn network(e: reqwest::Error) -> ProviderError {
    ProviderError::Network(e.without_url().to_string())
}
