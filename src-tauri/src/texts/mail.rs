//! Texte rund um Mails: Aktionen, Schreiben, Postausgang und Abwesenheitsnotiz.

use jiff::civil::DateTime;

use super::{format, language};
use crate::language::Language::{De, En};

pub fn gone() -> &'static str {
    match language() {
        De => "Die Mail gibt es nicht mehr.",
        En => "This message no longer exists.",
    }
}

pub fn search_replaced() -> &'static str {
    match language() {
        De => "Eine neue Suche hat diese beendet.",
        En => "A new search has ended this one.",
    }
}

pub fn sender_without_address() -> &'static str {
    match language() {
        De => "Der Absender hat keine Adresse.",
        En => "The sender has no address.",
    }
}

// ---------- Aktionen und eigene Änderungen ----------

pub fn no_archive() -> &'static str {
    match language() {
        De => "Das Postfach hat keinen Archivordner.",
        En => "The mailbox has no archive folder.",
    }
}

pub fn no_target() -> &'static str {
    match language() {
        De => "Den Zielordner gibt es nicht.",
        En => "The target folder doesn’t exist.",
    }
}

pub fn place_not_given() -> &'static str {
    match language() {
        De => "Dorthin lassen sich bei Gmail keine Mails verschieben.",
        En => "Gmail doesn’t let you move messages there.",
    }
}

pub fn trash_empties_itself() -> &'static str {
    match language() {
        De => "Im Papierkorb löscht Gmail Mails nach 30 Tagen selbst.",
        En => "Gmail deletes messages in the trash after 30 days.",
    }
}

pub fn label_given_and_taken() -> &'static str {
    match language() {
        De => "Ein Label lässt sich nicht zugleich geben und nehmen.",
        En => "A label can’t be added and removed at the same time.",
    }
}

pub fn too_many_labels(most: usize) -> String {
    match language() {
        De => format!("Auf einmal lassen sich höchstens {most} Labels ändern."),
        En => format!("You can change at most {most} labels at once."),
    }
}

pub fn target_gone() -> &'static str {
    match language() {
        De => "Den Zielordner gibt es nicht mehr.",
        En => "The target folder no longer exists.",
    }
}

pub fn change_gone() -> &'static str {
    match language() {
        De => "Die Änderung wartet nicht mehr.",
        En => "The change is no longer pending.",
    }
}

pub fn not_discarded() -> &'static str {
    match language() {
        De => {
            "Die Änderung ist noch nicht verworfen. Versuch es erneut, sobald die Verbindung wieder steht."
        }
        En => "The change hasn’t been discarded yet. Try again once the connection is back.",
    }
}

pub fn plan_time_invalid() -> &'static str {
    match language() {
        De => "Der Zeitpunkt ist ungültig.",
        En => "The time is not valid.",
    }
}

pub fn only_inbox_planned() -> &'static str {
    match language() {
        De => "Einplanen lassen sich nur Mails im Posteingang.",
        En => "Only messages in the inbox can be scheduled.",
    }
}

// ---------- Schreiben und Senden ----------

pub fn no_recipient() -> &'static str {
    match language() {
        De => "Die Mail braucht mindestens einen Empfänger.",
        En => "The message needs at least one recipient.",
    }
}

pub fn no_source() -> &'static str {
    match language() {
        De => "Antworten und Weiterleitungen brauchen eine Bezugsmail.",
        En => "Replies and forwarded messages need an original message.",
    }
}

pub fn draft_gone() -> &'static str {
    match language() {
        De => "Den Entwurf gibt es nicht mehr.",
        En => "This draft no longer exists.",
    }
}

pub fn draft_queued() -> &'static str {
    match language() {
        De => "Diese Mail wartet im Postausgang. Über „Bearbeiten“ holst du sie dort zurück.",
        En => "This message is waiting in the outbox. Use “Edit” there to bring it back.",
    }
}

pub fn draft_sent() -> &'static str {
    match language() {
        De => "Diese Mail ist schon gesendet und kein Entwurf mehr.",
        En => "This message has already been sent and is no longer a draft.",
    }
}

pub fn draft_encrypted() -> &'static str {
    match language() {
        De => "Dieser Entwurf ist verschlüsselt. Daylane kann ihn nicht fortsetzen.",
        En => "This draft is encrypted. Daylane can't continue it.",
    }
}

pub fn files_at_provider() -> &'static str {
    match language() {
        De => {
            "Dieser Entwurf hat Anhänge, die nur im Postfach liegen. Lade sie \
             herunter und hänge sie an eine neue Mail an."
        }
        En => {
            "This draft has attachments that are only stored in the mailbox. \
             Download them and attach them to a new message."
        }
    }
}

pub fn send_time_invalid() -> &'static str {
    match language() {
        De => "Ungültiger Zeitpunkt",
        En => "Invalid time",
    }
}

pub fn send_time_past() -> &'static str {
    match language() {
        De => "Dieser Zeitpunkt ist schon vorbei.",
        En => "This time has already passed.",
    }
}

pub fn already_sending() -> &'static str {
    match language() {
        De => "Die Mail ist schon unterwegs und lässt sich nicht mehr zurückholen.",
        En => "The message is already on its way and can’t be brought back.",
    }
}

pub fn not_in_outbox() -> &'static str {
    match language() {
        De => "Die Mail ist nicht mehr in der Outbox.",
        En => "The message is no longer in the outbox.",
    }
}

pub fn outbox_entry_missing() -> &'static str {
    match language() {
        De => "Outbox-Eintrag fehlt",
        En => "Outbox entry missing",
    }
}

pub fn unknown_outbox_kind(kind: &str) -> String {
    match language() {
        De => format!("Unbekannte Art in der Outbox: {kind}"),
        En => format!("Unknown kind in the outbox: {kind}"),
    }
}

pub fn draft_recreated() -> &'static str {
    match language() {
        De => "Entwurf neu angelegt",
        En => "Draft created again",
    }
}

// ---------- Zitat unter einer Antwort oder Weiterleitung ----------

/// Was im Kopf des Zitats vor Absender, Zeitpunkt, Empfängern, Kopien und Betreff steht.
pub fn quote_labels() -> [&'static str; 5] {
    match language() {
        De => ["Von", "Gesendet", "An", "Cc", "Betreff"],
        En => ["From", "Sent", "To", "Cc", "Subject"],
    }
}

/// `Freitag, 25. Dezember 2026 10:00` oder `Friday, 25 December 2026 10:00`.
pub fn quoted_time(at: DateTime) -> String {
    let date = at.date();
    match language() {
        De => {
            const DAYS: [&str; 7] = [
                "Montag",
                "Dienstag",
                "Mittwoch",
                "Donnerstag",
                "Freitag",
                "Samstag",
                "Sonntag",
            ];
            const MONTHS: [&str; 12] = [
                "Januar",
                "Februar",
                "März",
                "April",
                "Mai",
                "Juni",
                "Juli",
                "August",
                "September",
                "Oktober",
                "November",
                "Dezember",
            ];
            format!(
                "{}, {}. {} {} {:02}:{:02}",
                DAYS[date.weekday().to_monday_zero_offset() as usize],
                date.day(),
                MONTHS[date.month() as usize - 1],
                date.year(),
                at.hour(),
                at.minute(),
            )
        }
        En => format!(
            "{} {}",
            format::long_date(date),
            format::clock(at.hour(), at.minute())
        ),
    }
}

// ---------- Abwesenheitsnotiz ----------

pub fn reply_end_before_start() -> &'static str {
    match language() {
        De => "Das Ende muss nach dem Beginn liegen",
        En => "The end must be after the start",
    }
}

pub fn reply_times_missing() -> &'static str {
    match language() {
        De => "Beginn und Ende fehlen",
        En => "The start and end are missing",
    }
}
