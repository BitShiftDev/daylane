//! Bedenkzeit nach „Senden“ und Senden zu einem festen Zeitpunkt; gesendet
//! wird in `background/send_later.rs`.
//!
//! Beides ist eine Mail in der Outbox, deren erster Versuch in der Zukunft
//! liegt. Bis dahin lässt sie sich zurückholen und ist dann wieder ein Entwurf.
//! Gesendet wird nur, solange Daylane läuft; was bei geschlossener App fällig
//! wurde, geht beim nächsten Start hinaus.

use tauri::State;

use super::drafts::detail;
use super::{AppState, CommandError, CommandResult, DraftDetail, ErrorKind};
use crate::civil::{format_wall, parse_utc};
use crate::db;
use crate::texts;

/// Wann eine Mail hinausgeht, wie es die Outbox speichert; `None` heißt sofort.
pub(super) fn send_time(
    send_at: Option<&str>,
    delay_secs: u32,
    now: i64,
) -> CommandResult<Option<String>> {
    let at = match send_at {
        Some(value) => {
            let at = parse_utc(value).ok_or_else(|| {
                CommandError::new(ErrorKind::Invalid, texts::mail::send_time_invalid())
            })?;
            if at <= now {
                return Err(CommandError::new(
                    ErrorKind::Invalid,
                    texts::mail::send_time_past(),
                ));
            }
            at
        }
        None if delay_secs == 0 => return Ok(None),
        None => now + i64::from(delay_secs),
    };
    Ok(Some(format!("{}.000Z", format_wall(at))))
}

/// Holt eine Mail zurück, die noch auf ihren Zeitpunkt wartet; sie ist danach
/// wieder ein Entwurf.
#[tauri::command]
pub async fn recall_outbox_item(
    state: State<'_, AppState>,
    account_id: String,
    id: String,
) -> CommandResult<DraftDetail> {
    let account = state.account(&account_id)?;
    let account_id = account.id();
    let too_late = || CommandError::new(ErrorKind::Invalid, texts::mail::already_sending());
    if !db::recall_outbox(&state.db, account_id, &id).await? {
        return Err(too_late());
    }
    let entry = db::get_outbox(&state.db, account_id, &id)
        .await?
        .ok_or_else(too_late)?;
    detail(&state, account_id, entry, false).await
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_798_019_245; // 2026-12-23T09:47:25Z

    #[test]
    fn delay_counts_from_now_and_zero_sends_at_once() {
        assert_eq!(send_time(None, 0, NOW).unwrap(), None);
        assert_eq!(
            send_time(None, 10, NOW).unwrap().as_deref(),
            Some("2026-12-23T09:47:35.000Z")
        );
    }

    #[test]
    fn fixed_time_goes_before_delay_and_must_be_ahead() {
        assert_eq!(
            send_time(Some("2026-12-24T07:00:00Z"), 10, NOW)
                .unwrap()
                .as_deref(),
            Some("2026-12-24T07:00:00.000Z")
        );
        for bad in ["2026-12-23T09:47:25Z", "2025-01-01T00:00:00Z", "morgen"] {
            let error = send_time(Some(bad), 0, NOW).unwrap_err();
            assert_eq!(error.kind, ErrorKind::Invalid, "{bad}");
        }
    }
}
