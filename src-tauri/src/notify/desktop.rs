//! Zeigt Meldungen über `org.freedesktop.Notifications` (GNOME, KDE und andere
//! Linux-Desktops) und meldet Klicks zurück.
//!
//! Eine Verbindung zum Sitzungsbus für alle Meldungen; sie entsteht bei der
//! ersten Meldung. Ein Klick auf die Meldung löst die Aktion `default` aus.
//! Vorher schickt der Server ein Aktivierungstoken (ab Version 1.2 der
//! Spezifikation), mit dem das Fenster unter Wayland nach vorn darf.
//!
//! Auf anderen Systemen und ohne Benachrichtigungsdienst bleiben Meldungen
//! stumm; die App funktioniert ohne sie.

use super::Note;
#[cfg(desktop_notifications)]
use super::Target;

/// Wird nach einem Klick auf eine Meldung aufgerufen, mit ihrem Ziel und,
/// falls der Server eins schickt, dem Aktivierungstoken.
pub type OnActivate = Box<dyn Fn(super::Target, Option<String>) + Send + Sync>;

// check:texts aus: steht nur in der Konsole
#[derive(Debug, thiserror::Error)]
pub enum NotifyError {
    #[error("Benachrichtigungsdienst nicht erreichbar: {0}")]
    Unavailable(String),
}

#[cfg(desktop_notifications)]
pub use linux::Notifier;

#[cfg(not(desktop_notifications))]
pub struct Notifier;

#[cfg(not(desktop_notifications))]
impl Notifier {
    pub fn new(_on_activate: OnActivate) -> Self {
        Self
    }

    pub async fn show(&self, _note: &Note) -> Result<(), NotifyError> {
        Ok(())
    }
}

#[cfg(desktop_notifications)]
mod linux {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    use futures_lite::StreamExt;
    use tokio::sync::OnceCell;
    use zbus::Variant;

    use super::{Note, NotifyError, OnActivate, Target};
    use crate::notify::{Kind, escape_markup};
    use crate::texts;

    /// Name der App für den Benachrichtigungsdienst; GNOME und KDE ordnen
    /// Meldungen außerdem über `desktop-entry` zu.
    const APP_NAME: &str = "Daylane";
    const DESKTOP_ENTRY: &str = "Daylane";
    /// Symbol aus dem Symbolthema; das App-Symbol kommt über `desktop-entry`.
    const MAIL_ICON: &str = "mail-unread";
    const REMINDER_ICON: &str = "appointment-soon";

    #[zbus::proxy(
        interface = "org.freedesktop.Notifications",
        default_service = "org.freedesktop.Notifications",
        default_path = "/org/freedesktop/Notifications"
    )]
    trait Notifications {
        #[allow(clippy::too_many_arguments)]
        fn notify(
            &self,
            app_name: &str,
            replaces_id: u32,
            app_icon: &str,
            summary: &str,
            body: &str,
            actions: &[&str],
            hints: HashMap<&str, Variant<'_>>,
            expire_timeout: i32,
        ) -> zbus::Result<u32>;

        fn get_capabilities(&self) -> zbus::Result<Vec<String>>;

        #[zbus(signal)]
        fn action_invoked(&self, id: u32, action_key: String) -> zbus::Result<()>;

        #[zbus(signal)]
        fn notification_closed(&self, id: u32, reason: u32) -> zbus::Result<()>;

        #[zbus(signal)]
        fn activation_token(&self, id: u32, activation_token: String) -> zbus::Result<()>;
    }

    /// Offene Meldungen: Ziel je ID und schon geschickte Tokens.
    #[derive(Default)]
    struct Open {
        targets: HashMap<u32, Target>,
        tokens: HashMap<u32, String>,
    }

    struct Connected {
        proxy: NotificationsProxy<'static>,
        /// Der Server versteht Markup im Text; dann wird maskiert.
        markup: bool,
        /// Der Server kennt Aktionen; sonst führt ein Klick nirgendwohin.
        actions: bool,
    }

    pub struct Notifier {
        connection: OnceCell<Result<Connected, String>>,
        open: Arc<Mutex<Open>>,
        on_activate: Arc<OnActivate>,
    }

    impl Notifier {
        pub fn new(on_activate: OnActivate) -> Self {
            Self {
                connection: OnceCell::new(),
                open: Arc::default(),
                on_activate: Arc::new(on_activate),
            }
        }

        /// Zeigt eine Meldung. Ist der Dienst nicht erreichbar, bleibt das
        /// bis zum nächsten Start so; jede Meldung meldet dann denselben Fehler.
        pub async fn show(&self, note: &Note) -> Result<(), NotifyError> {
            let connected = self
                .connection
                .get_or_init(|| self.connect())
                .await
                .as_ref()
                .map_err(|e| NotifyError::Unavailable(e.clone()))?;

            let (title, body) = if connected.markup {
                (note.title.clone(), escape_markup(&note.body))
            } else {
                (note.title.clone(), note.body.clone())
            };
            let (icon, category, urgency) = match note.kind {
                Kind::Mail => (MAIL_ICON, "email.arrived", 1u8),
                Kind::Reminder => (REMINDER_ICON, "x-daylane.reminder", 1u8),
            };
            let mut hints: HashMap<&str, Variant<'_>> = HashMap::new();
            hints.insert("desktop-entry", Variant::from(DESKTOP_ENTRY));
            hints.insert("category", Variant::from(category));
            hints.insert("urgency", Variant::from(urgency));
            let actions: &[&str] = if connected.actions {
                &["default", texts::notify::open()]
            } else {
                &[]
            };
            let id = connected
                .proxy
                .notify(APP_NAME, 0, icon, &title, &body, actions, hints, -1)
                .await
                .map_err(|e| NotifyError::Unavailable(e.to_string()))?;
            if connected.actions {
                self.open
                    .lock()
                    .expect("Sperre nicht vergiftet")
                    .targets
                    .insert(id, note.target.clone());
            }
            Ok(())
        }

        async fn connect(&self) -> Result<Connected, String> {
            let connection = zbus::Connection::session()
                .await
                .map_err(|e| e.to_string())?;
            let proxy = NotificationsProxy::new(&connection)
                .await
                .map_err(|e| e.to_string())?;
            let capabilities = proxy.get_capabilities().await.unwrap_or_default();
            let has = |name: &str| capabilities.iter().any(|c| c == name);
            let connected = Connected {
                markup: has("body-markup"),
                actions: has("actions"),
                proxy,
            };
            if connected.actions {
                listen(
                    &connected.proxy,
                    self.open.clone(),
                    self.on_activate.clone(),
                )
                .await
                .map_err(|e| e.to_string())?;
            }
            Ok(connected)
        }
    }

    /// Hört auf Klicks, Tokens und geschlossene Meldungen, solange die App läuft.
    async fn listen(
        proxy: &NotificationsProxy<'static>,
        open: Arc<Mutex<Open>>,
        on_activate: Arc<OnActivate>,
    ) -> zbus::Result<()> {
        // Ein gemeinsamer Strom hält die Reihenfolge des Servers ein: Token, Klick, geschlossen.
        // Mit einem Strom je Signal gingen Klicks und Tokens verloren, die zugleich ankamen.
        let mut signals = proxy.inner().receive_all_signals().await?;
        tauri::async_runtime::spawn(async move {
            while let Some(message) = signals.next().await {
                if let Some(signal) = ActivationToken::from_message(message.clone()) {
                    let Ok(args) = signal.args() else { continue };
                    let mut open = open.lock().expect("Sperre nicht vergiftet");
                    if open.targets.contains_key(&args.id) {
                        open.tokens.insert(args.id, args.activation_token);
                    }
                } else if let Some(signal) = ActionInvoked::from_message(message.clone()) {
                    let Ok(args) = signal.args() else { continue };
                    let found = {
                        let mut open = open.lock().expect("Sperre nicht vergiftet");
                        let token = open.tokens.remove(&args.id);
                        open.targets.remove(&args.id).map(|target| (target, token))
                    };
                    if let (Some((target, token)), "default") = (found, args.action_key.as_str()) {
                        on_activate(target, token);
                    }
                } else if let Some(signal) = NotificationClosed::from_message(message) {
                    let Ok(args) = signal.args() else { continue };
                    let mut open = open.lock().expect("Sperre nicht vergiftet");
                    open.targets.remove(&args.id);
                    open.tokens.remove(&args.id);
                }
            }
        });
        Ok(())
    }
}
