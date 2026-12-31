//! Texte zu Terminen, Serien und den Zeiten der Teilnehmenden.

use super::language;
use crate::language::Language::{De, En};

pub fn gone() -> &'static str {
    match language() {
        De => "Diesen Termin gibt es nicht mehr.",
        En => "This event no longer exists.",
    }
}

pub fn not_found() -> &'static str {
    match language() {
        De => "Termin nicht gefunden",
        En => "Event not found",
    }
}

pub fn no_calendar() -> &'static str {
    match language() {
        De => "Der Kalender fehlt.",
        En => "The calendar is missing.",
    }
}

/// Name des Kalenders, der nur auf diesem Rechner liegt.
pub fn local_name() -> &'static str {
    match language() {
        De => "Lokaler Kalender",
        En => "Local calendar",
    }
}

// ---------- Prüfen eines Termins ----------

pub fn unknown_time_zone(time_zone: &str) -> String {
    match language() {
        De => format!("Unbekannte Zeitzone „{time_zone}“."),
        En => format!("Unknown time zone “{time_zone}”."),
    }
}

pub fn times_incomplete() -> &'static str {
    match language() {
        De => "Beginn und Ende brauchen Datum und Uhrzeit.",
        En => "The start and end need a date and time.",
    }
}

pub fn all_day_range() -> &'static str {
    match language() {
        De => "Ein ganztägiger Termin braucht ganze Tage und endet nach seinem Beginn.",
        En => "An all-day event needs whole days and ends after its start.",
    }
}

pub fn utc_missing() -> &'static str {
    match language() {
        De => "Beginn und Ende fehlen in UTC.",
        En => "The start and end are missing in UTC.",
    }
}

pub fn end_before_start() -> &'static str {
    match language() {
        De => "Das Ende liegt vor dem Beginn.",
        En => "The end is before the start.",
    }
}

pub fn unknown_show_as(value: &str) -> String {
    match language() {
        De => format!("Unbekannte Anzeige „{value}“."),
        En => format!("Unknown value for “Show as”: “{value}”."),
    }
}

pub fn reminder_too_early() -> &'static str {
    match language() {
        De => "Erinnerungen gehen bis zu zwei Wochen vorher.",
        En => "Reminders can be set up to two weeks before.",
    }
}

// ---------- Serien ----------

pub fn interval_range() -> &'static str {
    match language() {
        De => "Der Abstand der Wiederholung liegt zwischen 1 und 99.",
        En => "The interval must be between 1 and 99.",
    }
}

pub fn series_too_short() -> &'static str {
    match language() {
        De => "Die Serie endet vor ihrem ersten Termin.",
        En => "The series ends before its first event.",
    }
}

pub fn series_two_ends() -> &'static str {
    match language() {
        De => "Eine Serie endet an einem Tag oder nach einer Anzahl, nicht beides.",
        En => "A series ends on a date or after a number of occurrences, not both.",
    }
}

pub fn series_count_range() -> &'static str {
    match language() {
        De => "Eine Serie hat zwischen 1 und 999 Terminen.",
        En => "A series has between 1 and 999 occurrences.",
    }
}

pub fn weekdays_only_weekly() -> &'static str {
    match language() {
        De => "Wochentage gibt es nur bei wöchentlichen Serien.",
        En => "Days of the week are only available for weekly series.",
    }
}

pub fn first_weekday() -> &'static str {
    match language() {
        De => "Der Wochentag des ersten Termins gehört zur Serie.",
        En => "The series must include the day of the first event.",
    }
}

pub fn not_a_series() -> &'static str {
    match language() {
        De => "Der Termin gehört zu keiner Serie.",
        En => "The event isn’t part of a series.",
    }
}

pub fn series_times_unreadable() -> &'static str {
    match language() {
        De => "Die Zeiten der Serie sind unlesbar.",
        En => "The times of the series could not be read.",
    }
}

pub fn series_keeps_day() -> &'static str {
    match language() {
        De => "Bei einer ganzen Serie lassen sich nur Uhrzeit und Dauer ändern, nicht der Tag.",
        En => "For a whole series, you can change the start time and duration, but not the day.",
    }
}

pub fn teams_whole_series() -> &'static str {
    match language() {
        De => "Eine Teams-Besprechung wird nur die ganze Serie, nicht ein einzelner Termin daraus.",
        En => "Only the whole series can become a Teams meeting, not a single event in it.",
    }
}

// ---------- Was der Kalender oder die eigene Rolle nicht zulässt ----------

pub fn events_fixed() -> &'static str {
    match language() {
        De => "In diesem Kalender lassen sich keine Termine ändern.",
        En => "Events can’t be changed in this calendar.",
    }
}

pub fn no_new_events() -> &'static str {
    match language() {
        De => "In diesem Kalender lassen sich keine Termine anlegen.",
        En => "Events can’t be created in this calendar.",
    }
}

pub fn no_teams_meetings() -> &'static str {
    match language() {
        De => "In diesem Kalender lassen sich keine Teams-Besprechungen anlegen.",
        En => "Teams meetings can’t be created in this calendar.",
    }
}

pub fn no_invitations() -> &'static str {
    match language() {
        De => "Aus dem lokalen Kalender lässt sich niemand einladen.",
        En => "You can’t invite anyone from the local calendar.",
    }
}

pub fn only_organizer() -> &'static str {
    match language() {
        De => {
            "Nur wer eingeladen hat, kann den Termin ändern. Antworte stattdessen auf die Einladung."
        }
        En => "Only the organiser can change this event. Respond to the invitation instead.",
    }
}

pub fn own_event() -> &'static str {
    match language() {
        De => "Auf eigene Termine gibt es nichts zu antworten.",
        En => "You can’t respond to your own events.",
    }
}

// ---------- Zeiträume und Zeiten der Teilnehmenden ----------

pub fn range_not_utc() -> &'static str {
    match language() {
        De => "Zeitraum muss in UTC angegeben sein",
        En => "The time range must be given in UTC",
    }
}

pub fn range_too_long() -> &'static str {
    match language() {
        De => "Zeitraum muss in UTC angegeben und kürzer als 62 Tage sein",
        En => "The time range must be given in UTC and be shorter than 62 days",
    }
}

pub fn too_many_attendees(max: usize) -> String {
    match language() {
        De => format!("Zeiten gibt es für höchstens {max} Personen auf einmal."),
        En => format!("Availability can be loaded for up to {max} people at a time."),
    }
}

pub fn invalid_attendee(address: &str) -> String {
    match language() {
        De => format!("Keine gültige Mailadresse: {address}"),
        En => format!("Not a valid email address: {address}"),
    }
}

pub fn availability_refused() -> &'static str {
    match language() {
        De => {
            "Microsoft gibt für dieses Konto keine Zeiten anderer heraus. Mit \
             privaten Microsoft-Konten geht das nicht."
        }
        En => {
            "Microsoft doesn’t provide other people’s availability to this account. \
             This isn’t possible with personal Microsoft accounts."
        }
    }
}
