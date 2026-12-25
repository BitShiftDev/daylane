//! Benachrichtigungen für neue Mails und Erinnerungen.
//!
//! Was gemeldet wird, steht in `crate::notify`; hier wird entschieden, ob
//! (Einstellungen, Fensterfokus).

use jiff::tz::TimeZone;
use tauri::{AppHandle, Manager};

use crate::accounts::AccountState;
use crate::app_state::AppState;
use crate::civil::now_seconds;
use crate::db;
use crate::notify::desktop::Notifier;
use crate::notify::{self, reminders};
use crate::window::window_has_focus;

/// Gemeldete Erinnerungen werden so lange nach Beginn des Termins vergessen.
const FORGET_REMINDERS_AFTER_SECS: i64 = 2 * 24 * 60 * 60;

/// Meldet neue Mails im Posteingang: `ids` sind die Mails, die der Abgleich
/// gerade neu angelegt hat (ohne Vollabgleich). Nur ungelesene zählen, und
/// nur, wenn das Fenster keinen Fokus hat. Ein geteiltes Postfach meldet erst
/// etwas, wenn es jemand einschaltet.
pub(crate) async fn notify_new_mail(
    app: &AppHandle,
    account: &AccountState,
    folder_id: &str,
    ids: &[String],
) {
    let state = app.state::<AppState>();
    if ids.is_empty()
        || !account.notifies()
        || !state.settings().notifications.new_mail
        || window_has_focus(app)
    {
        return;
    }
    let Ok(mails) = db::unread_messages_in_folder(&state.db, account.id(), folder_id, ids).await
    else {
        return;
    };
    let notifier = app.state::<Notifier>();
    let name = state.distinguishing_name(account.id()).await;
    for note in notify::new_mail_notes(account.id(), folder_id, &mails) {
        let note = note.for_account(name.as_deref());
        if let Err(e) = notifier.show(&note).await {
            report_once(&e);
            return;
        }
    }
}

/// Sieht alle 30 Sekunden bei allen Konten nach fälligen Erinnerungen, solange
/// die App läuft.
/// Auch offline: Die Termine liegen in der Datenbank.
pub async fn remind(app: AppHandle) {
    let mut tick = tokio::time::interval(reminders::TICK);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tick.tick().await;
        for account in app.state::<AppState>().accounts.all() {
            check_reminders(&app, account.id()).await;
        }
    }
}

async fn check_reminders(app: &AppHandle, account_id: &str) {
    let state = app.state::<AppState>();
    let now = now_seconds();
    let _ = db::prune_reminder_notified(
        &state.db,
        account_id,
        &crate::civil::format_utc(now - FORGET_REMINDERS_AFTER_SECS),
    )
    .await;
    if !state.settings().notifications.reminders {
        return;
    }
    let (from, to) = reminders::candidate_window(now);
    let Ok(candidates) = db::reminder_candidates(&state.db, account_id, &from, &to).await else {
        return;
    };
    // Jedes Mal neu: Die Zeitzone kann sich ändern, während die App läuft.
    let tz = TimeZone::system();
    let notifier = app.state::<Notifier>();
    for event in reminders::due(&candidates, now, &tz) {
        let Some(start) = event.start.as_deref() else {
            continue;
        };
        // Erst merken, dann zeigen: Lieber eine verpasste als eine doppelte
        // Erinnerung alle 30 Sekunden, wenn die Anzeige scheitert.
        if db::mark_reminder_notified(&state.db, account_id, &event.id, start)
            .await
            .is_err()
        {
            return;
        }
        let Some(note) = reminders::reminder_note(account_id, event, now, &tz) else {
            continue;
        };
        let name = state.distinguishing_name(account_id).await;
        if let Err(e) = notifier.show(&note.for_account(name.as_deref())).await {
            report_once(&e);
        }
    }
}

/// Ohne Benachrichtigungsdienst schlägt jede Meldung fehl; das steht einmal
/// auf der Konsole, nicht bei jeder.
fn report_once(error: &notify::desktop::NotifyError) {
    static REPORTED: std::sync::Once = std::sync::Once::new();
    REPORTED.call_once(|| eprintln!("Daylane: {error}"));
}
