//! Benachrichtigungen für neue Mails und Erinnerungen, das Hauptfenster nach
//! einem Klick darauf oder einem zweiten Start, und das Weiterlaufen bei
//! geschlossenem Fenster.
//!
//! Was gemeldet wird, steht in `crate::notify`; hier wird entschieden, ob
//! (Einstellungen, Fensterfokus) und das Ergebnis an die Oberfläche gemeldet.

use std::time::{SystemTime, UNIX_EPOCH};

use jiff::tz::TimeZone;
use tauri::{AppHandle, Emitter, Manager, Runtime, WebviewWindow, Window, WindowEvent};

use super::accounts::AccountState;
use super::{AppState, leave};
use crate::db;
use crate::notify::desktop::Notifier;
use crate::notify::{self, reminders};

/// Ereignis nach einem Klick auf eine Meldung, mit ihrem `Target`.
pub const NOTIFICATION_OPENED_EVENT: &str = "notification-opened";

/// Gemeldete Erinnerungen werden so lange nach Beginn des Termins vergessen.
const FORGET_REMINDERS_AFTER_SECS: i64 = 2 * 24 * 60 * 60;

pub(super) const MAIN_WINDOW: &str = "main";

/// Meldet Klicks auf Meldungen an das Hauptfenster.
pub fn notifier(app: &AppHandle) -> Notifier {
    let app = app.clone();
    Notifier::new(Box::new(move |target, token| {
        show_main_window(&app, token);
        let _ = app.emit(NOTIFICATION_OPENED_EVENT, target);
    }))
}

/// Holt das Hauptfenster nach vorn, auch wenn es versteckt oder minimiert ist.
/// Mit Aktivierungstoken (Klick auf eine Meldung) erlaubt Wayland das; ohne
/// zeigen manche Desktops nur einen Hinweis, dass die App bereit ist.
pub fn show_main_window<R: Runtime>(app: &AppHandle<R>, token: Option<String>) {
    let Some(window) = app.get_webview_window(MAIN_WINDOW) else {
        return;
    };
    let target = window.clone();
    let _ = window.run_on_main_thread(move || raise(&target, token));
}

fn raise<R: Runtime>(window: &WebviewWindow<R>, token: Option<String>) {
    let _ = window.show();
    let _ = window.unminimize();
    #[cfg(desktop_notifications)]
    if let (Some(token), Ok(gtk_window)) = (token, window.gtk_window()) {
        use gtk::prelude::GtkWindowExt;
        gtk_window.set_startup_id(&token);
    }
    #[cfg(not(desktop_notifications))]
    let _ = token;
    let _ = window.set_focus();
}

/// Ohne Fokus heißt auch: versteckt oder minimiert.
fn window_has_focus(app: &AppHandle) -> bool {
    app.get_webview_window(MAIN_WINDOW).is_some_and(|w| {
        w.is_visible().unwrap_or(false)
            && !w.is_minimized().unwrap_or(false)
            && w.is_focused().unwrap_or(false)
    })
}

/// Schließen versteckt das Fenster sofort. Soll die App nicht weiterlaufen,
/// beendet sie sich danach, sobald Mails in der Bedenkzeit gesendet sind.
pub fn on_window_event(window: &Window, event: &WindowEvent) {
    if let WindowEvent::CloseRequested { api, .. } = event
        && window.label() == MAIN_WINDOW
    {
        api.prevent_close();
        let _ = window.hide();
        let app = window.app_handle();
        let settings = app.state::<AppState>().settings();
        if !settings.background.keep_running {
            leave(app.clone());
        }
    }
}

/// Beendet die App, auch wenn sie bei geschlossenem Fenster weiterliefe.
#[tauri::command]
pub fn quit(app: AppHandle) {
    leave(app);
}

/// Meldet neue Mails im Posteingang: `ids` sind die Mails, die der Abgleich
/// gerade neu angelegt hat (ohne Vollabgleich). Nur ungelesene zählen, und
/// nur, wenn das Fenster keinen Fokus hat. Ein geteiltes Postfach meldet erst
/// etwas, wenn es jemand einschaltet.
pub(super) async fn notify_new_mail(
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
    let now = unix_now();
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

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or_default()
}
