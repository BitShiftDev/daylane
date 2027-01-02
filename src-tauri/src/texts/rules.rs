//! Texte zu Mail-Regeln und ihrer Sicherung. Ein Grund, aus dem eine Regel ruht
//! oder sich nicht laden lässt, steht in der Oberfläche hinter „Paused: “ und
//! „Can’t be loaded: “; dieselben Prüfungen gibt es in `src/app/texts/en/rules.ts`.

use super::language;
use crate::language::Language::{De, En};

pub fn gone() -> &'static str {
    match language() {
        De => "Die Regel gibt es nicht mehr.",
        En => "This rule no longer exists.",
    }
}

pub fn newer_version() -> &'static str {
    match language() {
        De => "Diese Regel stammt aus einer neueren Version von Daylane.",
        En => "This rule comes from a newer version of Daylane.",
    }
}

pub fn no_contacts() -> &'static str {
    match language() {
        De => "Daylane hat deine Kontakte noch nicht geladen.",
        En => "Daylane hasn’t loaded your contacts yet.",
    }
}

pub fn no_categories() -> &'static str {
    match language() {
        De => "Dieses Konto kennt keine Kategorien.",
        En => "This account doesn’t support categories.",
    }
}

pub fn no_labels() -> &'static str {
    match language() {
        De => "Dieses Konto kennt keine Labels.",
        En => "This account doesn’t support labels.",
    }
}

pub fn no_label_chosen() -> &'static str {
    match language() {
        De => "Bitte mindestens ein Label auswählen.",
        En => "Please choose at least one label.",
    }
}

pub fn too_many_labels(max: usize) -> String {
    match language() {
        De => format!("Eine Regel kann höchstens {max} Labels vergeben."),
        En => format!("A rule can add up to {max} labels."),
    }
}

pub fn contacts_unsupported() -> &'static str {
    match language() {
        De => "Dieses Konto kennt keine Kontakte.",
        En => "This account doesn’t support contacts.",
    }
}

pub fn no_folders() -> &'static str {
    match language() {
        De => "Dieses Konto hat keine Ordner, in die eine Regel verschieben könnte.",
        En => "This account has no folders that a rule could move messages to.",
    }
}

/// `trash` ist der Name des Ordners aus dem Postfach.
pub fn target_in_trash(trash: &str) -> String {
    match language() {
        De => format!("Der Zielordner liegt in „{trash}“."),
        En => format!("The target folder is in “{trash}”."),
    }
}

// ---------- Prüfen einer Regel ----------

pub fn no_name() -> &'static str {
    match language() {
        De => "Die Regel braucht einen Namen.",
        En => "The rule needs a name.",
    }
}

pub fn name_too_long(max: usize) -> String {
    match language() {
        De => format!("Der Name darf höchstens {max} Zeichen lang sein."),
        En => format!("The name can be up to {max} characters long."),
    }
}

pub fn no_action() -> &'static str {
    match language() {
        De => "Die Regel braucht mindestens eine Aktion.",
        En => "The rule needs at least one action.",
    }
}

pub fn one_place() -> &'static str {
    match language() {
        De => "Eine Regel kann eine Mail nur an einen Ort verschieben.",
        En => "A rule can only move a message to one place.",
    }
}

pub fn target_not_allowed() -> &'static str {
    match language() {
        De => "In diesen Ordner lassen sich keine neuen Mails verschieben.",
        En => "New messages can’t be moved to this folder.",
    }
}

pub fn wait_range(max: u32) -> String {
    match language() {
        De => format!("Warten kann eine Regel zwischen 1 und {max} Tagen."),
        En => format!("A rule can wait between 1 and {max} days."),
    }
}

pub fn wait_cannot_stop() -> &'static str {
    match language() {
        De => "Eine Regel, die wartet, kann keine anderen aufhalten.",
        En => "A rule that waits can’t keep further rules from applying.",
    }
}

pub fn unknown_format() -> &'static str {
    match language() {
        De => "Dieses Format der Regel ist unbekannt.",
        En => "The format of this rule is unknown.",
    }
}

// ---------- Bedingungen und Kategorien ----------

pub fn too_many_conditions() -> &'static str {
    match language() {
        De => "Die Regel hat zu viele Bedingungen.",
        En => "The rule has too many conditions.",
    }
}

pub fn only_exceptions() -> &'static str {
    match language() {
        De => "Die Regel braucht mindestens eine Bedingung, die zutreffen muss.",
        En => "The rule needs at least one condition that must apply.",
    }
}

pub fn nested_too_deeply() -> &'static str {
    match language() {
        De => "Die Bedingungen sind zu tief verschachtelt.",
        En => "The conditions are nested too deeply.",
    }
}

pub fn empty_group() -> &'static str {
    match language() {
        De => "Eine Gruppe von Bedingungen ist leer.",
        En => "A group of conditions is empty.",
    }
}

pub fn no_text() -> &'static str {
    match language() {
        De => "Bei einer Bedingung fehlt der Text.",
        En => "One condition still needs its text.",
    }
}

pub fn text_too_long(max: usize) -> String {
    match language() {
        De => format!("Ein Text darf höchstens {max} Zeichen lang sein."),
        En => format!("A text can be up to {max} characters long."),
    }
}

pub fn body_only_contains() -> &'static str {
    match language() {
        De => "Im Mailtext lässt sich nur nach „enthält“ suchen.",
        En => "The message text can only be checked with “contains”.",
    }
}

pub fn domain_only_for_people() -> &'static str {
    match language() {
        De => "Eine Domain gibt es nur bei Absendern und Empfängern.",
        En => "A domain is only possible for senders and recipients.",
    }
}

pub fn no_category_name() -> &'static str {
    match language() {
        De => "Bitte einen Namen für die Kategorie angeben.",
        En => "Please enter a name for the category.",
    }
}

pub fn too_many_categories(max: usize) -> String {
    match language() {
        De => format!("Eine Regel kann höchstens {max} Kategorien vergeben."),
        En => format!("A rule can add up to {max} categories."),
    }
}

pub fn category_too_long(max: usize) -> String {
    match language() {
        De => format!("Eine Kategorie darf höchstens {max} Zeichen lang sein."),
        En => format!("A category can be up to {max} characters long."),
    }
}

pub fn category_separators() -> &'static str {
    match language() {
        De => "Eine Kategorie darf kein Komma und kein Semikolon enthalten.",
        En => "A category can’t contain a comma or a semicolon.",
    }
}

// ---------- Aufräumen und Verlauf ----------

pub fn busy() -> &'static str {
    match language() {
        De => "Daylane räumt gerade schon Mails auf. Warte, bis das fertig ist, oder brich es ab.",
        En => "Daylane is already tidying up messages. Wait until it has finished, or cancel it.",
    }
}

pub fn folder_not_sortable() -> &'static str {
    match language() {
        De => "Dieser Ordner lässt sich nicht mit Regeln aufräumen.",
        En => "This folder can’t be tidied up with rules.",
    }
}

pub fn changed_since() -> &'static str {
    match language() {
        De => "Die Mail wurde inzwischen verändert und bleibt, wie sie ist.",
        En => "The message has been changed since and stays as it is.",
    }
}

// ---------- Sicherung ----------

pub fn backup_file() -> &'static str {
    match language() {
        De => "Daylane-Regeln.json",
        En => "Daylane rules.json",
    }
}

pub fn not_backed_up(reason: &str) -> String {
    match language() {
        De => format!("Die Regeln ließen sich nicht sichern: {reason}"),
        En => format!("The rules could not be backed up: {reason}"),
    }
}

pub fn backup_too_large() -> &'static str {
    match language() {
        De => "Die Datei ist zu groß für eine Sicherung von Regeln.",
        En => "The file is too large to be a backup of rules.",
    }
}

pub fn not_a_backup() -> &'static str {
    match language() {
        De => "Das ist keine Sicherung von Daylane-Regeln.",
        En => "This is not a backup of Daylane rules.",
    }
}

pub fn backup_newer_version() -> &'static str {
    match language() {
        De => "Die Datei stammt aus einer neueren Version von Daylane.",
        En => "The file comes from a newer version of Daylane.",
    }
}

pub fn backup_too_long(max: usize) -> String {
    match language() {
        De => format!("Die Datei enthält mehr als {max} Regeln und lässt sich nicht laden."),
        En => format!("The file contains more than {max} rules and can’t be loaded."),
    }
}

pub fn backup_damaged() -> &'static str {
    match language() {
        De => "Die Datei ist beschädigt.",
        En => "The file is damaged.",
    }
}

pub fn too_many_to_load(max: usize) -> String {
    match language() {
        De => format!("Mehr als {max} Regeln auf einmal gehen nicht."),
        En => format!("You can’t load more than {max} rules at once."),
    }
}

pub fn in_rule(name: &str, problem: &str) -> String {
    match language() {
        De => format!("„{name}“: {problem}"),
        En => format!("“{name}”: {problem}"),
    }
}
