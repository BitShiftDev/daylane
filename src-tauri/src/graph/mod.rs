//! Client für Microsoft Graph, hinter den Traits aus [`crate::provider`].
//!
//! Graph-eigene Formate (JSON, Delta-Links, Fehlercodes) bleiben in diesem Modul.

pub mod account;
pub mod drafts;
pub mod http;
pub mod json;
#[cfg(test)]
pub mod scripted;

use std::time::Duration;

use crate::provider::ProviderError;

/// Wartezeit bei Drosselung, wenn der Server keine `Retry-After`-Angabe macht.
const DEFAULT_RETRY_AFTER: Duration = Duration::from_secs(10);

/// Ordnet eine Fehlerantwort von Graph einem `ProviderError` zu.
///
/// `retry_after` ist der Wert des gleichnamigen Headers in Sekunden.
pub fn classify_error(status: u16, retry_after: Option<&str>, body: &str) -> ProviderError {
    let (code, message) = json::parse_error_body(body);
    let retry_after = retry_after
        .and_then(|v| v.trim().parse::<u64>().ok())
        .map(Duration::from_secs);
    let code_lower = code.to_ascii_lowercase();

    match status {
        410 => ProviderError::Reset,
        400 | 404 if code_lower.contains("syncstate") || code_lower == "resyncrequired" => {
            ProviderError::Reset
        }
        403 if code_lower == "errorsendasdenied" => ProviderError::SendAsDenied,
        429 => ProviderError::Throttled {
            retry_after: retry_after.unwrap_or(DEFAULT_RETRY_AFTER),
        },
        503 | 504 if retry_after.is_some() => ProviderError::Throttled {
            retry_after: retry_after.unwrap_or(DEFAULT_RETRY_AFTER),
        },
        _ => {
            let text = format!("HTTP {status} ({code}): {message}");
            match status {
                401 => ProviderError::Unauthorized(text),
                403 => ProviderError::Forbidden(text),
                404 => ProviderError::NotFound(text),
                409 => ProviderError::Conflict(text),
                502..=504 => ProviderError::Unavailable(text),
                // Mit 500 antwortet Graph auch bei einer einzelnen beschädigten Mail.
                408 | 500.. => ProviderError::Broken(text),
                _ => ProviderError::Rejected(text),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::tests_support::in_english;

    #[test]
    fn gone_means_reset() {
        assert!(matches!(
            classify_error(410, None, ""),
            ProviderError::Reset
        ));
    }

    #[test]
    fn invalid_sync_state_means_reset() {
        let body =
            r#"{"error":{"code":"SyncStateNotFound","message":"The sync state is invalid."}}"#;
        assert!(matches!(
            classify_error(400, None, body),
            ProviderError::Reset
        ));
    }

    #[test]
    fn throttling_uses_retry_after() {
        match classify_error(429, Some("7"), "") {
            ProviderError::Throttled { retry_after } => {
                assert_eq!(retry_after, Duration::from_secs(7))
            }
            other => panic!("erwartet Throttled, war {other:?}"),
        }
    }

    #[test]
    fn throttling_without_header_uses_default() {
        match classify_error(429, None, "") {
            ProviderError::Throttled { retry_after } => {
                assert_eq!(retry_after, DEFAULT_RETRY_AFTER)
            }
            other => panic!("erwartet Throttled, war {other:?}"),
        }
    }

    #[test]
    fn other_errors_keep_code_and_message() {
        let body = r#"{"error":{"code":"ErrorAccessDenied","message":"Access is denied."}}"#;
        match classify_error(403, None, body) {
            ProviderError::Forbidden(text) => {
                assert_eq!(text, "HTTP 403 (ErrorAccessDenied): Access is denied.");
            }
            other => panic!("erwartet Forbidden, war {other:?}"),
        }
    }

    #[test]
    fn every_status_has_a_kind() {
        use ProviderError::*;
        let kind = |status| classify_error(status, None, "");
        assert!(matches!(kind(401), Unauthorized(_)));
        assert!(matches!(kind(404), NotFound(_)));
        assert!(matches!(kind(409), Conflict(_)));
        for status in [302, 400, 405, 412, 422] {
            assert!(matches!(kind(status), Rejected(_)), "{status}");
        }
        for status in [408, 500, 501, 507] {
            assert!(matches!(kind(status), Broken(_)), "{status}");
        }
        for status in [502, 503, 504] {
            assert!(matches!(kind(status), Unavailable(_)), "{status}");
        }
    }

    #[test]
    fn errors_speak_the_language_of_the_app_but_not_those_from_microsoft() {
        let from_microsoft = classify_error(
            403,
            None,
            r#"{"error":{"code":"ErrorAccessDenied","message":"Zugriff verweigert."}}"#,
        );
        let invalid = json::parse_message(r#"{"id":"m-1"}"#).unwrap_err();
        assert_eq!(invalid.to_string(), "Unerwartete Antwort: Mail ohne Ordner");

        let _english = in_english();
        assert_eq!(
            from_microsoft.to_string(),
            "HTTP 403 (ErrorAccessDenied): Zugriff verweigert."
        );
        let invalid = json::parse_message(r#"{"id":"m-1"}"#).unwrap_err();
        assert_eq!(
            invalid.to_string(),
            "Unexpected response: Message without a folder"
        );
        assert_eq!(
            classify_error(429, Some("7"), "").to_string(),
            "Slowed down by the server, trying again in 7s"
        );
        assert_eq!(
            ProviderError::Network("offline".into()).to_string(),
            "Network error: offline"
        );
    }
}
