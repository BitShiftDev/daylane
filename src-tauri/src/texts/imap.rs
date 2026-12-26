//! Fehler im Gespräch mit einem IMAP-Server. Was der Server selbst meldet,
//! bleibt unverändert.

use super::language;
use crate::language::Language::{De, En};

pub fn unreachable(reason: &str) -> String {
    match language() {
        De => format!("Mailserver nicht erreichbar: {reason}"),
        En => format!("Mail server can’t be reached: {reason}"),
    }
}

pub fn timed_out() -> &'static str {
    match language() {
        De => "keine Antwort innerhalb der Frist",
        En => "no response in time",
    }
}

pub fn unknown_host() -> &'static str {
    match language() {
        De => "zu diesem Namen gibt es keine Adresse",
        En => "there is no address for this name",
    }
}

pub fn invalid_host(host: &str) -> String {
    match language() {
        De => format!("„{host}“ ist kein gültiger Servername"),
        En => format!("“{host}” isn’t a valid server name"),
    }
}

pub fn invalid_certificate(reason: &str) -> String {
    match language() {
        De => format!("Das Zertifikat des Mailservers ist ungültig: {reason}"),
        En => format!("The mail server’s certificate is invalid: {reason}"),
    }
}

pub fn no_encryption(reason: &str) -> String {
    match language() {
        De => format!("Keine verschlüsselte Verbindung zum Mailserver möglich: {reason}"),
        En => format!("No encrypted connection to the mail server possible: {reason}"),
    }
}

/// `reason` kommt vom Server.
pub fn sign_in_refused(reason: &str) -> String {
    match language() {
        De => format!("Der Mailserver lehnt Adresse oder Passwort ab: {reason}"),
        En => format!("The mail server rejects the address or password: {reason}"),
    }
}

/// Zum Anmelden fehlt eine Angabe.
pub fn incomplete() -> &'static str {
    match language() {
        De => "Benutzername und Passwort dürfen nicht leer sein.",
        En => "The user name and password can’t be empty.",
    }
}

pub fn no_password_sign_in() -> &'static str {
    match language() {
        De => "Der Mailserver bietet keine Anmeldung mit Passwort an",
        En => "The mail server doesn’t offer signing in with a password",
    }
}

/// `reason` kommt vom Server.
pub fn refused(reason: &str) -> String {
    match language() {
        De => format!("Der Mailserver lehnt das ab: {reason}"),
        En => format!("The mail server refuses this: {reason}"),
    }
}

/// `reason` kommt vom Server.
pub fn not_understood(reason: &str) -> String {
    match language() {
        De => format!("Der Mailserver versteht den Befehl nicht: {reason}"),
        En => format!("The mail server doesn’t understand the command: {reason}"),
    }
}

/// `reason` kommt vom Server oder vom System und kann leer sein.
pub fn closed(reason: &str) -> String {
    match (language(), reason) {
        (De, "") => "Der Mailserver hat die Verbindung beendet".to_owned(),
        (En, "") => "The mail server closed the connection".to_owned(),
        (De, _) => format!("Der Mailserver hat die Verbindung beendet: {reason}"),
        (En, _) => format!("The mail server closed the connection: {reason}"),
    }
}

pub fn read_only_folder() -> &'static str {
    match language() {
        De => "In diesem Ordner lässt der Mailserver keine Änderungen zu",
        En => "The mail server doesn’t allow changes in this folder",
    }
}

/// Der Server ordnet Ordner nicht ineinander.
pub fn no_subfolders() -> &'static str {
    match language() {
        De => "Dieser Mailserver kennt keine Unterordner",
        En => "This mail server doesn’t support subfolders",
    }
}

// ---------- Antworten, mit denen Daylane nichts anfangen kann ----------

pub fn no_greeting() -> &'static str {
    match language() {
        De => "keine Begrüßung nach IMAP",
        En => "no IMAP greeting",
    }
}

pub fn response_too_large() -> &'static str {
    match language() {
        De => "Antwort größer als erlaubt",
        En => "response larger than allowed",
    }
}

pub fn unexpected_continuation() -> &'static str {
    match language() {
        De => "der Server wartet auf Daten, die es nicht gibt",
        En => "the server is waiting for data that doesn’t exist",
    }
}

pub fn unsendable_command() -> &'static str {
    match language() {
        De => "Befehl mit unerlaubten Zeichen",
        En => "command with characters that aren’t allowed",
    }
}

pub fn no_inbox() -> &'static str {
    match language() {
        De => "der Posteingang fehlt in der Ordnerliste",
        En => "the inbox is missing from the folder list",
    }
}

pub fn unreadable_search() -> &'static str {
    match language() {
        De => "Suchergebnis nicht lesbar",
        En => "unreadable search result",
    }
}

pub fn not_deleted() -> &'static str {
    match language() {
        De => "der Server hat die Mail nicht zum Löschen vorgemerkt",
        En => "the server didn’t mark the message for deletion",
    }
}

pub fn unreadable_mail() -> &'static str {
    match language() {
        De => "Mail nicht lesbar",
        En => "unreadable message",
    }
}
