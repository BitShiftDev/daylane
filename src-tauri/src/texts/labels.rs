//! Texte zu eigenen Labels. Keiner nennt den Namen eines Labels; das darf nur die Oberfläche.

use super::language;
use crate::language::Language::{De, En};

pub fn only_online() -> &'static str {
    match language() {
        De => "Labels lassen sich nur mit Verbindung ändern.",
        En => "Labels can only be changed with a connection.",
    }
}

pub fn not_allowed() -> &'static str {
    match language() {
        De => "Gmail lässt diese Änderung an dem Label nicht zu.",
        En => "Gmail doesn’t allow this change to the label.",
    }
}

pub fn fixed() -> &'static str {
    match language() {
        De => "Dieses Label gehört fest zu Gmail.",
        En => "This label is a fixed part of Gmail.",
    }
}

// ---------- Namen ----------

pub fn no_name() -> &'static str {
    match language() {
        De => "Das Label braucht einen Namen.",
        En => "The label needs a name.",
    }
}

pub fn empty_level() -> &'static str {
    match language() {
        De => "Vor und nach jedem „/“ muss ein Name stehen.",
        En => "There must be a name before and after each “/”.",
    }
}

pub fn name_invalid() -> &'static str {
    match language() {
        De => "Der Name enthält Zeichen, die nicht erlaubt sind.",
        En => "The name contains characters that aren’t allowed.",
    }
}

pub fn name_too_long() -> &'static str {
    match language() {
        De => "Der Name ist zu lang. Mit allen Ebenen darf er 225 Zeichen haben.",
        En => "The name is too long. It can have 225 characters including all levels.",
    }
}

pub fn name_taken() -> &'static str {
    match language() {
        De => "Ein Label mit diesem Namen gibt es schon.",
        En => "There’s already a label with this name.",
    }
}

pub fn name_below_taken() -> &'static str {
    match language() {
        De => "Eines der Unterlabels hieße dann wie ein anderes Label.",
        En => "One of the sublabels would then have the same name as another label.",
    }
}

pub fn name_reserved() -> &'static str {
    match language() {
        De => "Diesen Namen verwendet Gmail selbst.",
        En => "Gmail uses this name itself.",
    }
}

pub fn name_refused() -> &'static str {
    match language() {
        De => "Gmail lässt diesen Namen nicht zu. Versuch es mit einem anderen.",
        En => "Gmail doesn’t allow this name. Try a different one.",
    }
}

pub fn below_itself() -> &'static str {
    match language() {
        De => "Ein Label kann nicht unter sich selbst liegen.",
        En => "A label can’t be nested under itself.",
    }
}

// ---------- Farben ----------

pub fn color_unknown() -> &'static str {
    match language() {
        De => "Diese Farbe bietet Gmail nicht an.",
        En => "Gmail doesn’t offer this color.",
    }
}

pub fn color_kept() -> &'static str {
    match language() {
        De => "Gmail hat die Farbe nicht entfernt. Alles andere ist gespeichert.",
        En => "Gmail didn’t remove the color. Everything else has been saved.",
    }
}

// ---------- Mehrere auf einmal ----------

pub fn renamed_partly() -> &'static str {
    match language() {
        De => {
            "Noch nicht alle Unterlabels haben den neuen Namen. Speichere noch einmal, dann geht es weiter."
        }
        En => "Not all sublabels have the new name yet. Save again to continue.",
    }
}

pub fn deleted_partly() -> &'static str {
    match language() {
        De => {
            "Erst ein Teil der Unterlabels ist gelöscht. Lösche noch einmal, dann geht es weiter."
        }
        En => "Only some of the sublabels have been deleted. Delete again to continue.",
    }
}

pub fn more_below() -> &'static str {
    match language() {
        De => {
            "Inzwischen liegen weitere Labels darunter. Sieh noch einmal nach, was mit gelöscht wird."
        }
        En => "There are now more labels below this one. Check again what will be deleted with it.",
    }
}
