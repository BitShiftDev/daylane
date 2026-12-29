//! Rechnet einen Termin des lokalen Kalenders in das um, was Ansichten und
//! Erinnerungen brauchen: Zeiten in UTC und bei Serien die einzelnen Vorkommen.
//! Bei anderen Kalendern macht das der Anbieter; die Regeln sind dieselben.

use jiff::civil::DateTime;
use jiff::tz::TimeZone;

use crate::civil::{
    civil_from_days, days_from_civil, format_utc, format_wall, parse_date, parse_wall, weekday,
};
use crate::db::LocalEvent;
use crate::model::{BodyType, Event, EventFields, MessageBody, Recurrence, RecurrenceKind};

const DAY: i64 = 86_400;

/// Beginnt mit dem Tag 1970-01-01, wie überall in [`crate::civil`].
type Day = i64;

/// Die Zeitzone zu einem Namen aus der Oberfläche; `None`, wenn das System sie nicht kennt.
pub fn time_zone(name: &str) -> Option<TimeZone> {
    TimeZone::get(name).ok()
}

/// Der Termin selbst oder die Vorkommen der Serie. Vorkommen außerhalb von
/// `[from, until)` (Sekunden seit 1970) fehlen, einzeln geänderte sind immer dabei.
pub fn events(event: &LocalEvent, calendar_id: &str, from: i64, until: i64) -> Vec<Event> {
    let Some(span) = Span::of(&event.fields) else {
        return Vec::new();
    };
    let Some(recurrence) = &event.recurrence else {
        let (start, end) = span.bounds();
        let row = row(&event.fields, calendar_id, start, end);
        return vec![Event {
            id: event.id.clone(),
            event_type: Some("singleInstance".into()),
            ..row
        }];
    };
    let mut rows = Vec::new();
    for day in days(span.start.div_euclid(DAY), recurrence) {
        let (start, end) = span.on(day);
        if start >= until {
            break;
        }
        let name = day_name(day);
        let own = event.exceptions.get(&name);
        let (kind, row) = match own {
            // Dieses Vorkommen ist gelöscht.
            Some(None) => continue,
            Some(Some(change)) => {
                let mut fields = event.fields.clone();
                fields.merge(change);
                let moved = change.start.is_some() || change.end.is_some();
                let (start, end) = moved
                    .then(|| Span::of(&fields).map(|span| span.bounds()))
                    .flatten()
                    .unwrap_or((start, end));
                ("exception", row(&fields, calendar_id, start, end))
            }
            None if end <= from && start < from => continue,
            None => ("occurrence", row(&event.fields, calendar_id, start, end)),
        };
        rows.push(Event {
            id: occurrence_id(&event.id, &name),
            series_master_id: Some(event.id.clone()),
            event_type: Some(kind.into()),
            ..row
        });
    }
    rows
}

pub fn occurrence_id(series_id: &str, day: &str) -> String {
    format!("{series_id}:{day}")
}

/// Der Tag hinter der ID eines Vorkommens, Rückweg zu `occurrence_id`.
pub fn occurrence_day<'a>(series_id: &str, id: &'a str) -> Option<&'a str> {
    let day = id.strip_prefix(series_id)?.strip_prefix(':')?;
    parse_date(day).map(|_| day)
}

fn day_name(day: Day) -> String {
    let (y, m, d) = civil_from_days(day);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Beginn und Ende eines Termins in Ortszeit, als Sekunden ohne Zone.
struct Span {
    start: i64,
    end: i64,
    /// `None` bei ganztägigen Terminen: Sie gelten überall am selben Tag.
    zones: Option<(TimeZone, TimeZone)>,
}

impl Span {
    fn of(fields: &EventFields) -> Option<Self> {
        let (start, end) = (fields.start.as_ref()?, fields.end.as_ref()?);
        // Fehlt eine Zone dem System inzwischen, stimmt seine eigene am ehesten.
        let zone = |name: &str| time_zone(name).unwrap_or_else(TimeZone::system);
        Some(Self {
            start: parse_wall(&start.date_time)?,
            end: parse_wall(&end.date_time)?,
            zones: (fields.is_all_day != Some(true))
                .then(|| (zone(&start.time_zone), zone(&end.time_zone))),
        })
    }

    /// Beginn und Ende in UTC.
    fn bounds(&self) -> (i64, i64) {
        match &self.zones {
            Some((start, end)) => (to_utc(self.start, start), to_utc(self.end, end)),
            None => (self.start, self.end),
        }
    }

    /// Dasselbe für das Vorkommen am Tag `day`: gleiche Uhrzeit, gleiche Dauer,
    /// auch über eine Zeitumstellung hinweg.
    fn on(&self, day: Day) -> (i64, i64) {
        let start = day * DAY + self.start.rem_euclid(DAY);
        let start = match &self.zones {
            Some((zone, _)) => to_utc(start, zone),
            None => start,
        };
        (start, start + (self.end - self.start))
    }
}

/// Eine Uhrzeit, die bei der Zeitumstellung ausfällt, gilt eine Stunde später; von
/// einer doppelten zählt die erste.
fn to_utc(wall: i64, zone: &TimeZone) -> i64 {
    format_wall(wall)
        .parse::<DateTime>()
        .ok()
        .and_then(|time| zone.to_ambiguous_timestamp(time).compatible().ok())
        .map_or(wall, |time| time.as_second())
}

/// Die Tage einer Serie, die am Tag `first` beginnt. Ohne Ende hört sie nie auf.
fn days(first: Day, recurrence: &Recurrence) -> impl Iterator<Item = Day> + use<> {
    let interval = i64::from(recurrence.interval.max(1));
    let (year, month, day) = civil_from_days(first);
    let steps = (0i64..).step_by(interval as usize);
    let days: Box<dyn Iterator<Item = Day>> = match recurrence.kind {
        RecurrenceKind::Daily => Box::new(steps.map(move |n| first + n)),
        RecurrenceKind::Weekly => {
            let own = weekday(year, month, day);
            let mut weekdays = recurrence.weekdays.clone();
            weekdays.push(own);
            weekdays.sort_unstable();
            weekdays.dedup();
            // Wochen beginnen am Montag, wie bei neuen Serien in Outlook.
            let monday = first - own as i64;
            Box::new(
                steps
                    .flat_map(move |week| {
                        let monday = monday + week * 7;
                        weekdays.clone().into_iter().map(move |d| monday + d as i64)
                    })
                    .filter(move |day| *day >= first),
            )
        }
        RecurrenceKind::Monthly => Box::new(steps.map(move |n| same_day(year, month + n, day))),
        RecurrenceKind::Yearly => Box::new(steps.map(move |n| same_day(year + n, month, day))),
    };
    let last = recurrence
        .until
        .as_deref()
        .and_then(parse_date)
        .map_or(Day::MAX, |(y, m, d)| days_from_civil(y, m, d));
    let count = recurrence.count.map_or(usize::MAX, |n| n as usize);
    days.take_while(move |day| *day <= last).take(count)
}

/// Der Tag `day` im Monat `month`, der auch über 12 liegen darf. Fehlt er dort, gilt
/// wie in Outlook der letzte.
fn same_day(year: i64, month: i64, day: i64) -> Day {
    let index = year * 12 + month - 1;
    let first_of = |index: i64| days_from_civil(index.div_euclid(12), index.rem_euclid(12) + 1, 1);
    (first_of(index) + day - 1).min(first_of(index + 1) - 1)
}

fn row(fields: &EventFields, calendar_id: &str, start: i64, end: i64) -> Event {
    let filled = |text: &Option<String>| text.clone().filter(|t| !t.is_empty());
    Event {
        calendar_id: calendar_id.to_owned(),
        subject: fields.subject.clone(),
        body: filled(&fields.body_html).map(|content| MessageBody {
            content_type: BodyType::Html,
            content,
        }),
        start: Some(format_utc(start)),
        end: Some(format_utc(end)),
        is_all_day: Some(fields.is_all_day == Some(true)),
        location: filled(&fields.location),
        response_status: Some("organizer".into()),
        is_organizer: Some(true),
        is_cancelled: Some(false),
        show_as: fields.show_as.clone(),
        sensitivity: fields.sensitivity.clone(),
        is_online_meeting: Some(false),
        is_reminder_on: fields.is_reminder_on,
        reminder_minutes: fields.reminder_minutes,
        ..Event::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::civil::{Weekday, parse_utc};
    use crate::model::ZonedTime;

    fn recurrence(kind: RecurrenceKind) -> Recurrence {
        Recurrence {
            kind,
            interval: 1,
            weekdays: Vec::new(),
            until: None,
            count: None,
        }
    }

    fn fields(start: &str, end: &str) -> EventFields {
        let zoned = |date_time: &str| ZonedTime {
            date_time: date_time.into(),
            time_zone: "Europe/Berlin".into(),
        };
        EventFields {
            subject: Some("Chor".into()),
            start: Some(zoned(start)),
            end: Some(zoned(end)),
            is_all_day: Some(false),
            ..EventFields::default()
        }
    }

    fn series(fields: EventFields, recurrence: Recurrence) -> LocalEvent {
        LocalEvent {
            id: "s".into(),
            fields,
            recurrence: Some(recurrence),
            exceptions: Default::default(),
        }
    }

    /// Beginn aller Vorkommen in den Jahren 2026 bis 2029.
    fn starts(event: &LocalEvent) -> Vec<String> {
        let at = |time| parse_utc(time).unwrap();
        let rows = events(
            event,
            "cal",
            at("2026-01-01T00:00:00Z"),
            at("2030-01-01T00:00:00Z"),
        );
        rows.into_iter().map(|e| e.start.unwrap()).collect()
    }

    /// Nur die Tage einer Serie ab `first`, höchstens `n`.
    fn first_days(first: &str, recurrence: &Recurrence, n: usize) -> Vec<String> {
        let (y, m, d) = parse_date(first).unwrap();
        days(days_from_civil(y, m, d), recurrence)
            .take(n)
            .map(day_name)
            .collect()
    }

    #[test]
    fn series_keep_their_local_time_across_dst() {
        let event = series(
            fields("2027-03-26T09:00:00", "2027-03-26T10:30:00"),
            Recurrence {
                count: Some(4),
                ..recurrence(RecurrenceKind::Daily)
            },
        );
        // Am 28. März 2027 springt die Uhr vor.
        assert_eq!(
            starts(&event),
            [
                "2027-03-26T08:00:00Z",
                "2027-03-27T08:00:00Z",
                "2027-03-28T07:00:00Z",
                "2027-03-29T07:00:00Z",
            ]
        );
        let rows = events(&event, "cal", 0, i64::MAX);
        assert_eq!(rows[2].end.as_deref(), Some("2027-03-28T08:30:00Z"));
        assert_eq!(rows[2].id, "s:2027-03-28");
        assert_eq!(rows[2].series_master_id.as_deref(), Some("s"));
    }

    #[test]
    fn times_inside_the_dst_change_stay_valid() {
        // 2:30 Uhr gibt es an diesem Tag nicht.
        let event = series(
            fields("2027-03-27T02:30:00", "2027-03-27T03:00:00"),
            Recurrence {
                count: Some(2),
                ..recurrence(RecurrenceKind::Daily)
            },
        );
        let rows = events(&event, "cal", 0, i64::MAX);
        assert_eq!(rows[1].start.as_deref(), Some("2027-03-28T01:30:00Z"));
        assert_eq!(rows[1].end.as_deref(), Some("2027-03-28T02:00:00Z"));
    }

    #[test]
    fn weekly_series_use_weekdays_and_interval() {
        let every_other = Recurrence {
            interval: 2,
            weekdays: vec![Weekday::Friday, Weekday::Monday],
            ..recurrence(RecurrenceKind::Weekly)
        };
        // Der 6. Januar 2027 ist ein Mittwoch; er zählt auch ohne Angabe.
        assert_eq!(
            first_days("2027-01-06", &every_other, 5),
            [
                "2027-01-06",
                "2027-01-08",
                "2027-01-18",
                "2027-01-20",
                "2027-01-22"
            ]
        );
    }

    #[test]
    fn missing_days_fall_on_the_last_of_the_month() {
        let monthly = recurrence(RecurrenceKind::Monthly);
        assert_eq!(
            first_days("2027-12-31", &monthly, 4),
            ["2027-12-31", "2028-01-31", "2028-02-29", "2028-03-31"]
        );
        let yearly = recurrence(RecurrenceKind::Yearly);
        assert_eq!(
            first_days("2028-02-29", &yearly, 5),
            [
                "2028-02-29",
                "2029-02-28",
                "2030-02-28",
                "2031-02-28",
                "2032-02-29"
            ]
        );
    }

    #[test]
    fn series_end_with_their_last_day_or_count() {
        let until = Recurrence {
            until: Some("2027-01-08".into()),
            ..recurrence(RecurrenceKind::Daily)
        };
        assert_eq!(first_days("2027-01-06", &until, 99).len(), 3);
        let count = Recurrence {
            count: Some(2),
            ..recurrence(RecurrenceKind::Yearly)
        };
        assert_eq!(first_days("2027-01-06", &count, 99).len(), 2);
    }

    #[test]
    fn endless_series_stop_at_the_window() {
        let event = series(
            fields("2001-05-01T09:00:00", "2001-05-01T10:00:00"),
            recurrence(RecurrenceKind::Yearly),
        );
        assert_eq!(
            starts(&event),
            [
                "2026-05-01T07:00:00Z",
                "2027-05-01T07:00:00Z",
                "2028-05-01T07:00:00Z",
                "2029-05-01T07:00:00Z",
            ]
        );
    }

    #[test]
    fn all_day_events_stay_on_their_day() {
        let event = series(
            EventFields {
                is_all_day: Some(true),
                ..fields("2027-03-27T00:00:00", "2027-03-28T00:00:00")
            },
            Recurrence {
                count: Some(3),
                ..recurrence(RecurrenceKind::Daily)
            },
        );
        let rows = events(&event, "cal", 0, i64::MAX);
        let last = rows.last().unwrap();
        assert_eq!(last.start.as_deref(), Some("2027-03-29T00:00:00Z"));
        assert_eq!(last.end.as_deref(), Some("2027-03-30T00:00:00Z"));
    }

    #[test]
    fn changed_and_deleted_occurrences_differ() {
        let mut event = series(
            fields("2027-01-06T19:00:00", "2027-01-06T21:00:00"),
            Recurrence {
                count: Some(3),
                ..recurrence(RecurrenceKind::Daily)
            },
        );
        event.exceptions.insert("2027-01-06".into(), None);
        let moved = EventFields {
            subject: None,
            ..fields("2027-01-09T18:00:00", "2027-01-09T19:00:00")
        };
        event.exceptions.insert("2027-01-07".into(), Some(moved));
        let rows = events(&event, "cal", 0, i64::MAX);
        let seen: Vec<_> = rows
            .iter()
            .map(|e| (e.id.as_str(), e.start.as_deref().unwrap()))
            .collect();
        assert_eq!(
            seen,
            [
                ("s:2027-01-07", "2027-01-09T17:00:00Z"),
                ("s:2027-01-08", "2027-01-08T18:00:00Z"),
            ]
        );
        assert_eq!(rows[0].event_type.as_deref(), Some("exception"));
        assert_eq!(rows[0].subject.as_deref(), Some("Chor"));
        assert_eq!(rows[0].end.as_deref(), Some("2027-01-09T18:00:00Z"));
    }

    #[test]
    fn ids_name_the_day_of_the_occurrence() {
        assert_eq!(occurrence_day("s", "s:2027-01-07"), Some("2027-01-07"));
        assert_eq!(occurrence_day("s", "s"), None);
        assert_eq!(occurrence_day("s", "s:morgen"), None);
        assert_eq!(occurrence_day("t", "s:2027-01-07"), None);
    }
}
