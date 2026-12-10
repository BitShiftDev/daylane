//! Client für Microsoft Graph und der Trait `Provider`, hinter dem später IMAP und CalDAV Platz finden.
//!
//! Die Sync-Engine kennt nur `Provider`. Graph-eigene Formate (JSON, Delta-Links,
//! Fehlercodes) bleiben in diesem Modul.

pub mod http;
pub mod json;
#[cfg(test)]
pub mod scripted;

use std::future::Future;
use std::time::Duration;

use crate::model::{MailFolder, Message, MessageBody, Page};

/// Wartezeit bei Drosselung, wenn der Server keine `Retry-After`-Angabe macht.
const DEFAULT_RETRY_AFTER: Duration = Duration::from_secs(10);

#[derive(Debug, thiserror::Error)]
pub enum ProviderError {
    /// Der gespeicherte Abgleichstand gilt nicht mehr; der Bestand muss neu geladen werden.
    #[error("Abgleichstand ungültig, Neuabgleich nötig")]
    Reset,
    /// Zu viele Anfragen; frühestens nach `retry_after` erneut versuchen.
    #[error("Vom Server gedrosselt, neuer Versuch in {retry_after:?}")]
    Throttled { retry_after: Duration },
    #[error("HTTP {status} ({code}): {message}")]
    Http {
        status: u16,
        code: String,
        message: String,
    },
    #[error("Unerwartete Antwort: {0}")]
    InvalidResponse(String),
    /// Kein gültiges Token; meist ist eine neue Anmeldung nötig.
    #[error(transparent)]
    Auth(#[from] crate::auth::AuthError),
    #[error("Netzwerkfehler: {0}")]
    Network(String),
}

/// Quelle für Delta-Abgleiche.
///
/// `cursor` ist beim ersten Lauf `None`, danach unverändert der `Next`-Wert der
/// vorigen Seite bzw. des vorigen Laufs. Der Aufrufer interpretiert ihn nicht.
pub trait Provider: Sync {
    fn mail_folders_delta(
        &self,
        cursor: Option<&str>,
    ) -> impl Future<Output = Result<Page<MailFolder>, ProviderError>> + Send;

    fn messages_delta(
        &self,
        folder_id: &str,
        cursor: Option<&str>,
    ) -> impl Future<Output = Result<Page<Message>, ProviderError>> + Send;

    /// ID eines Standardordners wie `inbox` oder `sentitems`; `None`, wenn es
    /// ihn im Postfach nicht gibt (z. B. kein Archiv).
    fn well_known_folder_id(
        &self,
        name: &str,
    ) -> impl Future<Output = Result<Option<String>, ProviderError>> + Send;

    /// Text einer Mail; `None`, wenn es die Mail beim Anbieter nicht mehr gibt.
    fn message_body(
        &self,
        message_id: &str,
    ) -> impl Future<Output = Result<Option<MessageBody>, ProviderError>> + Send;
}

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
        429 => ProviderError::Throttled {
            retry_after: retry_after.unwrap_or(DEFAULT_RETRY_AFTER),
        },
        503 | 504 if retry_after.is_some() => ProviderError::Throttled {
            retry_after: retry_after.unwrap_or(DEFAULT_RETRY_AFTER),
        },
        _ => ProviderError::Http {
            status,
            code,
            message,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
            ProviderError::Http {
                status,
                code,
                message,
            } => {
                assert_eq!(
                    (status, code.as_str(), message.as_str()),
                    (403, "ErrorAccessDenied", "Access is denied.")
                );
            }
            other => panic!("erwartet Http, war {other:?}"),
        }
    }
}
