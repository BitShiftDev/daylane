//! Texte zu Ordnern. `trash` ist immer der Name des Ordners für Gelöschtes, wie
//! ihn die Oberfläche zeigt.

use super::language;
use crate::language::Language::{De, En};

/// Name eines Standardordners in der Sprache der Oberfläche, wie Outlook ihn nennt;
/// `None`, wenn `role` keine Standardrolle ist.
///
/// Nur für die Anzeige: Auf dem Server und in der Datenbank behält der Ordner seinen
/// Namen, denn in einem Postfach kann er in jeder Sprache stehen.
pub fn role_name(role: &str) -> Option<&'static str> {
    Some(match (role, language()) {
        ("inbox", _) => inbox(),
        ("drafts", _) => drafts(),
        ("sentitems", De) => "Gesendete Elemente",
        ("sentitems", En) => "Sent Items",
        ("outbox", De) => "Postausgang",
        ("outbox", En) => "Outbox",
        ("archive", De) => "Archiv",
        ("archive", En) => "Archive",
        ("junkemail", De) => "Junk-E-Mail",
        ("junkemail", En) => "Junk Email",
        ("deleteditems", _) => deleted_items(),
        _ => return None,
    })
}

/// Der Ordner für Gelöschtes; so heißt er auch, wenn Daylane ihn selbst anlegt.
pub fn deleted_items() -> &'static str {
    match language() {
        De => "Gelöschte Elemente",
        En => "Deleted Items",
    }
}

/// So heißt der Ordner für Gesendetes, wenn Daylane ihn selbst anlegt. An seinem Namen
/// erkennt es ihn wieder.
pub fn sent_items() -> &'static str {
    match language() {
        De => "Gesendet",
        En => "Sent",
    }
}

/// Wie [`sent_items`], für Entwürfe.
pub fn drafts() -> &'static str {
    match language() {
        De => "Entwürfe",
        En => "Drafts",
    }
}

/// Der Posteingang. IMAP kennt ihn nur als `INBOX`.
pub fn inbox() -> &'static str {
    match language() {
        De => "Posteingang",
        En => "Inbox",
    }
}

pub fn not_there() -> &'static str {
    match language() {
        De => "Den Ordner gibt es nicht.",
        En => "This folder doesn’t exist.",
    }
}

pub fn gone() -> &'static str {
    match language() {
        De => "Den Ordner gibt es nicht mehr.",
        En => "This folder no longer exists.",
    }
}

pub fn label_gone() -> &'static str {
    match language() {
        De => "Das Label gibt es nicht mehr.",
        En => "This label no longer exists.",
    }
}

pub fn not_found() -> &'static str {
    match language() {
        De => "Ordner nicht gefunden",
        En => "Folder not found",
    }
}

pub fn only_online() -> &'static str {
    match language() {
        De => "Ordner lassen sich nur mit Verbindung ändern.",
        En => "Folders can only be changed with a connection.",
    }
}

pub fn not_allowed() -> &'static str {
    match language() {
        De => "Der Anbieter lässt diese Änderung an dem Ordner nicht zu.",
        En => "The provider doesn’t allow this change to the folder.",
    }
}

pub fn name_taken() -> &'static str {
    match language() {
        De => "An dieser Stelle gibt es schon einen Ordner mit diesem Namen.",
        En => "There’s already a folder with this name here.",
    }
}

pub fn no_name() -> &'static str {
    match language() {
        De => "Der Ordner braucht einen Namen.",
        En => "The folder needs a name.",
    }
}

pub fn name_too_long() -> &'static str {
    match language() {
        De => "Der Name ist zu lang.",
        En => "The name is too long.",
    }
}

pub fn name_invalid() -> &'static str {
    match language() {
        De => "Der Name enthält Zeichen, die nicht erlaubt sind.",
        En => "The name contains characters that aren’t allowed.",
    }
}

pub fn standard() -> &'static str {
    match language() {
        De => "Dieser Ordner gehört fest zu deinem Postfach.",
        En => "This folder is a fixed part of your mailbox.",
    }
}

pub fn holds_standard() -> &'static str {
    match language() {
        De => "In diesem Ordner liegt ein Ordner, der fest zu deinem Postfach gehört.",
        En => "This folder contains a folder that is a fixed part of your mailbox.",
    }
}

// ---------- Gelöschte Ordner ----------

pub fn trash_missing(trash: &str) -> String {
    match language() {
        De => format!("Der Ordner „{trash}“ fehlt."),
        En => format!("The folder “{trash}” is missing."),
    }
}

pub fn trash_not_synced(trash: &str) -> String {
    match language() {
        De => format!("Der Ordner „{trash}“ ist noch nicht abgeglichen."),
        En => format!("The folder “{trash}” hasn’t been synced yet."),
    }
}

pub fn no_folders_in_trash(trash: &str) -> String {
    match language() {
        De => format!("In „{trash}“ lässt sich kein Ordner anlegen."),
        En => format!("A folder can’t be created in “{trash}”."),
    }
}

pub fn already_in_trash(trash: &str) -> String {
    match language() {
        De => format!("Der Ordner liegt schon in „{trash}“."),
        En => format!("The folder is already in “{trash}”."),
    }
}

pub fn not_in_trash(trash: &str) -> String {
    match language() {
        De => format!("Der Ordner liegt nicht in „{trash}“."),
        En => format!("The folder isn’t in “{trash}”."),
    }
}

pub fn deleted_only_from_trash(trash: &str) -> String {
    match language() {
        De => format!("Endgültig löschen lässt sich ein Ordner nur aus „{trash}“."),
        En => format!("A folder can only be deleted permanently from “{trash}”."),
    }
}

pub fn moves_waiting() -> &'static str {
    match language() {
        De => {
            "Verschobene Mails sind noch nicht beim Anbieter angekommen. Versuch es \
             danach erneut, damit keine davon verloren geht."
        }
        En => {
            "Some moved messages haven’t reached the provider yet. Try again once they \
             have, so that none of them is lost."
        }
    }
}
