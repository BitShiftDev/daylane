//! Erinnerungen an Termine: wann sie fällig sind und was die Meldung sagt.
//!
//! Termine liegen in UTC vor; nur ganztägige beginnen um Mitternacht in
//! Ortszeit, deshalb braucht es hier die Zeitzone des Systems. Die Texte
//! nennen Uhrzeiten ebenfalls in Ortszeit.

use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;

use super::{Kind, Note, Target};
use crate::civil;
use crate::model::Event;
use crate::texts;

/// Verpasste Erinnerungen bis so weit zurück werden nachgeholt (Sekunden).
pub const CATCH_UP_SECS: i64 = 15 * 60;

/// Takt, in dem nach fälligen Erinnerungen gesehen wird.
pub const TICK: std::time::Duration = std::time::Duration::from_secs(30);

/// Längste Erinnerung, die Outlook anbietet (vier Wochen), in Sekunden.
const MAX_REMINDER_SECS: i64 = 4 * 7 * 24 * 60 * 60;

/// Spielraum für ganztägige Termine: Ihr Beginn steht als UTC-Mitternacht in
/// der Datenbank, Ortszeiten weichen davon bis zu 14 Stunden ab.
const ALL_DAY_SLACK_SECS: i64 = 24 * 60 * 60;

/// Zeitraum `[start, end)` (UTC im Format der Termine), in dem Termine
/// beginnen können, deren Erinnerung jetzt fällig ist.
pub fn candidate_window(now: i64) -> (String, String) {
    (
        civil::format_utc(now - CATCH_UP_SECS - ALL_DAY_SLACK_SECS),
        civil::format_utc(now + MAX_REMINDER_SECS + ALL_DAY_SLACK_SECS + 1),
    )
}

/// Beginn des Termins in Sekunden seit 1970; ganztägige um Mitternacht in `tz`.
pub fn start_instant(event: &Event, tz: &TimeZone) -> Option<i64> {
    let start = event.start.as_deref()?;
    if event.is_all_day != Some(true) {
        return civil::parse_utc(start);
    }
    let date = local_date(start.get(..10)?)?;
    let midnight = date.to_zoned_datetime(tz.clone()).ok()?;
    Some(midnight.timestamp().as_second())
}

fn local_date(value: &str) -> Option<Date> {
    let (year, month, day) = civil::parse_date(value)?;
    Date::new(
        i16::try_from(year).ok()?,
        i8::try_from(month).ok()?,
        i8::try_from(day).ok()?,
    )
    .ok()
}

/// Zeitpunkt der Erinnerung; `None` ohne Erinnerung.
pub fn reminder_instant(event: &Event, tz: &TimeZone) -> Option<i64> {
    if event.is_reminder_on != Some(true) {
        return None;
    }
    let minutes = event.reminder_minutes.filter(|m| *m >= 0)?;
    Some(start_instant(event, tz)? - minutes * 60)
}

/// Fällig ist eine Erinnerung, deren Zeitpunkt erreicht und höchstens
/// `CATCH_UP_SECS` vorbei ist.
pub fn is_due(event: &Event, now: i64, tz: &TimeZone) -> bool {
    reminder_instant(event, tz).is_some_and(|at| at <= now && at > now - CATCH_UP_SECS)
}

/// Die fälligen unter den Kandidaten, in ihrer Reihenfolge.
pub fn due<'a>(events: &'a [Event], now: i64, tz: &TimeZone) -> Vec<&'a Event> {
    events.iter().filter(|e| is_due(e, now, tz)).collect()
}

/// Meldung zu einer fälligen Erinnerung.
pub fn reminder_note(account_id: &str, event: &Event, now: i64, tz: &TimeZone) -> Option<Note> {
    let start = start_instant(event, tz)?;
    let title = event
        .subject
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| texts::notify::untitled())
        .to_owned();
    let mut body = if event.is_all_day == Some(true) {
        texts::notify::all_day(&day_label(start, now, tz))
    } else {
        timed_label(event, start, now, tz)
    };
    if let Some(location) = event
        .location
        .as_deref()
        .map(str::trim)
        .filter(|l| !l.is_empty())
    {
        body.push('\n');
        body.push_str(location);
    }
    Some(Note {
        kind: Kind::Reminder,
        title,
        body,
        target: Target::Event {
            account_id: account_id.to_owned(),
            event_id: event.id.clone(),
            start: event.start.clone()?,
            all_day: event.is_all_day == Some(true),
        },
    })
}

/// „Beginnt in 15 Minuten · 10:00–10:30“, „Jetzt · …“, „Morgen · …“.
fn timed_label(event: &Event, start: i64, now: i64, tz: &TimeZone) -> String {
    let until = start - now;
    let when = if until.abs() < 60 {
        texts::notify::now().to_owned()
    } else if until < 0 {
        texts::notify::started_ago((-until + 30) / 60)
    } else if until < 60 * 60 {
        texts::notify::starts_in((until + 30) / 60)
    } else {
        capitalize(&day_label(start, now, tz))
    };
    let end = event
        .end
        .as_deref()
        .and_then(civil::parse_utc)
        .filter(|end| *end > start);
    match end {
        Some(end) => format!("{when} · {}–{}", clock(start, tz), clock(end, tz)),
        None => format!("{when} · {}", clock(start, tz)),
    }
}

/// „heute“, „morgen“ oder „Mi., 17.12.“, vom Tag von `now` aus gesehen.
fn day_label(at: i64, now: i64, tz: &TimeZone) -> String {
    let (Some(day), Some(today)) = (date_at(at, tz), date_at(now, tz)) else {
        return String::new();
    };
    match today.until(day).map(|span| span.get_days()) {
        Ok(0) => texts::notify::today().to_owned(),
        Ok(1) => texts::notify::tomorrow().to_owned(),
        _ => texts::notify::date(day),
    }
}

fn date_at(at: i64, tz: &TimeZone) -> Option<Date> {
    Some(
        Timestamp::from_second(at)
            .ok()?
            .to_zoned_datetime(tz.clone())
            .date(),
    )
}

/// Uhrzeit in Ortszeit.
fn clock(at: i64, tz: &TimeZone) -> String {
    match Timestamp::from_second(at) {
        Ok(ts) => {
            let local = ts.to_zoned_datetime(tz.clone());
            texts::notify::clock(local.hour(), local.minute())
        }
        Err(_) => String::new(),
    }
}

fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::tests_support::{in_english, in_english_of};

    fn berlin() -> TimeZone {
        TimeZone::get("Europe/Berlin").expect("Zeitzonendaten des Systems")
    }

    fn at(utc: &str) -> i64 {
        civil::parse_utc(utc).unwrap()
    }

    fn timed(id: &str, start: &str, end: &str, minutes: i64) -> Event {
        Event {
            id: id.into(),
            calendar_id: "cal".into(),
            subject: Some(format!("Termin {id}")),
            start: Some(start.into()),
            end: Some(end.into()),
            is_all_day: Some(false),
            is_reminder_on: Some(true),
            reminder_minutes: Some(minutes),
            ..Event::default()
        }
    }

    fn all_day(id: &str, date: &str, minutes: i64) -> Event {
        Event {
            is_all_day: Some(true),
            ..timed(
                id,
                &format!("{date}T00:00:00Z"),
                &format!("{date}T00:00:00Z"),
                minutes,
            )
        }
    }

    #[test]
    fn timed_reminder_is_due_from_its_time_for_fifteen_minutes() {
        let tz = berlin();
        let event = timed("a", "2026-12-17T09:00:00Z", "2026-12-17T09:30:00Z", 15);
        assert_eq!(
            reminder_instant(&event, &tz),
            Some(at("2026-12-17T08:45:00Z"))
        );
        assert!(!is_due(&event, at("2026-12-17T08:44:59Z"), &tz));
        assert!(is_due(&event, at("2026-12-17T08:45:00Z"), &tz));
        // Verpasst, aber noch nachzuholen.
        assert!(is_due(&event, at("2026-12-17T08:59:59Z"), &tz));
        assert!(!is_due(&event, at("2026-12-17T09:00:00Z"), &tz));
    }

    #[test]
    fn without_reminder_nothing_is_due() {
        let tz = berlin();
        let mut event = timed("a", "2026-12-17T09:00:00Z", "2026-12-17T09:30:00Z", 15);
        event.is_reminder_on = Some(false);
        assert_eq!(reminder_instant(&event, &tz), None);
        event.is_reminder_on = Some(true);
        event.reminder_minutes = None;
        assert!(!is_due(&event, at("2026-12-17T08:50:00Z"), &tz));
    }

    #[test]
    fn all_day_reminder_counts_from_local_midnight() {
        let tz = berlin();
        // Tag vorher um 12 Uhr Ortszeit: 18 Stunden vor Mitternacht (MEZ, UTC+1).
        let event = all_day("h", "2026-12-17", 18 * 60);
        assert_eq!(start_instant(&event, &tz), Some(at("2026-12-16T23:00:00Z")));
        assert_eq!(
            reminder_instant(&event, &tz),
            Some(at("2026-12-16T05:00:00Z"))
        );
        // Im Sommer gilt MESZ (UTC+2).
        let summer = all_day("s", "2026-07-01", 0);
        assert_eq!(
            start_instant(&summer, &tz),
            Some(at("2026-06-30T22:00:00Z"))
        );
        // Am Tag der Umstellung beginnt der Tag noch in MEZ.
        let switch = all_day("d", "2026-03-29", 0);
        assert_eq!(
            start_instant(&switch, &tz),
            Some(at("2026-03-28T23:00:00Z"))
        );
    }

    #[test]
    fn candidate_window_covers_all_day_events_and_long_reminders() {
        let tz = berlin();
        let now = at("2026-12-16T23:05:00Z");
        let (from, to) = candidate_window(now);
        // Ganztägig am 17.: in Berlin schon begonnen, in UTC erst später.
        let event = all_day("h", "2026-12-17", 0);
        assert!(is_due(&event, now, &tz));
        let start = event.start.as_deref().unwrap();
        assert!(from.as_str() <= start && start < to.as_str());
        // Vier Wochen vorher.
        let far = timed(
            "f",
            "2027-01-13T23:00:00Z",
            "2027-01-14T00:00:00Z",
            4 * 7 * 24 * 60,
        );
        assert!(is_due(&far, at("2026-12-16T23:00:00Z"), &tz));
        let start = far.start.as_deref().unwrap();
        assert!(start < to.as_str());
    }

    #[test]
    fn due_keeps_order_and_drops_the_rest() {
        let tz = berlin();
        let events = [
            timed("a", "2026-12-17T09:00:00Z", "2026-12-17T09:30:00Z", 15),
            timed("b", "2026-12-17T10:00:00Z", "2026-12-17T10:30:00Z", 15),
            timed("c", "2026-12-17T09:10:00Z", "2026-12-17T09:30:00Z", 30),
        ];
        let due = due(&events, at("2026-12-17T08:50:00Z"), &tz);
        assert_eq!(
            due.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(),
            ["a", "c"]
        );
    }

    #[test]
    fn notes_say_when_in_local_time() {
        let tz = berlin();
        let mut event = timed("a", "2026-12-17T09:00:00Z", "2026-12-17T09:30:00Z", 15);
        event.location = Some(" Raum 4 ".into());
        let note = reminder_note("user-1", &event, at("2026-12-17T08:45:00Z"), &tz).unwrap();
        assert_eq!(note.kind, Kind::Reminder);
        assert_eq!(note.title, "Termin a");
        assert_eq!(note.body, "Beginnt in 15 Minuten · 10:00–10:30\nRaum 4");
        assert_eq!(
            note.target,
            Target::Event {
                account_id: "user-1".into(),
                event_id: "a".into(),
                start: "2026-12-17T09:00:00Z".into(),
                all_day: false
            }
        );

        let body = |now: &str| reminder_note("user-1", &event, at(now), &tz).unwrap().body;
        assert!(body("2026-12-17T08:59:30Z").starts_with("Jetzt · 10:00"));
        assert!(body("2026-12-17T08:59:00Z").starts_with("Beginnt in 1 Minute ·"));
        assert!(body("2026-12-17T09:05:00Z").starts_with("Hat vor 5 Minuten begonnen ·"));
        assert!(body("2026-12-17T07:00:00Z").starts_with("Heute · 10:00–10:30"));
        assert!(body("2026-12-16T09:00:00Z").starts_with("Morgen · 10:00"));
        assert!(body("2026-12-14T09:00:00Z").starts_with("Do., 17.12. · 10:00"));
    }

    #[test]
    fn notes_for_all_day_events_and_without_subject() {
        let tz = berlin();
        let mut event = all_day("h", "2026-12-17", 18 * 60);
        event.subject = Some("  ".into());
        let note = reminder_note("user-1", &event, at("2026-12-16T05:00:00Z"), &tz).unwrap();
        assert_eq!(note.title, "(Ohne Titel)");
        assert_eq!(note.body, "Ganztägig, morgen");
        let note = reminder_note("user-1", &event, at("2026-12-16T23:30:00Z"), &tz).unwrap();
        assert_eq!(note.body, "Ganztägig, heute");
    }

    #[test]
    fn notes_speak_english() {
        let _english = in_english();
        let tz = berlin();
        let mut event = timed("a", "2026-12-17T09:00:00Z", "2026-12-17T14:30:00Z", 15);
        event.subject = None;
        let note = |event: &Event, now| reminder_note("user-1", event, at(now), &tz).unwrap();
        assert_eq!(note(&event, "2026-12-17T08:45:00Z").title, "(No title)");
        for (now, when) in [
            ("2026-12-17T08:45:00Z", "Starts in 15 minutes"),
            ("2026-12-17T08:59:00Z", "Starts in 1 minute"),
            ("2026-12-17T08:59:30Z", "Now"),
            ("2026-12-17T09:01:00Z", "Started 1 minute ago"),
            ("2026-12-17T09:05:00Z", "Started 5 minutes ago"),
            ("2026-12-17T07:00:00Z", "Today"),
            ("2026-12-16T09:00:00Z", "Tomorrow"),
            ("2026-12-14T09:00:00Z", "Thu 17 Dec"),
        ] {
            assert_eq!(note(&event, now).body, format!("{when} · 10:00–15:30"));
        }

        let event = all_day("h", "2026-12-17", 18 * 60);
        for (now, body) in [
            ("2026-12-16T23:30:00Z", "All day, today"),
            ("2026-12-16T05:00:00Z", "All day, tomorrow"),
            ("2026-12-14T05:00:00Z", "All day, Thu 17 Dec"),
        ] {
            assert_eq!(note(&event, now).body, body);
        }
    }

    #[test]
    fn times_and_dates_follow_the_region() {
        let _american = in_english_of("US");
        let tz = berlin();
        let event = timed("a", "2026-12-17T09:00:00Z", "2026-12-17T14:30:00Z", 15);
        let body = |now| reminder_note("user-1", &event, at(now), &tz).unwrap().body;
        assert_eq!(body("2026-12-16T09:00:00Z"), "Tomorrow · 10:00 AM–3:30 PM");
        assert_eq!(
            body("2026-12-14T09:00:00Z"),
            "Thu, Dec 17 · 10:00 AM–3:30 PM"
        );
    }
}
