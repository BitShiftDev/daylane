//! Fehlerantworten von Gmail.

use std::time::Duration;

use serde::Deserialize;

use crate::auth::AuthError;
use crate::provider::ProviderError;
use crate::texts;

/// Was eine Fehlerantwort bedeutet.
#[derive(Debug)]
pub(super) enum Refusal {
    /// Zu viele Anfragen; wie lange zu warten ist, sagt Google nicht immer.
    Throttled(Option<Duration>),
    Error(ProviderError),
}

#[derive(Deserialize, Default)]
struct Body {
    #[serde(default)]
    error: Details,
}

#[derive(Deserialize, Default)]
struct Details {
    #[serde(default)]
    message: String,
    #[serde(default)]
    errors: Vec<Reason>,
    #[serde(default)]
    details: Vec<Reason>,
}

#[derive(Deserialize)]
struct Reason {
    #[serde(default)]
    reason: String,
}

/// `retry_after` ist der Wert des gleichnamigen Headers in Sekunden.
pub(super) fn classify(status: u16, retry_after: Option<&str>, body: &str) -> Refusal {
    let Details {
        message,
        errors,
        details,
    } = serde_json::from_str::<Body>(body).unwrap_or_default().error;
    // Den Grund nennt Google an zwei Stellen, in alter und in neuer Schreibweise.
    let reasons: Vec<&str> = errors
        .iter()
        .chain(&details)
        .map(|r| r.reason.as_str())
        .filter(|reason| !reason.is_empty())
        .collect();
    let has = |names: &[&str]| reasons.iter().any(|reason| names.contains(reason));

    let is_rate_limit = has(&[
        "rateLimitExceeded",
        "userRateLimitExceeded",
        "RATE_LIMIT_EXCEEDED",
    ]);
    if status == 429 || (status == 403 && is_rate_limit) {
        let told = retry_after.and_then(|v| v.trim().parse().ok());
        return Refusal::Throttled(told.map(Duration::from_secs));
    }
    let reason = reasons.first().copied().unwrap_or_default();
    let text = format!("HTTP {status} ({reason}): {message}");
    Refusal::Error(match status {
        401 => ProviderError::Unauthorized(text),
        403 if has(&["domainPolicy"]) => AuthError::GoogleBlockedByAdmin.into(),
        403 if has(&["accessNotConfigured", "SERVICE_DISABLED"]) => {
            ProviderError::Forbidden(texts::provider::gmail_api_disabled().to_owned())
        }
        403 if has(&["dailyLimitExceeded"]) => ProviderError::Unavailable(text),
        403 => ProviderError::Forbidden(text),
        404 => ProviderError::NotFound(text),
        409 => ProviderError::Conflict(text),
        // Ein Upload in Teilen, den Gmail nicht mehr kennt; der nächste beginnt von vorn.
        410 => ProviderError::Reset,
        // Weniger als üblich erlaubt etwa ein Admin.
        413 => ProviderError::Rejected(texts::provider::too_large_for_gmail().to_owned()),
        408 | 500.. => ProviderError::Unavailable(text),
        _ => ProviderError::Rejected(text),
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn error(status: u16, reason: &str) -> Refusal {
        let body = json!({ "error": {
            "code": status,
            "message": "Aus der Antwort",
            "errors": [{ "domain": "global", "reason": reason, "message": "Aus der Antwort" }],
        }});
        classify(status, None, &body.to_string())
    }

    #[test]
    fn every_answer_has_a_meaning() {
        use ProviderError::*;
        for (status, reason) in [
            (429, "rateLimitExceeded"),
            (429, ""),
            (403, "rateLimitExceeded"),
            (403, "userRateLimitExceeded"),
        ] {
            let refusal = error(status, reason);
            assert!(matches!(refusal, Refusal::Throttled(None)), "{refusal:?}");
        }
        let kind = |status, reason| match error(status, reason) {
            Refusal::Error(e) => e,
            other => panic!("{other:?}"),
        };
        assert!(matches!(kind(401, "authError"), Unauthorized(_)));
        assert!(matches!(
            kind(403, "domainPolicy"),
            Auth(AuthError::GoogleBlockedByAdmin)
        ));
        assert!(matches!(kind(403, "dailyLimitExceeded"), Unavailable(_)));
        assert!(matches!(kind(403, "insufficientPermissions"), Forbidden(_)));
        assert!(matches!(kind(404, "notFound"), NotFound(_)));
        assert!(matches!(kind(409, "aborted"), Conflict(_)));
        assert!(matches!(kind(410, "backendError"), Reset));
        assert!(matches!(kind(400, "invalidArgument"), Rejected(_)));
        assert!(matches!(kind(413, "uploadTooLarge"), Rejected(_)));
        for status in [500, 502, 503, 504] {
            assert!(matches!(kind(status, "backendError"), Unavailable(_)));
        }
        assert_eq!(
            kind(404, "notFound").to_string(),
            "HTTP 404 (notFound): Aus der Antwort"
        );
    }

    #[test]
    fn a_disabled_api_says_what_to_do() {
        let new_style = json!({ "error": {
            "code": 403,
            "message": "Gmail API has not been used in project 1 before or it is disabled.",
            "status": "PERMISSION_DENIED",
            "details": [
                { "@type": "type.googleapis.com/google.rpc.Help" },
                { "@type": "type.googleapis.com/google.rpc.ErrorInfo", "reason": "SERVICE_DISABLED" },
            ],
        }});
        for refusal in [
            error(403, "accessNotConfigured"),
            classify(403, None, &new_style.to_string()),
        ] {
            let Refusal::Error(ProviderError::Forbidden(text)) = refusal else {
                panic!("{refusal:?}");
            };
            assert_eq!(text, texts::provider::gmail_api_disabled());
        }
    }

    #[test]
    fn waits_as_long_as_google_says() {
        let told = |value| match classify(429, Some(value), "kein JSON") {
            Refusal::Throttled(told) => told,
            other => panic!("{other:?}"),
        };
        assert_eq!(told(" 7 "), Some(Duration::from_secs(7)));
        assert_eq!(told("bald"), None);
    }
}
