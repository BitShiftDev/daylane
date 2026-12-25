//! Was mehrere Bereiche brauchen: Adressen, Dateien, Links, Datenbank und Einstellungen.

use super::language;
use crate::language::Language::{De, En};

pub fn database(reason: &str) -> String {
    match language() {
        De => format!("Datenbank: {reason}"),
        En => format!("Database: {reason}"),
    }
}

pub fn invalid_address(address: &str) -> String {
    match language() {
        De => format!("„{address}“ ist keine gültige Mailadresse."),
        En => format!("“{address}” is not a valid email address."),
    }
}

// ---------- Links und Dateien ----------

pub fn invalid_link() -> &'static str {
    match language() {
        De => "Ungültiger Link",
        En => "Invalid link",
    }
}

pub fn blocked_link(scheme: &str) -> String {
    match language() {
        De => format!("Links mit „{scheme}:“ werden nicht geöffnet"),
        En => format!("Links starting with “{scheme}:” are not opened"),
    }
}

pub fn not_saved(reason: &str) -> String {
    match language() {
        De => format!("Speichern fehlgeschlagen: {reason}"),
        En => format!("Could not save: {reason}"),
    }
}

pub fn no_downloads_folder() -> &'static str {
    match language() {
        De => "Kein Download-Ordner gefunden",
        En => "No Downloads folder found",
    }
}

pub fn too_many_files() -> &'static str {
    match language() {
        De => "Zu viele Dateien mit diesem Namen",
        En => "Too many files with this name",
    }
}

// ---------- Drucken ----------

pub fn not_printed(reason: &str) -> String {
    match language() {
        De => format!("Drucken fehlgeschlagen: {reason}"),
        En => format!("Could not print: {reason}"),
    }
}

pub fn only_on_linux() -> &'static str {
    match language() {
        De => "Das geht bisher nur unter Linux.",
        En => "So far, this only works on Linux.",
    }
}

pub fn print_view_crashed() -> &'static str {
    match language() {
        De => "Die Darstellung der Mail ist abgestürzt.",
        En => "The message could not be displayed for printing.",
    }
}

pub fn no_printer() -> &'static str {
    match language() {
        De => "Der Drucker wurde nicht gefunden.",
        En => "The printer was not found.",
    }
}

// ---------- Einstellungen ----------

pub fn settings_unreadable(reason: &str) -> String {
    match language() {
        De => format!("Einstellungen nicht lesbar: {reason}"),
        En => format!("Could not read the settings: {reason}"),
    }
}

pub fn settings_reset(reason: &str) -> String {
    match language() {
        De => format!("Einstellungen waren fehlerhaft ({reason}) und wurden zurückgesetzt"),
        En => format!("The settings contained an error ({reason}) and have been reset"),
    }
}

pub fn settings_reset_and_kept(reason: &str, path: &str) -> String {
    match language() {
        De => format!(
            "Einstellungen waren fehlerhaft ({reason}) und wurden zurückgesetzt; die alte Datei liegt unter {path}"
        ),
        En => format!(
            "The settings contained an error ({reason}) and have been reset; the old file is at {path}"
        ),
    }
}

pub fn settings_not_saved(reason: &str) -> String {
    match language() {
        De => format!("Einstellungen nicht gespeichert: {reason}"),
        En => format!("Could not save the settings: {reason}"),
    }
}
