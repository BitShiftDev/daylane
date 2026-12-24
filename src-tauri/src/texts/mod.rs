//! Texte des Kerns, die jemand zu lesen bekommt: Fehlermeldungen,
//! Benachrichtigungen und die Seite nach der Anmeldung im Browser.
//!
//! Je Bereich gibt es ein Modul, je Text eine Funktion mit allen Sprachen:
//!
//! ```text
//! pub fn timed_out(minutes: u64) -> String {
//!     match language() {
//!         De => format!("Keine Rückmeldung innerhalb von {minutes} Minuten"),
//!         En => format!("No response within {minutes} minutes"),
//!     }
//! }
//! ```
//!
//! Kommt eine Sprache dazu, nennt der Compiler jede Stelle, an der sie fehlt.
//! Feste Texte liefern `&'static str`. Fehlertypen holen sich ihren Text in
//! `#[error("{}", texts::auth::timed_out(*.0))]`.
//!
//! Die Sprache gilt für das ganze Programm und ab `set_language` für jeden
//! neuen Text. Was schon gespeichert ist, etwa ein Fehler im Postausgang, bleibt,
//! wie es entstanden ist. Meldungen von Microsoft und Texte für die Konsole
//! gehören nicht hierher.

pub mod auth;

use std::sync::RwLock;

use crate::language::Language;

static CURRENT: RwLock<Language> = RwLock::new(Language::De);

/// Sprache, in der neue Texte entstehen.
pub fn language() -> Language {
    #[cfg(test)]
    if let Some(language) = tests_support::language() {
        return language;
    }
    *CURRENT.read().expect("Sperre nicht vergiftet")
}

/// Beim Start und nach dem Speichern der Einstellungen.
pub fn set_language(language: Language) {
    *CURRENT.write().expect("Sperre nicht vergiftet") = language;
}

#[cfg(test)]
pub(crate) mod tests_support {
    use std::cell::Cell;

    use super::Language;

    thread_local! {
        static SPOKEN: Cell<Option<Language>> = const { Cell::new(None) };
    }

    pub(super) fn language() -> Option<Language> {
        SPOKEN.get()
    }

    /// Lässt nur diesen Test auf Englisch laufen, solange der Rückgabewert
    /// lebt; die Tests nebenan bleiben deutsch.
    #[must_use]
    pub fn in_english() -> impl Drop {
        struct Reset;
        impl Drop for Reset {
            fn drop(&mut self) {
                SPOKEN.set(None);
            }
        }
        SPOKEN.set(Some(Language::En));
        Reset
    }
}
