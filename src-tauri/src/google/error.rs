//! Fehlerantworten von Gmail.

use std::time::Duration;

use jiff::Timestamp;
use mail_parser::DateTime;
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

/// Warum auf die Anfrage zum Senden keine Zusage kam.
#[derive(Debug)]
pub(super) enum NotSent {
    /// Vielleicht ging die Mail trotzdem hinaus.
    Open(ProviderError),
    /// Den Entwurf gibt es nicht.
    Gone,
    /// Vorerst nimmt Gmail keine Mails mehr an; wie lange, sagt es nicht immer. Alles andere geht
    /// weiter.
    Limited(Option<Duration>),
    Refused(ProviderError),
}

/// Was eine Fehlerantwort auf die Anfrage zum Senden bedeutet. `now`: Sekunden seit 1970.
pub(super) fn classify_send(
    status: u16,
    retry_after: Option<&str>,
    body: &str,
    now: i64,
) -> NotSent {
    let Details {
        message,
        errors,
        details,
    } = serde_json::from_str::<Body>(body).unwrap_or_default().error;
    let mut reasons = errors.iter().chain(&details).map(|r| r.reason.as_str());
    let mut has = |name: &str| reasons.any(|reason| reason == name);
    let refusal = match classify(status, retry_after, body) {
        Refusal::Throttled(told) => {
            let told = told.or_else(|| wait_until(retry_after.unwrap_or_default(), now));
            return NotSent::Limited(told.or_else(|| wait_until(&message, now)));
        }
        Refusal::Error(e) => e,
    };
    match status {
        404 => NotSent::Gone,
        403 if has("dailyLimitExceeded") => NotSent::Limited(wait_until(&message, now)),
        // Auch wenn mehrere Entwürfe zugleich hinausgehen sollen; dann hilft es zu warten.
        400 if has("failedPrecondition") => {
            NotSent::Refused(ProviderError::Declined(refusal.to_string()))
        }
        400..500 if status != 408 => NotSent::Refused(refusal),
        // Dass sie nicht hinausging, heißt nur eine Ablehnung.
        _ => NotSent::Open(ProviderError::Unavailable(refusal.to_string())),
    }
}

/// Wie lange es bis zu dem Zeitpunkt dauert, der in `text` steht. Gmail schreibt ihn in die
/// Meldung: „User-rate limit exceeded. Retry after 2026-12-25T17:36:33.075Z (Mail sending)“. Im
/// Header stünde er wie in einer Mail.
fn wait_until(text: &str, now: i64) -> Option<Duration> {
    let words = text.split_whitespace();
    let at = words.map(|word| word.trim_end_matches(['.', ',', ')']));
    let at = at.filter_map(|word| word.parse::<Timestamp>().ok()).next();
    let at = at.map(|at| at.as_millisecond().div_euclid(1_000) + 1);
    let at = at.or_else(|| Some(DateTime::parse_rfc822(text)?.to_timestamp()))?;
    u64::try_from(at - now).ok().map(Duration::from_secs)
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

    const NOW: i64 = 1_798_189_200; // 2026-12-25T09:00:00Z

    fn refused(status: u16, reason: &str, message: &str, header: Option<&str>) -> NotSent {
        let body = json!({ "error": {
            "code": status,
            "message": message,
            "errors": [{ "domain": "usageLimits", "reason": reason, "message": message }],
        }});
        classify_send(status, header, &body.to_string(), NOW)
    }

    #[test]
    fn a_sending_limit_says_when_it_ends() {
        let limit = |message, header| match refused(429, "rateLimitExceeded", message, header) {
            NotSent::Limited(told) => told.map(|told| told.as_secs()),
            other => panic!("{other:?}"),
        };
        let told = "User-rate limit exceeded.  Retry after 2026-12-25T12:30:05.075Z (Mail sending)";
        let hours = 3 * 3_600 + 30 * 60 + 6;
        assert_eq!(limit(told, None), Some(hours));
        assert_eq!(
            limit("Retry after 2026-12-25T12:30:05Z.", None),
            Some(hours)
        );
        assert_eq!(limit(told, Some("60")), Some(60));
        let header = Some("Fri, 25 Dec 2026 10:00:00 GMT");
        assert_eq!(limit("Zu viel", header), Some(3_600));
        for untold in [
            "Too many concurrent requests for user",
            "Retry after 2026-12-25T08:59:00.000Z",
            "",
        ] {
            assert_eq!(limit(untold, None), None, "{untold}");
        }
        for reason in ["userRateLimitExceeded", "dailyLimitExceeded"] {
            let limit = refused(403, reason, told, None);
            assert!(
                matches!(limit, NotSent::Limited(Some(told)) if told.as_secs() == hours),
                "{limit:?}"
            );
        }
    }

    #[test]
    fn only_a_refusal_means_nothing_was_sent() {
        for status in [302, 408, 500, 502, 503, 504] {
            let open = refused(status, "backendError", "", None);
            assert!(
                matches!(open, NotSent::Open(ProviderError::Unavailable(_))),
                "{status}"
            );
        }
        let kind = |status, reason| match refused(status, reason, "", None) {
            NotSent::Refused(e) => e,
            other => panic!("{status} {other:?}"),
        };
        assert!(matches!(
            kind(400, "invalidArgument"),
            ProviderError::Rejected(_)
        ));
        assert!(matches!(
            kind(400, "failedPrecondition"),
            ProviderError::Declined(_)
        ));
        assert!(matches!(
            kind(401, "authError"),
            ProviderError::Unauthorized(_)
        ));
        assert!(matches!(
            kind(403, "forbidden"),
            ProviderError::Forbidden(_)
        ));
        assert!(matches!(refused(404, "notFound", "", None), NotSent::Gone));
    }
}
