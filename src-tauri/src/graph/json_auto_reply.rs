//! Abwesenheitsnotiz (`automaticRepliesSetting`) aus und nach Graph-JSON.

use serde::Deserialize;
use serde_json::{Value, json};

use super::calendar::{GraphDateTime, utc_time};
use super::invalid;
use crate::graph::ProviderError;
use crate::model::{AutoReply, AutoReplyAudience, AutoReplyMode};
use crate::texts;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GraphAutoReply {
    status: String,
    external_audience: Option<String>,
    scheduled_start_date_time: Option<GraphDateTime>,
    scheduled_end_date_time: Option<GraphDateTime>,
    internal_reply_message: Option<String>,
    external_reply_message: Option<String>,
}

/// Antwort auf `GET /me/mailboxSettings/automaticRepliesSetting`.
pub fn parse_auto_reply(body: &str) -> Result<AutoReply, ProviderError> {
    auto_reply(serde_json::from_str(body).map_err(invalid)?)
}

/// Antwort auf `PATCH /me/mailboxSettings`.
pub fn parse_mailbox_auto_reply(body: &str) -> Result<AutoReply, ProviderError> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct MailboxSettings {
        automatic_replies_setting: GraphAutoReply,
    }
    let settings: MailboxSettings = serde_json::from_str(body).map_err(invalid)?;
    auto_reply(settings.automatic_replies_setting)
}

/// Graph schreibt die Aufzählungen je nach Antwort groß oder klein.
fn auto_reply(reply: GraphAutoReply) -> Result<AutoReply, ProviderError> {
    let mode = match reply.status.to_ascii_lowercase().as_str() {
        "disabled" => AutoReplyMode::Off,
        "alwaysenabled" => AutoReplyMode::Always,
        "scheduled" => AutoReplyMode::Scheduled,
        other => {
            return Err(ProviderError::InvalidResponse(
                texts::provider::unknown_auto_reply(other),
            ));
        }
    };
    let audience = reply.external_audience.unwrap_or_default();
    let external_audience = match audience.to_ascii_lowercase().as_str() {
        "all" => AutoReplyAudience::All,
        "contactsonly" => AutoReplyAudience::Contacts,
        _ => AutoReplyAudience::None,
    };
    // Ohne Zeitplan stehen hier nur Vorgaben des Servers.
    let time = |value: Option<GraphDateTime>| match mode {
        AutoReplyMode::Scheduled => value.map(utc_time).transpose(),
        _ => Ok(None),
    };
    Ok(AutoReply {
        mode,
        start: time(reply.scheduled_start_date_time)?,
        end: time(reply.scheduled_end_date_time)?,
        internal_message: reply.internal_reply_message.unwrap_or_default(),
        external_message: reply.external_reply_message.unwrap_or_default(),
        external_audience,
    })
}

/// Inhalt für `PATCH /me/mailboxSettings`. Andere Einstellungen des Postfachs
/// kommen darin nicht vor und bleiben deshalb, wie sie sind.
pub fn auto_reply_payload(reply: &AutoReply) -> Value {
    let mut setting = json!({
        "status": match reply.mode {
            AutoReplyMode::Off => "disabled",
            AutoReplyMode::Always => "alwaysEnabled",
            AutoReplyMode::Scheduled => "scheduled",
        },
        "externalAudience": match reply.external_audience {
            AutoReplyAudience::None => "none",
            AutoReplyAudience::Contacts => "contactsOnly",
            AutoReplyAudience::All => "all",
        },
        "internalReplyMessage": reply.internal_message,
        "externalReplyMessage": reply.external_message,
    });
    if reply.mode == AutoReplyMode::Scheduled {
        for (name, time) in [
            ("scheduledStartDateTime", &reply.start),
            ("scheduledEndDateTime", &reply.end),
        ] {
            if let Some(time) = time {
                setting[name] = json!({
                    "dateTime": time.trim_end_matches('Z'),
                    "timeZone": "UTC",
                });
            }
        }
    }
    json!({ "automaticRepliesSetting": setting })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_scheduled_reply_in_either_spelling() {
        for (status, audience) in [("Scheduled", "ContactsOnly"), ("scheduled", "contactsOnly")] {
            let body = json!({
                "status": status,
                "externalAudience": audience,
                "scheduledStartDateTime": { "dateTime": "2026-12-24T11:00:00.0000000", "timeZone": "UTC" },
                "scheduledEndDateTime": { "dateTime": "2027-01-04T07:00:00.0000000", "timeZone": "UTC" },
                "internalReplyMessage": "<p>Bin weg</p>",
                "externalReplyMessage": null,
            });
            let reply = parse_auto_reply(&body.to_string()).unwrap();
            assert_eq!(reply.mode, AutoReplyMode::Scheduled);
            assert_eq!(reply.external_audience, AutoReplyAudience::Contacts);
            assert_eq!(reply.start.as_deref(), Some("2026-12-24T11:00:00Z"));
            assert_eq!(reply.end.as_deref(), Some("2027-01-04T07:00:00Z"));
            assert_eq!(reply.internal_message, "<p>Bin weg</p>");
            assert_eq!(reply.external_message, "");
        }
    }

    #[test]
    fn ignores_times_without_schedule() {
        let body = json!({
            "status": "disabled",
            "externalAudience": "all",
            "scheduledStartDateTime": { "dateTime": "2016-03-14T07:00:00", "timeZone": "Pacific Standard Time" },
        });
        let reply = parse_auto_reply(&body.to_string()).unwrap();
        assert_eq!((reply.start, reply.end), (None, None));
    }

    #[test]
    fn rejects_unknown_status() {
        assert!(parse_auto_reply(r#"{"status":"paused"}"#).is_err());
    }

    #[test]
    fn sends_times_only_with_schedule() {
        let mut reply = AutoReply {
            mode: AutoReplyMode::Always,
            start: Some("2026-12-24T11:00:00Z".into()),
            end: Some("2027-01-04T07:00:00Z".into()),
            internal_message: "a".into(),
            external_message: "b".into(),
            external_audience: AutoReplyAudience::None,
        };
        let always = auto_reply_payload(&reply);
        assert!(
            always["automaticRepliesSetting"]
                .get("scheduledStartDateTime")
                .is_none()
        );
        reply.mode = AutoReplyMode::Scheduled;
        assert_eq!(
            auto_reply_payload(&reply),
            json!({ "automaticRepliesSetting": {
                "status": "scheduled",
                "externalAudience": "none",
                "internalReplyMessage": "a",
                "externalReplyMessage": "b",
                "scheduledStartDateTime": { "dateTime": "2026-12-24T11:00:00", "timeZone": "UTC" },
                "scheduledEndDateTime": { "dateTime": "2027-01-04T07:00:00", "timeZone": "UTC" },
            }})
        );
    }
}
