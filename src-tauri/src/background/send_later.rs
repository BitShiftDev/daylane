//! Sendet Mails aus der Outbox, sobald ihr Zeitpunkt da ist, und vor dem
//! Beenden die, deren Bedenkzeit noch läuft.

use std::sync::Arc;
use std::time::Duration;

use tauri::{AppHandle, Manager};
use tokio::task::JoinSet;

use super::mail::process_outbox;
use crate::accounts::AccountState;
use crate::app_state::AppState;
use crate::db;
use crate::settings::MAX_SEND_DELAY_SECS;

/// So oft wird mindestens nachgesehen: Im Ruhezustand des Rechners bleibt die
/// Uhr stehen, nach der sich ein langes Warten richtet.
const TICK: Duration = Duration::from_secs(30);

/// So lange hält eine Mail in der Bedenkzeit das Beenden höchstens auf.
const FLUSH_TIMEOUT: Duration = Duration::from_secs(20);

/// Sendet die Mails eines Kontos, sobald ihr Zeitpunkt da ist, bis es
/// abgemeldet wird. Alles andere in der Outbox (Entwürfe, erneute Versuche)
/// übernimmt der Abruf.
pub(crate) async fn send_scheduled(app: AppHandle, account: Arc<AccountState>) {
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
pub(crate) fn leave(app: AppHandle) {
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
