//! Abwesenheitsnotiz: lesen, einstellen und die Zustimmung dafür einholen.
//!
//! Sie liegt nur beim Anbieter, denn er verschickt die Antworten auch, wenn
//! Daylane nicht läuft. Deshalb gibt es hier keine Kopie und keine Outbox:
//! Ohne Verbindung schlägt das Speichern fehl, statt später unbemerkt zu gelten.

use tauri::{AppHandle, State};

use super::{AppState, CommandError, CommandResult, ErrorKind, browser};
use crate::auth;
use crate::civil::parse_utc;
use crate::db;
use crate::model::{AutoReply, AutoReplyMode};
use crate::provider::AutoReplyProvider;
use crate::texts;

/// Die Notiz, wie sie gerade beim Anbieter steht. Hat noch niemand
/// zugestimmt, schlägt das mit `ConsentRequired` fehl.
#[tauri::command]
pub async fn auto_reply(
    state: State<'_, AppState>,
    account_id: String,
) -> CommandResult<AutoReply> {
    let account = state.capable(&account_id, |c| c.auto_reply)?;
    account
        .sign_out_signal
        .run(async { Ok(account.auto_replies()?.auto_reply().await?) })
        .await
}

/// Stellt die Notiz ein und liefert, was danach gilt.
#[tauri::command]
pub async fn save_auto_reply(
    state: State<'_, AppState>,
    account_id: String,
    reply: AutoReply,
) -> CommandResult<AutoReply> {
    validate(&reply)?;
    let account = state.capable(&account_id, |c| c.auto_reply)?;
    account
        .sign_out_signal
        .run(async { Ok(account.auto_replies()?.set_auto_reply(&reply).await?) })
        .await
}

/// Öffnet Microsofts Seite für die Zustimmung und wartet auf die Rückkehr;
/// `cancel_sign_in` bricht ab.
#[tauri::command]
pub async fn allow_auto_reply(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
) -> CommandResult<()> {
    let account = state.capable(&account_id, |c| c.auto_reply)?;
    let session = account.microsoft_session()?;
    let email = db::own_address(&state.db, account.id()).await?;
    state
        .in_browser(Some(account.id()), async move {
            session
                .allow(
                    auth::Extra::MailboxSettings,
                    &email,
                    browser(app),
                    auth::SIGN_IN_TIMEOUT,
                )
                .await
        })
        .await
}

fn validate(reply: &AutoReply) -> CommandResult<()> {
    if reply.mode != AutoReplyMode::Scheduled {
        return Ok(());
    }
    let time = |value: &Option<String>| value.as_deref().and_then(parse_utc);
    match (time(&reply.start), time(&reply.end)) {
        (Some(start), Some(end)) if start < end => Ok(()),
        (Some(_), Some(_)) => Err(CommandError::new(
            ErrorKind::Invalid,
            texts::mail::reply_end_before_start(),
        )),
        _ => Err(CommandError::new(
            ErrorKind::Invalid,
            texts::mail::reply_times_missing(),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::AutoReplyAudience;

    fn reply(mode: AutoReplyMode, start: Option<&str>, end: Option<&str>) -> AutoReply {
        AutoReply {
            mode,
            start: start.map(Into::into),
            end: end.map(Into::into),
            internal_message: String::new(),
            external_message: String::new(),
            external_audience: AutoReplyAudience::All,
        }
    }

    #[test]
    fn schedule_needs_start_before_end() {
        let (early, late) = ("2026-12-24T11:00:00Z", "2027-01-04T07:00:00Z");
        let scheduled = |start, end| validate(&reply(AutoReplyMode::Scheduled, start, end));
        assert!(scheduled(Some(early), Some(late)).is_ok());
        for (start, end) in [
            (Some(late), Some(early)),
            (Some(early), Some(early)),
            (Some(early), None),
            (Some("morgen"), Some(late)),
        ] {
            let error = scheduled(start, end).unwrap_err();
            assert_eq!(error.kind, ErrorKind::Invalid, "{start:?} {end:?}");
        }
        assert!(validate(&reply(AutoReplyMode::Always, None, None)).is_ok());
    }
}
