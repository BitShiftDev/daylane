//! Kalender und Termine aus Graph-JSON.
//!
//! Zeiten fragt der Client in UTC an (`Prefer: outlook.timezone="UTC"`) und
//! speichert sie als `YYYY-MM-DDTHH:MM:SSZ`. Ganztägige Termine liefert Graph
//! als Mitternacht in der angefragten Zeitzone, also ebenfalls so.

use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::{GraphBody, GraphRecipient, invalid, message_body, parse_list_page, parse_page};
use crate::civil::{format_utc, parse_date, parse_utc, weekday};
use crate::graph::ProviderError;
use crate::model::{
    Attendee, BusyStatus, BusyTime, Calendar, Event, EventBody, EventFields, Page, Recipient,
    Recurrence, RecurrenceKind, Schedule, TimeWindow, ZonedTime,
};
use crate::texts;

/// Teams unter den Anbietern für Online-Besprechungen.
const TEAMS: &str = "teamsForBusiness";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GraphCalendar {
    id: String,
    name: Option<String>,
    color: Option<String>,
    hex_color: Option<String>,
    #[serde(default)]
    is_default_calendar: bool,
    can_edit: Option<bool>,
    allowed_online_meeting_providers: Option<Vec<String>>,
    owner: Option<GraphOwner>,
}

/// Besitzer eines Kalenders; anders als bei Mails ohne `emailAddress`-Hülle.
#[derive(Deserialize)]
struct GraphOwner {
    name: Option<String>,
    address: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GraphEvent {
    id: String,
    series_master_id: Option<String>,
    #[serde(rename = "type")]
    event_type: Option<String>,
    subject: Option<String>,
    body_preview: Option<String>,
    body: Option<GraphBody>,
    start: Option<GraphDateTime>,
    end: Option<GraphDateTime>,
    is_all_day: Option<bool>,
    location: Option<GraphLocation>,
    organizer: Option<GraphRecipient>,
    attendees: Option<Vec<GraphAttendee>>,
    response_status: Option<GraphResponse>,
    response_requested: Option<bool>,
    is_organizer: Option<bool>,
    is_cancelled: Option<bool>,
    show_as: Option<String>,
    sensitivity: Option<String>,
    is_online_meeting: Option<bool>,
    online_meeting: Option<GraphOnlineMeeting>,
    categories: Option<Vec<String>>,
    is_reminder_on: Option<bool>,
    reminder_minutes_before_start: Option<i64>,
    has_attachments: Option<bool>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct GraphDateTime {
    date_time: String,
    time_zone: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GraphLocation {
    display_name: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GraphAttendee {
    #[serde(rename = "type")]
    kind: Option<String>,
    status: Option<GraphResponse>,
    email_address: Option<super::GraphEmailAddress>,
}

#[derive(Deserialize)]
struct GraphResponse {
    response: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GraphOnlineMeeting {
    join_url: Option<String>,
}

/// Kalender aus `{"value": [...], "@odata.nextLink"?: "..."}`.
pub fn parse_calendars_page(body: &str) -> Result<Page<Calendar>, ProviderError> {
    parse_list_page(body, |c: GraphCalendar| {
        Ok(Calendar {
            id: c.id,
            name: c.name,
            color: c.color,
            hex_color: c.hex_color,
            is_default: c.is_default_calendar,
            can_edit: c.can_edit,
            teams_meetings: c
                .allowed_online_meeting_providers
                .map(|p| p.iter().any(|p| p == TEAMS)),
            owner: c.owner.map(|o| Recipient {
                name: o.name,
                address: o.address,
            }),
        })
    })
}

/// Seite aus `calendarView/delta`. Alle Termine gehören zu `calendar_id`.
pub fn parse_events_delta_page(
    body: &str,
    calendar_id: &str,
) -> Result<Page<Event>, ProviderError> {
    parse_page(body, |e: GraphEvent| event(e, calendar_id))
}

/// Seite aus `calendarView` ohne Delta; die letzte Seite hat keinen Link.
pub fn parse_events_list_page(body: &str, calendar_id: &str) -> Result<Page<Event>, ProviderError> {
    parse_list_page(body, |e: GraphEvent| event(e, calendar_id))
}

fn event(e: GraphEvent, calendar_id: &str) -> Result<Event, ProviderError> {
    Ok(Event {
        id: e.id,
        calendar_id: calendar_id.to_owned(),
        series_master_id: e.series_master_id,
        event_type: e.event_type,
        subject: e.subject,
        body_preview: e.body_preview,
        body: e.body.map(message_body).transpose()?,
        start: e.start.map(utc_time).transpose()?,
        end: e.end.map(utc_time).transpose()?,
        is_all_day: e.is_all_day,
        location: e
            .location
            .and_then(|l| l.display_name)
            .filter(|n| !n.trim().is_empty()),
        organizer: e.organizer.map(Recipient::from),
        attendees: e.attendees.map(|list| {
            list.into_iter()
                .map(|a| {
                    let (name, address) = a
                        .email_address
                        .map(|m| (m.name, m.address))
                        .unwrap_or_default();
                    Attendee {
                        name,
                        address,
                        kind: a.kind,
                        response: a.status.and_then(|s| s.response),
                    }
                })
                .collect()
        }),
        response_status: e.response_status.and_then(|r| r.response),
        response_requested: e.response_requested,
        is_organizer: e.is_organizer,
        is_cancelled: e.is_cancelled,
        show_as: e.show_as,
        sensitivity: e.sensitivity,
        is_online_meeting: e.is_online_meeting,
        join_url: e
            .online_meeting
            .and_then(|m| m.join_url)
            .filter(|u| !u.is_empty()),
        categories: e.categories,
        is_reminder_on: e.is_reminder_on,
        reminder_minutes: e.reminder_minutes_before_start,
        has_attachments: e.has_attachments,
    })
}

/// `{"dateTime": "2026-12-09T13:00:00.0000000", "timeZone": "UTC"}` →
/// `2026-12-09T13:00:00Z`. Eine andere Zeitzone heißt, der Server hat die
/// angefragte nicht beachtet; umrechnen kann der Client sie nicht sicher.
pub(super) fn utc_time(value: GraphDateTime) -> Result<String, ProviderError> {
    let zone = value.time_zone.as_deref().unwrap_or("UTC");
    if !matches!(zone, "UTC" | "Etc/UTC" | "tzone://Microsoft/Utc") {
        return Err(ProviderError::InvalidResponse(texts::provider::not_utc(
            zone,
        )));
    }
    let raw = value.date_time.trim_end_matches('Z');
    let seconds = raw.get(..19).unwrap_or(raw);
    let rest = &raw[seconds.len()..];
    if !is_iso_seconds(seconds) || !(rest.is_empty() || is_fraction(rest)) {
        return Err(ProviderError::InvalidResponse(
            texts::provider::invalid_time(&value.date_time),
        ));
    }
    Ok(format!("{seconds}Z"))
}

/// `YYYY-MM-DDTHH:MM:SS`
fn is_iso_seconds(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 19
        && b.iter().enumerate().all(|(i, &c)| match i {
            4 | 7 => c == b'-',
            10 => c == b'T',
            13 | 16 => c == b':',
            _ => c.is_ascii_digit(),
        })
}

/// `.1234567`
fn is_fraction(s: &str) -> bool {
    s.len() > 1 && s.starts_with('.') && s[1..].bytes().all(|c| c.is_ascii_digit())
}

/// Einzelne Kalenderabfrage (`/me/calendar`), nur die ID.
pub fn parse_calendar_id(body: &str) -> Result<String, ProviderError> {
    #[derive(Deserialize)]
    struct Only {
        id: String,
    }
    serde_json::from_str::<Only>(body)
        .map(|c| c.id)
        .map_err(invalid)
}

/// Ein einzelner Termin, etwa die Antwort auf Anlegen oder Ändern.
pub fn parse_event(body: &str, calendar_id: &str) -> Result<Event, ProviderError> {
    let e: GraphEvent = serde_json::from_str(body).map_err(invalid)?;
    event(e, calendar_id)
}

/// Beschreibung eines Termins (`$select=isOnlineMeeting,body`) und ob er eine
/// Online-Besprechung ist.
pub fn parse_event_body(body: &str) -> Result<EventBody, ProviderError> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Only {
        is_online_meeting: Option<bool>,
        body: Option<GraphBody>,
    }
    let only: Only = serde_json::from_str(body).map_err(invalid)?;
    Ok(EventBody {
        is_online_meeting: only.is_online_meeting.unwrap_or(false),
        body: only.body.map(message_body).transpose()?,
    })
}

/// Beginn und Ende eines Termins, angefragt in einer bestimmten Zeitzone
/// (`Prefer: outlook.timezone`). Ganztägige liegen auf Mitternacht.
pub fn parse_event_times(body: &str) -> Result<(ZonedTime, ZonedTime), ProviderError> {
    #[derive(Deserialize)]
    struct Times {
        start: GraphDateTime,
        end: GraphDateTime,
    }
    let times: Times = serde_json::from_str(body).map_err(invalid)?;
    let zoned = |t: GraphDateTime| -> Result<ZonedTime, ProviderError> {
        let raw = t.date_time.trim_end_matches('Z');
        let seconds = raw.get(..19).unwrap_or(raw);
        if !is_iso_seconds(seconds) || !(raw.len() == 19 || is_fraction(&raw[19..])) {
            return Err(ProviderError::InvalidResponse(
                texts::provider::invalid_time(&t.date_time),
            ));
        }
        Ok(ZonedTime {
            date_time: seconds.to_owned(),
            time_zone: t.time_zone.unwrap_or_default(),
        })
    };
    Ok((zoned(times.start)?, zoned(times.end)?))
}

/// Inhalt für `POST /events` oder `PATCH /events/{id}`: nur die Felder,
/// die gesetzt sind. `transaction_id` verhindert beim Anlegen doppelte
/// Termine, wenn eine Antwort verloren ging und der Versuch wiederholt wird.
pub fn event_payload(
    fields: &EventFields,
    recurrence: Option<&Recurrence>,
    transaction_id: Option<&str>,
) -> Value {
    let mut map = Map::new();
    if let Some(subject) = &fields.subject {
        map.insert("subject".into(), json!(subject));
    }
    if let Some(start) = &fields.start {
        map.insert("start".into(), zoned_json(start));
    }
    if let Some(end) = &fields.end {
        map.insert("end".into(), zoned_json(end));
    }
    if let Some(all_day) = fields.is_all_day {
        map.insert("isAllDay".into(), json!(all_day));
    }
    if let Some(location) = &fields.location {
        map.insert("location".into(), json!({ "displayName": location }));
    }
    if let Some(body) = &fields.body_html {
        map.insert(
            "body".into(),
            json!({ "contentType": "html", "content": body }),
        );
    }
    if let Some(attendees) = &fields.attendees {
        let list: Vec<Value> = attendees
            .iter()
            .map(|a| {
                json!({
                    "emailAddress": { "name": a.name.as_deref().unwrap_or_default(), "address": a.address },
                    "type": a.kind.as_deref().unwrap_or("required"),
                })
            })
            .collect();
        map.insert("attendees".into(), Value::Array(list));
    }
    if let Some(show_as) = &fields.show_as {
        map.insert("showAs".into(), json!(show_as));
    }
    if let Some(sensitivity) = &fields.sensitivity {
        map.insert("sensitivity".into(), json!(sensitivity));
    }
    if let Some(on) = fields.is_reminder_on {
        map.insert("isReminderOn".into(), json!(on));
    }
    if let Some(minutes) = fields.reminder_minutes {
        map.insert("reminderMinutesBeforeStart".into(), json!(minutes));
    }
    if fields.is_online_meeting == Some(true) {
        map.insert("isOnlineMeeting".into(), json!(true));
        map.insert("onlineMeetingProvider".into(), json!(TEAMS));
    }
    if let (Some(recurrence), Some(start)) = (recurrence, &fields.start)
        && let Some(value) = recurrence_json(recurrence, start)
    {
        map.insert("recurrence".into(), value);
    }
    if let Some(id) = transaction_id {
        map.insert("transactionId".into(), json!(id));
    }
    Value::Object(map)
}

fn zoned_json(time: &ZonedTime) -> Value {
    json!({ "dateTime": time.date_time, "timeZone": time.time_zone })
}

/// Muster und Zeitraum einer Serie, ausgehend vom ersten Termin. `None`,
/// wenn dessen Datum unlesbar ist.
fn recurrence_json(recurrence: &Recurrence, start: &ZonedTime) -> Option<Value> {
    let date = start.date_time.get(..10)?;
    let (year, month, day) = parse_date(date)?;
    let interval = recurrence.interval.max(1);
    let pattern = match recurrence.kind {
        RecurrenceKind::Daily => json!({ "type": "daily", "interval": interval }),
        RecurrenceKind::Weekly => {
            let mut days = recurrence.weekdays.clone();
            days.push(weekday(year, month, day));
            days.sort_unstable();
            days.dedup();
            json!({
                "type": "weekly",
                "interval": interval,
                "daysOfWeek": days,
                "firstDayOfWeek": "monday",
            })
        }
        RecurrenceKind::Monthly => json!({
            "type": "absoluteMonthly",
            "interval": interval,
            "dayOfMonth": day,
        }),
        RecurrenceKind::Yearly => json!({
            "type": "absoluteYearly",
            "interval": interval,
            "dayOfMonth": day,
            "month": month,
        }),
    };
    let range = match (&recurrence.until, recurrence.count) {
        (_, Some(count)) => json!({
            "type": "numbered",
            "startDate": date,
            "numberOfOccurrences": count,
            "recurrenceTimeZone": start.time_zone,
        }),
        (Some(until), None) => json!({
            "type": "endDate",
            "startDate": date,
            "endDate": until,
            "recurrenceTimeZone": start.time_zone,
        }),
        (None, None) => json!({
            "type": "noEnd",
            "startDate": date,
            "recurrenceTimeZone": start.time_zone,
        }),
    };
    Some(json!({ "pattern": pattern, "range": range }))
}

/// Länge eines Zeichens in `availabilityView`, in Minuten.
const VIEW_MINUTES: i64 = 15;

/// Inhalt für `getSchedule`.
pub fn schedule_payload(addresses: &[String], window: &TimeWindow) -> Value {
    let utc = |time: &str| json!({ "dateTime": time.trim_end_matches('Z'), "timeZone": "UTC" });
    json!({
        "schedules": addresses,
        "startTime": utc(&window.start),
        "endTime": utc(&window.end),
        "availabilityViewInterval": VIEW_MINUTES,
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GraphSchedule {
    schedule_id: String,
    availability_view: Option<String>,
    schedule_items: Option<Vec<GraphScheduleItem>>,
    error: Option<Value>,
}

/// Titel und Ort liefert Graph mit, wenn die Person sie freigibt; Daylane
/// liest sie gar nicht erst.
#[derive(Deserialize)]
struct GraphScheduleItem {
    status: Option<String>,
    start: GraphDateTime,
    end: GraphDateTime,
}

/// Antwort von `getSchedule` für den angefragten Zeitraum `window`.
pub fn parse_schedules(body: &str, window: &TimeWindow) -> Result<Vec<Schedule>, ProviderError> {
    #[derive(Deserialize)]
    struct List {
        value: Vec<GraphSchedule>,
    }
    let list: List = serde_json::from_str(body).map_err(invalid)?;
    list.value
        .into_iter()
        .map(|s| {
            let items = s.schedule_items.unwrap_or_default();
            let busy = if s.error.is_some() {
                None
            } else if !items.is_empty() {
                Some(busy_items(items)?)
            } else {
                // Manche Postfächer geben nur die zusammengefasste Übersicht heraus.
                s.availability_view
                    .filter(|v| !v.is_empty())
                    .map(|view| busy_view(&view, &window.start))
            };
            Ok(Schedule {
                address: s.schedule_id,
                busy,
            })
        })
        .collect()
}

fn busy_items(items: Vec<GraphScheduleItem>) -> Result<Vec<BusyTime>, ProviderError> {
    let mut busy = Vec::new();
    for item in items {
        // Die Doku zeigt die Werte mal klein, mal groß geschrieben.
        let status = match item.status.map(|s| s.to_ascii_lowercase()).as_deref() {
            Some("free" | "workingelsewhere") => continue,
            Some("busy") => BusyStatus::Busy,
            Some("tentative") => BusyStatus::Tentative,
            Some("oof") => BusyStatus::Oof,
            _ => BusyStatus::Unknown,
        };
        busy.push(BusyTime {
            start: utc_time(item.start)?,
            end: utc_time(item.end)?,
            status,
        });
    }
    Ok(busy)
}

/// `"0022"` ab `start` → belegt von der dritten bis zur vierten Viertelstunde.
fn busy_view(view: &str, start: &str) -> Vec<BusyTime> {
    let Some(start) = parse_utc(start) else {
        return Vec::new();
    };
    let at = |slot: usize| format_utc(start + slot as i64 * VIEW_MINUTES * 60);
    let mut busy: Vec<BusyTime> = Vec::new();
    for (slot, code) in view.chars().enumerate() {
        let status = match code {
            '0' | '4' => continue,
            '1' => BusyStatus::Tentative,
            '2' => BusyStatus::Busy,
            '3' => BusyStatus::Oof,
            _ => BusyStatus::Unknown,
        };
        match busy.last_mut() {
            Some(last) if last.status == status && last.end == at(slot) => last.end = at(slot + 1),
            _ => busy.push(BusyTime {
                start: at(slot),
                end: at(slot + 1),
                status,
            }),
        }
    }
    busy
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::civil::Weekday;
    use crate::model::{BodyType, Change, Next};

    const CALENDARS: &str = include_str!("../../fixtures/graph/calendars.json");
    const EVENTS_INITIAL: &str = include_str!("../../fixtures/graph/events_initial_1.json");
    const EVENTS_INITIAL_2: &str = include_str!("../../fixtures/graph/events_initial_2.json");
    const EVENTS_DELTA: &str = include_str!("../../fixtures/graph/events_delta_1.json");
    const BIRTHDAYS: &str = include_str!("../../fixtures/graph/birthdays_view.json");

    fn upserts(page: &Page<Event>) -> Vec<&Event> {
        page.changes
            .iter()
            .filter_map(|c| match c {
                Change::Upsert(e) | Change::Older(e) => Some(e),
                Change::Removed { .. } => None,
            })
            .collect()
    }

    #[test]
    fn parses_calendars() {
        let page = parse_calendars_page(CALENDARS).unwrap();
        assert_eq!(page.next, Next::Done(String::new()));
        let calendars: Vec<_> = page
            .changes
            .into_iter()
            .map(|c| match c {
                Change::Upsert(c) | Change::Older(c) => c,
                Change::Removed { .. } => panic!("Kalenderliste ohne Entfernte"),
            })
            .collect();
        assert_eq!(calendars.len(), 3);
        assert!(calendars[0].is_default);
        assert_eq!(calendars[0].name.as_deref(), Some("Kalender"));
        assert_eq!(calendars[1].hex_color.as_deref(), Some("#e07a1f"));
        assert_eq!(calendars[1].can_edit, Some(false));
        assert_eq!(calendars[0].teams_meetings, Some(true));
        assert_eq!(calendars[1].teams_meetings, Some(false));
        assert_eq!(calendars[2].teams_meetings, None);
        assert_eq!(
            calendars[0]
                .owner
                .as_ref()
                .and_then(|o| o.address.as_deref()),
            Some("alex.neumann@example.org")
        );
    }

    #[test]
    fn parses_meeting_with_attendees_in_utc() {
        let page = parse_events_delta_page(EVENTS_INITIAL, "cal-default").unwrap();
        assert!(matches!(page.next, Next::More(_)));
        let events = upserts(&page);
        let meeting = events.iter().find(|e| e.id == "evt-meeting").unwrap();
        assert_eq!(meeting.calendar_id, "cal-default");
        assert_eq!(meeting.start.as_deref(), Some("2026-12-09T13:00:00Z"));
        assert_eq!(meeting.end.as_deref(), Some("2026-12-09T14:00:00Z"));
        assert_eq!(meeting.is_all_day, Some(false));
        assert_eq!(meeting.location.as_deref(), Some("Online-Besprechung"));
        assert_eq!(meeting.response_status.as_deref(), Some("notResponded"));
        assert_eq!(meeting.is_organizer, Some(false));
        assert_eq!(
            meeting.join_url.as_deref(),
            Some("https://teams.example.org/l/meetup/1")
        );
        let attendees = meeting.attendees.as_ref().unwrap();
        assert_eq!(attendees.len(), 3);
        assert_eq!(attendees[1].response.as_deref(), Some("accepted"));
        assert_eq!(attendees[2].kind.as_deref(), Some("optional"));
        assert_eq!(
            meeting.body.as_ref().map(|b| b.content_type),
            Some(BodyType::Html)
        );
    }

    #[test]
    fn parses_occurrence_and_all_day_event() {
        let page = parse_events_delta_page(EVENTS_INITIAL, "cal-default").unwrap();
        let events = upserts(&page);
        let standup = events.iter().find(|e| e.id == "evt-standup-1").unwrap();
        assert_eq!(standup.event_type.as_deref(), Some("occurrence"));
        assert_eq!(standup.series_master_id.as_deref(), Some("series-standup"));
        let page_2 = parse_events_delta_page(EVENTS_INITIAL_2, "cal-default").unwrap();
        assert!(matches!(page_2.next, Next::Done(_)));
        let holiday = *upserts(&page_2)
            .iter()
            .find(|e| e.id == "evt-offsite")
            .unwrap();
        assert_eq!(holiday.is_all_day, Some(true));
        assert_eq!(holiday.start.as_deref(), Some("2026-12-17T00:00:00Z"));
        assert_eq!(holiday.end.as_deref(), Some("2026-12-19T00:00:00Z"));
        // Leerer Ort zählt als kein Ort.
        assert_eq!(holiday.location, None);
    }

    #[test]
    fn parses_removal_in_delta() {
        let page = parse_events_delta_page(EVENTS_DELTA, "cal-default").unwrap();
        assert!(matches!(page.next, Next::Done(_)));
        assert!(page.changes.contains(&Change::Removed {
            id: "evt-standup-2".into()
        }));
    }

    #[test]
    fn list_page_without_link_is_done() {
        let page = parse_events_list_page(BIRTHDAYS, "cal-birthdays").unwrap();
        assert_eq!(page.next, Next::Done(String::new()));
        assert_eq!(upserts(&page).len(), 1);
        // Eine Delta-Seite ohne Link wäre ein Fehler.
        assert!(parse_events_delta_page(BIRTHDAYS, "cal-birthdays").is_err());
    }

    #[test]
    fn converts_times_to_utc_format() {
        let t = |date_time: &str, zone: Option<&str>| {
            utc_time(GraphDateTime {
                date_time: date_time.into(),
                time_zone: zone.map(Into::into),
            })
        };
        assert_eq!(
            t("2026-03-29T01:30:00.0000000", Some("UTC")).unwrap(),
            "2026-03-29T01:30:00Z"
        );
        assert_eq!(
            t("2026-03-29T01:30:00", None).unwrap(),
            "2026-03-29T01:30:00Z"
        );
        assert_eq!(
            t("2026-03-29T01:30:00Z", Some("UTC")).unwrap(),
            "2026-03-29T01:30:00Z"
        );
        assert!(
            t(
                "2026-03-29T01:30:00.0000000",
                Some("W. Europe Standard Time")
            )
            .is_err()
        );
        assert!(t("2026-03-29 01:30:00", Some("UTC")).is_err());
        assert!(t("2026-03-29T01:30:00+01:00", Some("UTC")).is_err());
        assert!(t("gestern", Some("UTC")).is_err());
    }

    #[test]
    fn create_payload_has_zone_recurrence_and_transaction_id() {
        let fields = EventFields {
            subject: Some("Jour fixe".into()),
            start: Some(ZonedTime {
                date_time: "2027-03-15T09:00:00".into(),
                time_zone: "Europe/Berlin".into(),
            }),
            end: Some(ZonedTime {
                date_time: "2027-03-15T09:30:00".into(),
                time_zone: "Europe/Berlin".into(),
            }),
            is_all_day: Some(false),
            location: Some("Raum Rhein".into()),
            body_html: Some("<p>Agenda</p>".into()),
            attendees: Some(vec![Attendee {
                name: Some("Jana Köhler".into()),
                address: Some("jana.koehler@example.org".into()),
                kind: Some("optional".into()),
                response: None,
            }]),
            show_as: Some("busy".into()),
            sensitivity: Some("private".into()),
            is_reminder_on: Some(true),
            reminder_minutes: Some(15),
            is_online_meeting: Some(true),
        };
        let recurrence = Recurrence {
            kind: RecurrenceKind::Weekly,
            interval: 2,
            weekdays: vec![Weekday::Wednesday, Weekday::Monday],
            until: Some("2027-12-31".into()),
            count: None,
        };
        let payload = event_payload(&fields, Some(&recurrence), Some("op-1"));
        assert_eq!(
            payload,
            json!({
                "subject": "Jour fixe",
                "start": { "dateTime": "2027-03-15T09:00:00", "timeZone": "Europe/Berlin" },
                "end": { "dateTime": "2027-03-15T09:30:00", "timeZone": "Europe/Berlin" },
                "isAllDay": false,
                "location": { "displayName": "Raum Rhein" },
                "body": { "contentType": "html", "content": "<p>Agenda</p>" },
                "attendees": [{
                    "emailAddress": { "name": "Jana Köhler", "address": "jana.koehler@example.org" },
                    "type": "optional"
                }],
                "showAs": "busy",
                "sensitivity": "private",
                "isReminderOn": true,
                "reminderMinutesBeforeStart": 15,
                "isOnlineMeeting": true,
                "onlineMeetingProvider": "teamsForBusiness",
                "recurrence": {
                    "pattern": {
                        "type": "weekly", "interval": 2,
                        "daysOfWeek": ["monday", "wednesday"], "firstDayOfWeek": "monday"
                    },
                    "range": {
                        "type": "endDate", "startDate": "2027-03-15", "endDate": "2027-12-31",
                        "recurrenceTimeZone": "Europe/Berlin"
                    }
                },
                "transactionId": "op-1"
            })
        );
    }

    #[test]
    fn patch_payload_has_only_changed_fields() {
        let fields = EventFields {
            location: Some(String::new()),
            is_reminder_on: Some(false),
            ..EventFields::default()
        };
        assert_eq!(
            event_payload(&fields, None, None),
            json!({ "location": { "displayName": "" }, "isReminderOn": false })
        );
    }

    #[test]
    fn monthly_and_yearly_patterns_follow_the_start_date() {
        let start = ZonedTime {
            date_time: "2028-02-29T00:00:00".into(),
            time_zone: "Europe/Berlin".into(),
        };
        let pattern = |kind| {
            recurrence_json(
                &Recurrence {
                    kind,
                    interval: 1,
                    weekdays: Vec::new(),
                    until: None,
                    count: None,
                },
                &start,
            )
            .unwrap()["pattern"]
                .clone()
        };
        assert_eq!(
            pattern(RecurrenceKind::Monthly),
            json!({ "type": "absoluteMonthly", "interval": 1, "dayOfMonth": 29 })
        );
        assert_eq!(
            pattern(RecurrenceKind::Yearly),
            json!({ "type": "absoluteYearly", "interval": 1, "dayOfMonth": 29, "month": 2 })
        );
        assert_eq!(
            pattern(RecurrenceKind::Daily),
            json!({ "type": "daily", "interval": 1 })
        );
        let range = recurrence_json(
            &Recurrence {
                kind: RecurrenceKind::Daily,
                interval: 1,
                weekdays: Vec::new(),
                until: None,
                count: None,
            },
            &start,
        )
        .unwrap()["range"]
            .clone();
        assert_eq!(range["type"], "noEnd");
    }

    #[test]
    fn weekly_pattern_with_count_always_has_the_start_day() {
        let start = ZonedTime {
            date_time: "2027-03-17T09:00:00".into(), // Mittwoch
            time_zone: "Europe/Berlin".into(),
        };
        let series = |weekdays| Recurrence {
            kind: RecurrenceKind::Weekly,
            interval: 3,
            weekdays,
            until: None,
            count: Some(10),
        };
        let value = recurrence_json(&series(vec![Weekday::Friday]), &start).unwrap();
        assert_eq!(
            value["pattern"]["daysOfWeek"],
            json!(["wednesday", "friday"])
        );
        assert_eq!(
            value["range"],
            json!({
                "type": "numbered", "startDate": "2027-03-17", "numberOfOccurrences": 10,
                "recurrenceTimeZone": "Europe/Berlin"
            })
        );
        let value = recurrence_json(&series(Vec::new()), &start).unwrap();
        assert_eq!(value["pattern"]["daysOfWeek"], json!(["wednesday"]));
    }

    #[test]
    fn waiting_series_from_an_older_version_stays_readable() {
        let old = r#"{"kind":"weekly","interval":1,"until":null}"#;
        let series: Recurrence = serde_json::from_str(old).unwrap();
        assert!(series.weekdays.is_empty());
        assert_eq!(series.count, None);
    }

    #[test]
    fn reads_master_times_in_requested_zone() {
        let body = include_str!("../../fixtures/graph/event_master_berlin.json");
        let (start, end) = parse_event_times(body).unwrap();
        assert_eq!(start.date_time, "2027-03-15T09:00:00");
        assert_eq!(start.time_zone, "Europe/Berlin");
        assert_eq!(end.date_time, "2027-03-15T09:30:00");
    }

    fn day() -> TimeWindow {
        TimeWindow {
            start: "2027-04-05T00:00:00Z".into(),
            end: "2027-04-06T00:00:00Z".into(),
        }
    }

    #[test]
    fn reads_busy_times_and_hides_what_the_provider_hides() {
        let body = include_str!("../../fixtures/graph/schedules.json");
        let schedules = parse_schedules(body, &day()).unwrap();
        let time = |start: &str, end: &str, status| BusyTime {
            start: format!("2027-04-05T{start}:00Z"),
            end: format!("2027-04-05T{end}:00Z"),
            status,
        };
        assert_eq!(schedules.len(), 4);
        // Frei und „an anderem Ort“ belegen nichts, unbekannte Werte schon.
        assert_eq!(
            schedules[0].busy,
            Some(vec![
                time("07:00", "08:30", BusyStatus::Busy),
                time("12:00", "13:00", BusyStatus::Tentative),
                time("14:00", "15:00", BusyStatus::Unknown),
            ])
        );
        // Nur die Übersicht: „0“ × 4, „2“ × 2, „3“, „0“.
        assert_eq!(
            schedules[1].busy,
            Some(vec![
                time("01:00", "01:30", BusyStatus::Busy),
                time("01:30", "01:45", BusyStatus::Oof),
            ])
        );
        // Unbekannte Adresse mit Fehler; ganz frei.
        assert_eq!(schedules[2].busy, None);
        assert_eq!(schedules[3].busy, Some(Vec::new()));
    }

    #[test]
    fn schedule_without_any_information_is_not_free() {
        let body = r#"{"value":[{"scheduleId":"a@example.org","scheduleItems":[]}]}"#;
        assert_eq!(parse_schedules(body, &day()).unwrap()[0].busy, None);
    }
}
