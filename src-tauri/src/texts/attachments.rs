//! Texte zu Anhängen.

use super::language;
use crate::language::Language::{De, En};

/// Name eines Anhangs, der keinen brauchbaren mitbringt; auch als Dateiname.
pub fn unnamed() -> &'static str {
    match language() {
        De => "Anhang",
        En => "Attachment",
    }
}

/// Name einer Einladung, die keinen mitbringt; auch als Dateiname.
pub fn invitation() -> &'static str {
    match language() {
        De => "Einladung.ics",
        En => "Invitation.ics",
    }
}

pub fn incomplete() -> &'static str {
    match language() {
        De => "Anhang unvollständig übertragen",
        En => "Attachment not transferred completely",
    }
}

pub fn empty() -> &'static str {
    match language() {
        De => "Anhang ohne Inhalt",
        En => "Attachment without content",
    }
}

pub fn too_large(name: &str, megabytes: u64) -> String {
    match language() {
        De => format!("„{name}“ ist größer als {megabytes} MB und kann nicht angehängt werden."),
        En => format!("“{name}” is larger than {megabytes} MB and can’t be attached."),
    }
}

pub fn not_an_image(name: &str) -> String {
    match language() {
        De => format!("„{name}“ lässt sich nicht als Bild einfügen."),
        En => format!("“{name}” can’t be inserted as an image."),
    }
}

pub fn cloud_link() -> &'static str {
    match language() {
        De => "Dieser Anhang ist ein Link auf eine Datei in der Cloud.",
        En => "This attachment is a link to a file in the cloud.",
    }
}

pub fn gone() -> &'static str {
    match language() {
        De => "Den Anhang gibt es nicht mehr.",
        En => "This attachment no longer exists.",
    }
}

pub fn only_saved_files() -> &'static str {
    match language() {
        De => "Nur gespeicherte Dateien lassen sich öffnen.",
        En => "Only saved files can be opened.",
    }
}

pub fn not_openable() -> &'static str {
    match language() {
        De => "Diese Art Datei öffnet Daylane nicht selbst.",
        En => "Daylane doesn’t open this type of file itself.",
    }
}
