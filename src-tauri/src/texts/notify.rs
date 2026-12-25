//! Texte der Benachrichtigungen: neue Mails und Erinnerungen an Termine.

use jiff::civil::Date;

use super::{format, language};
use crate::language::Language::{De, En};

/// Knopf einer Meldung; was er öffnet, steht in ihr.
pub fn open() -> &'static str {
    match language() {
        De => "Öffnen",
        En => "Open",
    }
}

// ---------- Neue Mails ----------

/// Titel, wenn mehrere Mails eine Meldung teilen.
pub fn new_messages(count: usize) -> String {
    match (language(), count) {
        (De, 1) => "1 neue Mail".into(),
        (De, _) => format!("{count} neue Mails"),
        (En, 1) => "1 new message".into(),
        (En, _) => format!("{count} new messages"),
    }
}

/// Von wem sie sind: die ersten Namen und wie viele Absender noch dazukommen.
pub fn from_senders(shown: &[String], more: usize) -> String {
    match language() {
        De => {
            let shown = shown.join(", ");
            match more {
                0 => format!("Von {shown}"),
                1 => format!("Von {shown} und einem weiteren Absender"),
                _ => format!("Von {shown} und {more} weiteren"),
            }
        }
        En => {
            let more = match more {
                0 => None,
                1 => Some("1 other".to_owned()),
                _ => Some(format!("{more} others")),
            };
            let all: Vec<String> = shown.iter().cloned().chain(more).collect();
            format!("From {}", format::list(&all))
        }
    }
}

pub fn unknown_sender() -> &'static str {
    match language() {
        De => "Unbekannter Absender",
        En => "Unknown sender",
    }
}

pub fn no_subject() -> &'static str {
    match language() {
        De => "(Kein Betreff)",
        En => "(no subject)",
    }
}

// ---------- Erinnerungen ----------

pub fn untitled() -> &'static str {
    match language() {
        De => "(Ohne Titel)",
        En => "(No title)",
    }
}

/// `day` ist [`today`], [`tomorrow`] oder [`date`].
pub fn all_day(day: &str) -> String {
    match language() {
        De => format!("Ganztägig, {day}"),
        En => format!("All day, {day}"),
    }
}

pub fn now() -> &'static str {
    match language() {
        De => "Jetzt",
        En => "Now",
    }
}

pub fn starts_in(minutes: i64) -> String {
    match (language(), minutes) {
        (De, 1) => "Beginnt in 1 Minute".into(),
        (De, _) => format!("Beginnt in {minutes} Minuten"),
        (En, 1) => "Starts in 1 minute".into(),
        (En, _) => format!("Starts in {minutes} minutes"),
    }
}

pub fn started_ago(minutes: i64) -> String {
    match (language(), minutes) {
        (De, 1) => "Hat vor 1 Minute begonnen".into(),
        (De, _) => format!("Hat vor {minutes} Minuten begonnen"),
        (En, 1) => "Started 1 minute ago".into(),
        (En, _) => format!("Started {minutes} minutes ago"),
    }
}

/// Mitten im Satz; am Anfang schreibt ihn der Aufrufer groß.
pub fn today() -> &'static str {
    match language() {
        De => "heute",
        En => "today",
    }
}

/// Wie [`today`].
pub fn tomorrow() -> &'static str {
    match language() {
        De => "morgen",
        En => "tomorrow",
    }
}

/// Ein anderer Tag: `Do., 17.12.` oder `Thu 17 Dec`.
pub fn date(date: Date) -> String {
    match language() {
        De => {
            const DAYS: [&str; 7] = ["Mo.", "Di.", "Mi.", "Do.", "Fr.", "Sa.", "So."];
            let weekday = DAYS[date.weekday().to_monday_zero_offset() as usize];
            format!("{weekday}, {}.{}.", date.day(), date.month())
        }
        En => format::short_date(date),
    }
}

/// Uhrzeit: `09:05`, je nach Region auch `9:05 AM`.
pub fn clock(hour: i8, minute: i8) -> String {
    match language() {
        De => format!("{hour:02}:{minute:02}"),
        En => format::clock(hour, minute),
    }
}
