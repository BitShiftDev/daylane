//! Bedenkzeit nach „Senden“ und Senden zu einem festen Zeitpunkt.
//!
//! Beides ist eine Mail in der Outbox, deren erster Versuch in der Zukunft
//! liegt. Bis dahin lässt sie sich zurückholen und ist dann wieder ein Entwurf.
//! Gesendet wird nur, solange Daylane läuft; was bei geschlossener App fällig
//! wurde, geht beim nächsten Start hinaus.

use std::time::Duration;

use tauri::{AppHandle, Manager, State};

use super::drafts::detail;
use super::{AppState, CommandError, CommandResult, DraftDetail, ErrorKind, process_outbox};
use crate::civil::{format_wall, parse_utc};
use crate::db;
use crate::settings::MAX_SEND_DELAY_SECS;

/// So oft wird mindestens nachgesehen: Im Ruhezustand des Rechners bleibt die
/// Uhr stehen, nach der sich ein langes Warten richtet.
const TICK: Duration = Duration::from_secs(30);

/// So lange hält eine Mail in der Bedenkzeit das Beenden höchstens auf.
const FLUSH_TIMEOUT: Duration = Duration::from_secs(20);

/// Wann eine Mail hinausgeht, wie es die Outbox speichert; `None` heißt sofort.
pub(super) fn send_time(
    send_at: Option<&str>,
    delay_secs: u32,
    now: i64,
) -> CommandResult<Option<String>> {
    let at = match send_at {
        Some(value) => {
            let at = parse_utc(value)
                .ok_or_else(|| CommandError::new(ErrorKind::Invalid, "Ungültiger Zeitpunkt"))?;
            if at <= now {
                return Err(CommandError::new(
                    ErrorKind::Invalid,
                    "Dieser Zeitpunkt ist schon vorbei.",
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
    id: String,
) -> CommandResult<DraftDetail> {
    let session = state.session().await?;
    let account_id = session.account_id();
    let too_late = || {
        CommandError::new(
            ErrorKind::NotFound,
            "Die Mail ist schon unterwegs und lässt sich nicht mehr zurückholen.",
        )
    };
    if !db::recall_outbox(&state.db, account_id, &id).await? {
        return Err(too_late());
    }
    let entry = db::get_outbox(&state.db, account_id, &id)
        .await?
        .ok_or_else(too_late)?;
    detail(&state, account_id, entry, false).await
}

/// Sendet Mails, sobald ihr Zeitpunkt da ist, solange die App läuft. Alles
/// andere in der Outbox (Entwürfe, erneute Versuche) übernimmt der Abruf.
pub async fn send_scheduled(app: AppHandle) {
    let state = app.state::<AppState>();
    loop {
        if state.next_send_in().await.is_some_and(|secs| secs <= 0.0) {
            process_outbox(&app).await;
        }
        // Was trotzdem noch fällig ist, etwa abgemeldet, wartet eine Runde.
        let wait = state
            .next_send_in()
            .await
            .filter(|secs| *secs > 0.0)
            .map_or(TICK, |secs| Duration::from_secs_f64(secs).min(TICK));
        tokio::select! {
            () = tokio::time::sleep(wait) => {}
            () = state.outbox_scheduled.notified() => {}
        }
    }
}

impl AppState {
    async fn next_send_in(&self) -> Option<f64> {
        let session = self.session().await.ok()?;
        db::next_first_attempt_in(&self.db, session.account_id())
            .await
            .ok()
            .flatten()
    }
}

/// Beendet die App. Mails in der Bedenkzeit gehen vorher noch hinaus, denn für
/// den, der „Senden“ gedrückt hat, sind sie gesendet.
pub(super) fn leave(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        let hurried = match state.session().await {
            Ok(session) => db::hurry_outbox(&state.db, session.account_id(), MAX_SEND_DELAY_SECS)
                .await
                .unwrap_or_default(),
            Err(_) => 0,
        };
        if hurried > 0 {
            let _ = tokio::time::timeout(FLUSH_TIMEOUT, process_outbox(&app)).await;
        }
        app.exit(0);
    });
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
