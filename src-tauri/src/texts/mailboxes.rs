//! Texte zu geteilten Postfächern.

use super::language;
use crate::language::Language::{De, En};

pub fn not_here() -> &'static str {
    match language() {
        De => "Das gibt es bei geteilten Postfächern nicht.",
        En => "This isn’t available for shared mailboxes.",
    }
}

pub fn only_here() -> &'static str {
    match language() {
        De => "Das gibt es nur bei geteilten Postfächern.",
        En => "This is only available for shared mailboxes.",
    }
}

pub fn only_work_accounts() -> &'static str {
    match language() {
        De => "Geteilte Postfächer gibt es nur mit Geschäfts- und Schulkonten.",
        En => "Shared mailboxes are only available with work and school accounts.",
    }
}

pub fn invalid_address() -> &'static str {
    match language() {
        De => "Das ist keine gültige Mailadresse.",
        En => "That is not a valid email address.",
    }
}

pub fn own_address() -> &'static str {
    match language() {
        De => "Das ist die Adresse dieses Kontos selbst.",
        En => "That is the address of this account itself.",
    }
}

pub fn already_added() -> &'static str {
    match language() {
        De => "Dieses Postfach ist über das Konto schon in Daylane.",
        En => "This mailbox is already in Daylane through this account.",
    }
}

pub fn no_access() -> &'static str {
    match language() {
        De => {
            "Dein Konto hat keinen Zugriff auf dieses Postfach. Freigeben kann es \
             deine IT; nötig ist Vollzugriff."
        }
        En => {
            "Your account has no access to this mailbox. Your IT department can \
             grant it; full access is required."
        }
    }
}

pub fn send_as_denied() -> &'static str {
    match language() {
        De => {
            "Dein Konto darf nicht als dieses Postfach senden. Dafür braucht es das \
             Recht „Senden als“ oder „Senden im Auftrag“; das vergibt deine IT."
        }
        En => {
            "Your account is not allowed to send as this mailbox. It needs the “Send \
             as” or “Send on behalf” permission, which your IT department grants."
        }
    }
}
