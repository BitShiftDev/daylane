//! Das Hauptfenster: nach vorn holen nach einem Klick auf eine Meldung oder
//! einem zweiten Start, und das Weiterlaufen, wenn es geschlossen ist.

use tauri::{AppHandle, Emitter, Manager, Runtime, WebviewWindow, Window, WindowEvent};

use crate::app_state::AppState;
use crate::background::send_later::leave;
use crate::notify::desktop::Notifier;

/// Ereignis nach einem Klick auf eine Meldung, mit ihrem `Target`.
pub const NOTIFICATION_OPENED_EVENT: &str = "notification-opened";

pub(crate) const MAIN_WINDOW: &str = "main";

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
pub(crate) fn window_has_focus(app: &AppHandle) -> bool {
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
