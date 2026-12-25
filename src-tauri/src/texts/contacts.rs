//! Texte zu Kontakten.

use super::language;
use crate::language::Language::{De, En};

pub fn gone() -> &'static str {
    match language() {
        De => "Den Kontakt gibt es nicht mehr.",
        En => "This contact no longer exists.",
    }
}

pub fn too_many_addresses() -> &'static str {
    match language() {
        De => "Ein Kontakt hat höchstens drei Mailadressen.",
        En => "A contact can have up to three email addresses.",
    }
}

pub fn too_many_phones() -> &'static str {
    match language() {
        De => "Je Art gibt es höchstens zwei Telefonnummern (geschäftlich, privat).",
        En => "There can be up to two phone numbers of each kind (work, home).",
    }
}

pub fn invalid_birthday() -> &'static str {
    match language() {
        De => "Der Geburtstag ist kein gültiges Datum.",
        En => "The birthday is not a valid date.",
    }
}

pub fn no_name() -> &'static str {
    match language() {
        De => "Der Kontakt braucht einen Namen, eine Firma oder eine Mailadresse.",
        En => "The contact needs a name, a company or an email address.",
    }
}
