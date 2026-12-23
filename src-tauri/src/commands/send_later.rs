//! Bedenkzeit nach „Senden“ und Senden zu einem festen Zeitpunkt.
//!
//! Beides ist eine Mail in der Outbox, deren erster Versuch in der Zukunft
//! liegt. Bis dahin lässt sie sich zurückholen und ist dann wieder ein Entwurf.
//! Gesendet wird nur, solange Daylane läuft; was bei geschlossener App fällig
//! wurde, geht beim nächsten Start hinaus.

use std::sync::Arc;
use std::time::Duration;

use tauri::{AppHandle, Manager, State};
use tokio::task::JoinSet;

use super::accounts::AccountState;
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
    account_id: String,
    id: String,
) -> CommandResult<DraftDetail> {
    let account = state.account(&account_id)?;
    let account_id = account.id();
    let too_late = || {
        CommandError::new(
            ErrorKind::Invalid,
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

/// Sendet die Mails eines Kontos, sobald ihr Zeitpunkt da ist, bis es
/// abgemeldet wird. Alles andere in der Outbox (Entwürfe, erneute Versuche)
/// übernimmt der Abruf.
pub(super) async fn send_scheduled(app: AppHandle, account: Arc<AccountState>) {
    loop {
        if account.next_send_in().await.is_some_and(|secs| secs <= 0.0) {
            process_outbox(&app, &account).await;
        }
        // Was trotzdem noch fällig ist, wartet eine Runde.
        let wait = account
            .next_send_in()
            .await
            .filter(|secs| *secs > 0.0)
            .map_or(TICK, |secs| Duration::from_secs_f64(secs).min(TICK));
        tokio::select! {
            () = account.sign_out_signal.raised() => return,
            () = tokio::time::sleep(wait) => {}
            () = account.outbox_scheduled.notified() => {}
        }
    }
}

impl AccountState {
    async fn next_send_in(&self) -> Option<f64> {
        db::next_first_attempt_in(&self.db, self.id())
            .await
            .ok()
            .flatten()
    }
}

/// Beendet die App. Mails in der Bedenkzeit gehen vorher noch hinaus, denn für
/// den, der „Senden“ gedrückt hat, sind sie gesendet. Die Konten senden
/// gleichzeitig, damit ein langsames die anderen nicht aufhält.
pub(super) fn leave(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        let mut sending = JoinSet::new();
        for account in state.accounts.all() {
            let hurried = db::hurry_outbox(&state.db, account.id(), MAX_SEND_DELAY_SECS)
                .await
                .unwrap_or_default();
            if hurried > 0 {
                let app = app.clone();
                sending.spawn(async move { process_outbox(&app, &account).await });
            }
        }
        let _ = tokio::time::timeout(FLUSH_TIMEOUT, sending.join_all()).await;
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
