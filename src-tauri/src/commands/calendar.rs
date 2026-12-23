//! Kalender: Abgleich, Kalenderliste, Termine eines Zeitraums und Details.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};

use super::accounts::{AccountState, emit_for};
use super::{AppState, CommandError, CommandResult, ErrorKind};
use crate::auth;
use crate::civil::{parse_date, parse_utc, parse_wall, weekday};
use crate::db;
use crate::graph::ProviderError;
use crate::graph::http::is_time_zone_name;
use crate::meeting;
use crate::model::{
    Attendee, BodyType, Calendar, EditScope, Event, EventFields, EventResponse, MessageBody,
    PendingChange, Recipient, Recurrence, RecurrenceKind, SeriesTime, ZonedTime,
};
use crate::sync::outbox::is_plausible_address;
use crate::sync::pending::{self as pending, LocalChange};
use crate::sync::{self, PendingReport, SyncError};

/// Weitere Kalender (ohne Delta) und die Kalenderliste werden im Hintergrund
/// höchstens so oft abgefragt; der Standardkalender bei jedem Abruf.
pub const OTHER_CALENDARS_INTERVAL: Duration = Duration::from_secs(15 * 60);

/// Ereignis nach jedem Kalenderabgleich im Hintergrund, mit `CalendarSyncSummary`.
pub const CALENDAR_SYNCED_EVENT: &str = "calendar-synced";
/// Ereignis nach einem fehlgeschlagenen Kalenderabgleich im Hintergrund, mit `CommandError`.
pub const CALENDAR_SYNC_FAILED_EVENT: &str = "calendar-sync-failed";
/// Ereignis, wenn sich eigene Änderungen an Terminen verändert haben
/// (angenommen, verschoben, abgelehnt).
pub const CALENDAR_CHANGES_EVENT: &str = "calendar-changes";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarSyncSummary {
    calendars_changed: usize,
    events_changed: usize,
}

impl AccountState {
    /// Gleicht den Standardkalender ab; mit `everything` oder wenn es fällig
    /// ist auch die Kalenderliste und die weiteren Kalender, außerdem immer
    /// die Kalender in `also` (etwa nach eigenen Änderungen).
    pub(super) async fn sync_calendar_now(
        &self,
        everything: bool,
        also: &BTreeSet<String>,
    ) -> CommandResult<CalendarSyncSummary> {
        self.sign_out_signal
            .run(self.sync_calendar_locked(everything, also))
            .await
    }

    async fn sync_calendar_locked(
        &self,
        everything: bool,
        also: &BTreeSet<String>,
    ) -> CommandResult<CalendarSyncSummary> {
        let _sync = self.calendar_lock.lock().await;
        let account_id = self.id();
        let graph = self.graph()?;

        let due = everything
            || self
                .other_calendars_synced
                .lock()
                .expect("Sperre nicht vergiftet")
                .is_none_or(|at| at.elapsed() >= OTHER_CALENDARS_INTERVAL);
        let mut calendars = db::list_calendars(&self.db, account_id).await?;
        let mut calendars_changed = 0;
        if due || calendars.is_empty() {
            let report = sync::sync_calendar_list(&self.db, &graph, account_id).await?;
            calendars_changed = report.upserted + report.removed;
            calendars = db::list_calendars(&self.db, account_id).await?;
        }

        let window = sync::window_around(unix_now());
        let mut events_changed = 0;
        for calendar in calendars
            .iter()
            .filter(|c| c.is_default || due || also.contains(&c.id))
        {
            match sync::sync_events(&self.db, &graph, account_id, calendar, &window).await {
                Ok(report) => events_changed += report.upserted + report.removed,
                // Ein freigegebener Kalender, auf den der Zugriff fehlt, soll
                // die übrigen nicht aufhalten.
                Err(SyncError::Provider(ProviderError::Http {
                    status: 403 | 404, ..
                })) if !calendar.is_default => {}
                Err(e) => return Err(e.into()),
            }
        }
        if due {
            *self
                .other_calendars_synced
                .lock()
                .expect("Sperre nicht vergiftet") = Some(Instant::now());
        }
        Ok(CalendarSyncSummary {
            calendars_changed,
            events_changed,
        })
    }
}

pub(super) fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or_default()
}

/// Gleicht alle Kalender und ihre Termine ab.
#[tauri::command]
pub async fn sync_calendar(
    state: State<'_, AppState>,
    account_id: String,
) -> CommandResult<CalendarSyncSummary> {
    let account = state.account(&account_id)?;
    account.sync_calendar_now(true, &BTreeSet::new()).await
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarSummary {
    id: String,
    name: String,
    /// Farbname des Anbieters wie `lightBlue` oder `auto`.
    color: Option<String>,
    /// Vom Benutzer gewählte Farbe `#rrggbb`; `None`, wenn keine gewählt ist.
    hex_color: Option<String>,
    is_default: bool,
    can_edit: bool,
    /// Teams-Besprechungen lassen sich darin anlegen; solange das nicht
    /// bekannt ist, gilt es als möglich.
    teams_meetings: bool,
}

impl From<Calendar> for CalendarSummary {
    fn from(c: Calendar) -> Self {
        Self {
            name: c.name.unwrap_or_default(),
            hex_color: c.hex_color.filter(|h| is_hex_color(h)),
            id: c.id,
            color: c.color,
            is_default: c.is_default,
            can_edit: c.can_edit.unwrap_or(false),
            teams_meetings: c.teams_meetings.unwrap_or(true),
        }
    }
}

fn is_hex_color(value: &str) -> bool {
    value.len() == 7 && value.starts_with('#') && value[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

/// Kalender aus der lokalen Datenbank, der Standardkalender zuerst.
#[tauri::command]
pub async fn calendars(
    state: State<'_, AppState>,
    account_id: String,
) -> CommandResult<Vec<CalendarSummary>> {
    let account = state.account(&account_id)?;
    let calendars = db::list_calendars(&state.db, account.id()).await?;
    Ok(calendars.into_iter().map(CalendarSummary::from).collect())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EventSummary {
    id: String,
    calendar_id: String,
    subject: Option<String>,
    /// UTC, `YYYY-MM-DDTHH:MM:SSZ`; bei ganztägigen Terminen Mitternacht.
    start: String,
    /// Ende, ausschließlich; bei ganztägigen Terminen Mitternacht danach.
    end: String,
    is_all_day: bool,
    location: Option<String>,
    show_as: Option<String>,
    response_status: Option<String>,
    is_cancelled: bool,
    /// Vorkommen oder Ausnahme einer Serie.
    is_recurring: bool,
    is_online_meeting: bool,
    is_organizer: bool,
    is_private: bool,
    /// Eine eigene Änderung an diesem Termin oder seiner Serie wartet noch
    /// auf den Anbieter.
    is_pending: bool,
}

impl EventSummary {
    pub(super) fn from_event(e: Event) -> Option<Self> {
        let is_online_meeting = is_online(&e);
        let start = e.start?;
        let end = e.end.unwrap_or_else(|| start.clone());
        Some(Self {
            id: e.id,
            calendar_id: e.calendar_id,
            subject: e.subject,
            start,
            end,
            is_all_day: e.is_all_day.unwrap_or(false),
            location: e.location.filter(|l| !l.trim().is_empty()),
            show_as: e.show_as,
            response_status: e.response_status,
            is_cancelled: e.is_cancelled.unwrap_or(false),
            is_recurring: matches!(e.event_type.as_deref(), Some("occurrence" | "exception")),
            is_online_meeting,
            is_organizer: e.is_organizer.unwrap_or(false),
            is_private: matches!(e.sensitivity.as_deref(), Some("private" | "confidential")),
            is_pending: false,
        })
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarEvents {
    events: Vec<EventSummary>,
    /// Zeitraum, für den Termine abgeglichen werden; außerhalb gibt es keine.
    synced_from: String,
    synced_until: String,
}

/// Termine aller Kalender, die `[start, end)` berühren. `start` und `end` sind
/// UTC-Zeiten nach ISO 8601, etwa aus `Date.toISOString()`.
#[tauri::command]
pub async fn calendar_events(
    state: State<'_, AppState>,
    account_id: String,
    start: String,
    end: String,
) -> CommandResult<CalendarEvents> {
    let account = state.account(&account_id)?;
    let (Some(start), Some(end)) = (utc_seconds(&start), utc_seconds(&end)) else {
        return Err(CommandError::new(
            ErrorKind::Invalid,
            "Zeitraum muss in UTC angegeben sein",
        ));
    };
    let events = db::events_between(&state.db, account.id(), &start, &end).await?;
    let pending = {
        let mut conn = state.db.acquire().await?;
        db::pending_targets(&mut conn, account.id()).await?
    };
    let window = sync::window_around(unix_now());
    Ok(CalendarEvents {
        events: events
            .into_iter()
            .filter_map(|e| {
                let waiting = pending.contains(&e.id)
                    || e.series_master_id
                        .as_ref()
                        .is_some_and(|m| pending.contains(m));
                EventSummary::from_event(e).map(|summary| EventSummary {
                    is_pending: waiting,
                    ..summary
                })
            })
            .collect(),
        synced_from: window.start,
        synced_until: window.end,
    })
}

/// `2026-12-07T00:00:00.000Z` → `2026-12-07T00:00:00Z`; `None` für alles,
/// was keine UTC-Zeit in diesem Format ist.
pub(super) fn utc_seconds(value: &str) -> Option<String> {
    let raw = value.strip_suffix('Z')?;
    let seconds = raw.get(..19)?;
    let fraction = &raw[19..];
    let digits_ok = seconds.bytes().enumerate().all(|(i, c)| match i {
        4 | 7 => c == b'-',
        10 => c == b'T',
        13 | 16 => c == b':',
        _ => c.is_ascii_digit(),
    });
    let fraction_ok = fraction.is_empty()
        || (fraction.len() > 1
            && fraction.starts_with('.')
            && fraction[1..].bytes().all(|c| c.is_ascii_digit()));
    (digits_ok && fraction_ok).then(|| format!("{seconds}Z"))
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EventDetail {
    organizer: Option<Recipient>,
    attendees: Vec<Attendee>,
    /// Text unverändert vom Anbieter; HTML ist nicht bereinigt.
    body: Option<MessageBody>,
    /// HTML der Beschreibung ohne die Einwahl einer Online-Besprechung, zum
    /// Bearbeiten; `None`, wenn keine darin steht.
    own_html: Option<String>,
    join_url: Option<String>,
    categories: Vec<String>,
    response_requested: bool,
    /// Minuten vor Beginn; `None`, wenn keine Erinnerung eingestellt ist.
    reminder_minutes: Option<i64>,
}

/// Teilnehmende, Text und Besprechungslink eines Termins, aus der Datenbank.
#[tauri::command]
pub async fn event_detail(
    state: State<'_, AppState>,
    account_id: String,
    event_id: String,
) -> CommandResult<EventDetail> {
    let account = state.account(&account_id)?;
    let event = db::get_event(&state.db, account.id(), &event_id)
        .await?
        .ok_or_else(|| CommandError::new(ErrorKind::NotFound, "Termin nicht gefunden"))?;
    let own_html = own_html(&event);
    Ok(EventDetail {
        organizer: event.organizer,
        attendees: event.attendees.unwrap_or_default(),
        own_html,
        body: event.body.filter(|b| !b.content.trim().is_empty()),
        join_url: event.join_url,
        categories: event.categories.unwrap_or_default(),
        response_requested: event.response_requested.unwrap_or(true),
        reminder_minutes: event
            .reminder_minutes
            .filter(|_| event.is_reminder_on == Some(true)),
    })
}

/// Ein Termin, dem man online beitreten kann.
fn is_online(event: &Event) -> bool {
    event.is_online_meeting == Some(true) || event.join_url.is_some()
}

fn own_html(event: &Event) -> Option<String> {
    let body = event
        .body
        .as_ref()
        .filter(|b| b.content_type == BodyType::Html && is_online(event))?;
    meeting::split(&body.content).map(|parts| parts.text)
}

// ---------- Termine schreiben ----------

/// Ein Termin, wie die Oberfläche ihn zum Anlegen oder Ändern übergibt.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EventInput {
    /// Kalender für neue Termine; beim Ändern ohne Bedeutung.
    #[serde(default)]
    calendar_id: Option<String>,
    subject: String,
    is_all_day: bool,
    /// Ortszeit `YYYY-MM-DDTHH:MM:SS` in `time_zone`; ganztägig Mitternacht,
    /// das Ende ist der Tag nach dem letzten.
    start: String,
    end: String,
    /// Dieselben Zeitpunkte in UTC (`…Z`) für die lokale Kopie; bei
    /// ganztägigen Terminen ohne Bedeutung.
    start_utc: String,
    end_utc: String,
    /// IANA-Name wie `Europe/Berlin`.
    time_zone: String,
    #[serde(default)]
    location: String,
    /// HTML der Beschreibung; `None` heißt beim Ändern „unverändert“.
    #[serde(default)]
    body_html: Option<String>,
    #[serde(default)]
    attendees: Vec<AttendeeInput>,
    /// `free`, `tentative`, `busy`, `oof` oder `workingElsewhere`.
    show_as: String,
    #[serde(default)]
    is_private: bool,
    /// Minuten vor Beginn; `None` ohne Erinnerung.
    reminder_minutes: Option<i64>,
    /// Nur beim Anlegen.
    #[serde(default)]
    recurrence: Option<Recurrence>,
    /// Als Teams-Besprechung. Beim Ändern zählt nur das Einschalten; Graph
    /// schaltet eine Besprechung nicht wieder ab.
    #[serde(default)]
    is_online_meeting: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttendeeInput {
    name: Option<String>,
    address: String,
    #[serde(default)]
    optional: bool,
}

const SHOW_AS: &[&str] = &["free", "tentative", "busy", "oof", "workingElsewhere"];
/// Längste Erinnerung, die Outlook anbietet: zwei Wochen.
const MAX_REMINDER_MINUTES: i64 = 14 * 24 * 60;
/// Meiste Termine einer Serie mit fester Anzahl, wie in Outlook.
const MAX_SERIES_COUNT: u32 = 999;

/// Geprüfte Zeiten eines Termins.
struct Times {
    start: ZonedTime,
    end: ZonedTime,
    start_utc: String,
    end_utc: String,
}

fn invalid(message: impl Into<String>) -> CommandError {
    CommandError::new(ErrorKind::Invalid, message)
}

impl EventInput {
    fn times(&self) -> CommandResult<Times> {
        if !is_time_zone_name(&self.time_zone) {
            return Err(invalid(format!(
                "Unbekannte Zeitzone „{}“.",
                self.time_zone
            )));
        }
        let (Some(start), Some(end)) = (parse_wall(&self.start), parse_wall(&self.end)) else {
            return Err(invalid("Beginn und Ende brauchen Datum und Uhrzeit."));
        };
        let (start_utc, end_utc) = if self.is_all_day {
            if start % 86_400 != 0 || end % 86_400 != 0 || end <= start {
                return Err(invalid(
                    "Ein ganztägiger Termin braucht ganze Tage und endet nach seinem Beginn.",
                ));
            }
            (
                format!("{}T00:00:00Z", &self.start[..10]),
                format!("{}T00:00:00Z", &self.end[..10]),
            )
        } else {
            let (Some(a), Some(b)) = (parse_utc(&self.start_utc), parse_utc(&self.end_utc)) else {
                return Err(invalid("Beginn und Ende fehlen in UTC."));
            };
            if end < start || b < a {
                return Err(invalid("Das Ende liegt vor dem Beginn."));
            }
            (self.start_utc.clone(), self.end_utc.clone())
        };
        let zoned = |date_time: &str| ZonedTime {
            date_time: date_time.to_owned(),
            time_zone: self.time_zone.clone(),
        };
        Ok(Times {
            start: zoned(&self.start),
            end: zoned(&self.end),
            start_utc,
            end_utc,
        })
    }

    fn validate(&self) -> CommandResult<Times> {
        let times = self.times()?;
        if let Some(bad) = self
            .attendees
            .iter()
            .find(|a| !is_plausible_address(Some(&a.address)))
        {
            return Err(invalid(format!(
                "„{}“ ist keine gültige Mailadresse.",
                bad.address
            )));
        }
        if !SHOW_AS.contains(&self.show_as.as_str()) {
            return Err(invalid(format!("Unbekannte Anzeige „{}“.", self.show_as)));
        }
        if let Some(minutes) = self.reminder_minutes
            && !(0..=MAX_REMINDER_MINUTES).contains(&minutes)
        {
            return Err(invalid("Erinnerungen gehen bis zu zwei Wochen vorher."));
        }
        if let Some(recurrence) = &self.recurrence {
            if !(1..=99).contains(&recurrence.interval) {
                return Err(invalid(
                    "Der Abstand der Wiederholung liegt zwischen 1 und 99.",
                ));
            }
            if let Some(until) = &recurrence.until
                && (parse_date(until).is_none() || until.as_str() < &self.start[..10])
            {
                return Err(invalid("Die Serie endet vor ihrem ersten Termin."));
            }
            if let Some(count) = recurrence.count {
                if recurrence.until.is_some() {
                    return Err(invalid(
                        "Eine Serie endet an einem Tag oder nach einer Anzahl, nicht beides.",
                    ));
                }
                if !(1..=MAX_SERIES_COUNT).contains(&count) {
                    return Err(invalid("Eine Serie hat zwischen 1 und 999 Terminen."));
                }
            }
            if !recurrence.weekdays.is_empty() {
                if recurrence.kind != RecurrenceKind::Weekly {
                    return Err(invalid("Wochentage gibt es nur bei wöchentlichen Serien."));
                }
                // Graph verlangt den ersten Termin am Beginn der Serie.
                let first = parse_date(&self.start[..10]).map(|(y, m, d)| weekday(y, m, d));
                if !first.is_some_and(|day| recurrence.weekdays.contains(&day)) {
                    return Err(invalid(
                        "Der Wochentag des ersten Termins gehört zur Serie.",
                    ));
                }
            }
        }
        Ok(times)
    }

    fn attendees(&self) -> Vec<Attendee> {
        self.attendees
            .iter()
            .map(|a| Attendee {
                name: a.name.clone().filter(|n| !n.trim().is_empty()),
                address: Some(a.address.trim().to_owned()),
                kind: Some(if a.optional { "optional" } else { "required" }.into()),
                response: Some("none".into()),
            })
            .collect()
    }

    fn sensitivity(&self) -> &'static str {
        if self.is_private { "private" } else { "normal" }
    }
}

/// Termin aus der Datenbank, mit dem Kalender, in dem er liegt.
async fn editable_event(
    state: &AppState,
    account_id: &str,
    event_id: &str,
) -> CommandResult<(Event, Calendar)> {
    let event = db::get_event(&state.db, account_id, event_id)
        .await?
        .ok_or_else(|| {
            CommandError::new(ErrorKind::NotFound, "Diesen Termin gibt es nicht mehr.")
        })?;
    let calendar = db::list_calendars(&state.db, account_id)
        .await?
        .into_iter()
        .find(|c| c.id == event.calendar_id)
        .ok_or_else(|| CommandError::new(ErrorKind::NotFound, "Der Kalender fehlt."))?;
    if calendar.can_edit == Some(false) {
        return Err(invalid(
            "In diesem Kalender lassen sich keine Termine ändern.",
        ));
    }
    Ok((event, calendar))
}

fn check_teams(calendar: &Calendar) -> CommandResult<()> {
    if calendar.teams_meetings == Some(false) {
        return Err(invalid(
            "In diesem Kalender lassen sich keine Teams-Besprechungen anlegen.",
        ));
    }
    Ok(())
}

fn check_scope(event: &Event, scope: EditScope) -> CommandResult<()> {
    if scope == EditScope::Series && event.series_master_id.is_none() {
        return Err(invalid("Der Termin gehört zu keiner Serie."));
    }
    Ok(())
}

/// Legt einen Termin an. Er steht sofort im Kalender und geht im
/// Hintergrund an den Anbieter; mit Teilnehmenden verschickt dieser die
/// Einladungen. Gibt die lokale ID des Termins zurück.
#[tauri::command]
pub async fn create_event(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
    event: EventInput,
) -> CommandResult<String> {
    let times = event.validate()?;
    let account = state.account(&account_id)?;
    let account_id = account.id();
    let calendars = db::list_calendars(&state.db, account_id).await?;
    let calendar = match &event.calendar_id {
        Some(id) => calendars.iter().find(|c| &c.id == id),
        None => calendars.iter().find(|c| c.is_default),
    }
    .ok_or_else(|| CommandError::new(ErrorKind::NotFound, "Der Kalender fehlt."))?;
    if calendar.can_edit == Some(false) {
        return Err(invalid(
            "In diesem Kalender lassen sich keine Termine anlegen.",
        ));
    }
    if event.is_online_meeting {
        check_teams(calendar)?;
    }
    let organizer = db::get_account(&state.db, account_id).await?;
    let attendees = event.attendees();
    let subject = event.subject.trim().to_owned();
    let location = event.location.trim().to_owned();
    let body_html = event.body_html.clone().unwrap_or_default();
    let fields = EventFields {
        subject: Some(subject.clone()),
        start: Some(times.start),
        end: Some(times.end),
        is_all_day: Some(event.is_all_day),
        location: (!location.is_empty()).then(|| location.clone()),
        body_html: (!body_html.is_empty()).then(|| body_html.clone()),
        attendees: (!attendees.is_empty()).then(|| attendees.clone()),
        show_as: Some(event.show_as.clone()),
        sensitivity: Some(event.sensitivity().into()),
        is_reminder_on: Some(event.reminder_minutes.is_some()),
        reminder_minutes: event.reminder_minutes,
        is_online_meeting: event.is_online_meeting.then_some(true),
    };
    let local = Event {
        event_type: Some("singleInstance".into()),
        subject: Some(subject),
        body: (!body_html.is_empty()).then_some(MessageBody {
            content_type: BodyType::Html,
            content: body_html,
        }),
        start: Some(times.start_utc),
        end: Some(times.end_utc),
        is_all_day: Some(event.is_all_day),
        location: (!location.is_empty()).then_some(location),
        organizer: organizer.map(|a| Recipient {
            name: a.display_name,
            address: Some(a.email),
        }),
        attendees: Some(attendees),
        response_status: Some("organizer".into()),
        is_organizer: Some(true),
        is_cancelled: Some(false),
        show_as: Some(event.show_as.clone()),
        sensitivity: Some(event.sensitivity().into()),
        is_reminder_on: Some(event.reminder_minutes.is_some()),
        reminder_minutes: event.reminder_minutes,
        is_online_meeting: Some(event.is_online_meeting),
        ..Event::default()
    };
    let op_id = auth::pkce::random_token();
    pending::queue_create(
        &state.db,
        account_id,
        &op_id,
        &calendar.id,
        fields,
        event.recurrence.clone(),
        local,
    )
    .await?;
    spawn_pending_changes(app, account);
    Ok(db::local_event_id(&op_id))
}

/// Was sich gegenüber dem gespeicherten Termin ändert: Felder für den
/// Anbieter, die lokale Wirkung und bei Serien die neue Uhrzeit.
fn changes(
    stored: &Event,
    input: &EventInput,
    times: Times,
    scope: EditScope,
) -> CommandResult<(EventFields, LocalChange, Option<SeriesTime>)> {
    let mut fields = EventFields::default();
    let mut local = Event::default();
    let mut shift = None;
    let mut series_time = None;

    let subject = input.subject.trim();
    if subject != stored.subject.as_deref().unwrap_or_default() {
        fields.subject = Some(subject.to_owned());
        local.subject = Some(subject.to_owned());
    }
    let location = input.location.trim();
    if location != stored.location.as_deref().unwrap_or_default() {
        fields.location = Some(location.to_owned());
        local.location = Some(location.to_owned());
    }
    if let Some(body) = &input.body_html
        && Some(body.as_str()) != stored.body.as_ref().map(|b| b.content.as_str())
    {
        fields.body_html = Some(body.clone());
        local.body = Some(MessageBody {
            content_type: BodyType::Html,
            content: body.clone(),
        });
    }
    if Some(input.show_as.as_str()) != stored.show_as.as_deref() {
        fields.show_as = Some(input.show_as.clone());
        local.show_as = Some(input.show_as.clone());
    }
    let was_private = matches!(
        stored.sensitivity.as_deref(),
        Some("private" | "confidential")
    );
    if input.is_private != was_private {
        fields.sensitivity = Some(input.sensitivity().into());
        local.sensitivity = Some(input.sensitivity().into());
    }
    let reminder = stored
        .reminder_minutes
        .filter(|_| stored.is_reminder_on == Some(true));
    if input.reminder_minutes != reminder {
        fields.is_reminder_on = Some(input.reminder_minutes.is_some());
        local.is_reminder_on = Some(input.reminder_minutes.is_some());
        if let Some(minutes) = input.reminder_minutes {
            fields.reminder_minutes = Some(minutes);
            local.reminder_minutes = Some(minutes);
        }
    }

    if input.is_online_meeting && !is_online(stored) {
        if scope == EditScope::Occurrence && stored.series_master_id.is_some() {
            return Err(invalid(
                "Eine Teams-Besprechung wird nur die ganze Serie, nicht ein einzelner Termin daraus.",
            ));
        }
        fields.is_online_meeting = Some(true);
        local.is_online_meeting = Some(true);
    }

    // Teilnehmende: Räume und Geräte bleiben, wie sie sind.
    let stored_attendees = stored.attendees.clone().unwrap_or_default();
    let key = |a: &Attendee| {
        (
            a.address.as_deref().unwrap_or_default().to_lowercase(),
            a.kind.as_deref() == Some("optional"),
        )
    };
    let organizer = stored
        .organizer
        .as_ref()
        .and_then(|o| o.address.as_deref())
        .map(str::to_lowercase);
    let people: BTreeSet<_> = stored_attendees
        .iter()
        .filter(|a| a.kind.as_deref() != Some("resource"))
        .filter(|a| a.address.as_deref().map(str::to_lowercase) != organizer)
        .map(key)
        .collect();
    let wanted = input.attendees();
    if wanted.iter().map(key).collect::<BTreeSet<_>>() != people {
        let mut list: Vec<Attendee> = wanted
            .into_iter()
            .map(|a| {
                // Wer schon geantwortet hat, behält seine Antwort.
                let response = stored_attendees
                    .iter()
                    .find(|s| key(s).0 == key(&a).0)
                    .and_then(|s| s.response.clone());
                Attendee {
                    response: response.or(a.response),
                    ..a
                }
            })
            .collect();
        list.extend(
            stored_attendees
                .iter()
                .filter(|a| a.kind.as_deref() == Some("resource"))
                .cloned(),
        );
        fields.attendees = Some(list.clone());
        local.attendees = Some(list);
    }

    let times_changed = Some(input.is_all_day) != stored.is_all_day
        || Some(times.start_utc.as_str()) != stored.start.as_deref()
        || Some(times.end_utc.as_str()) != stored.end.as_deref();
    if times_changed {
        match scope {
            EditScope::Occurrence => {
                fields.start = Some(times.start);
                fields.end = Some(times.end);
                fields.is_all_day = Some(input.is_all_day);
                local.start = Some(times.start_utc);
                local.end = Some(times.end_utc);
                local.is_all_day = Some(input.is_all_day);
            }
            EditScope::Series => {
                let (Some(old_start), Some(new_start), Some(new_end)) = (
                    stored.start.as_deref().and_then(parse_utc),
                    parse_utc(&times.start_utc),
                    parse_utc(&times.end_utc),
                ) else {
                    return Err(invalid("Die Zeiten der Serie sind unlesbar."));
                };
                if Some(input.is_all_day) != stored.is_all_day
                    || input.is_all_day
                    || (new_start - old_start).abs() >= 86_400
                {
                    return Err(invalid(
                        "Bei einer ganzen Serie lassen sich nur Uhrzeit und Dauer ändern, nicht der Tag.",
                    ));
                }
                let delta = (new_start - old_start) / 60;
                let duration = (new_end - new_start) / 60;
                series_time = Some(SeriesTime {
                    start_delta_minutes: delta,
                    duration_minutes: duration,
                    time_zone: input.time_zone.clone(),
                });
                shift = Some((delta, duration));
            }
        }
    }
    Ok((
        fields,
        LocalChange {
            change: local,
            shift,
        },
        series_time,
    ))
}

/// Ändert einen Termin, ein Vorkommen oder die ganze Serie. Nur geänderte
/// Felder gehen an den Anbieter; der verschickt bei Besprechungen die
/// Aktualisierung an die Teilnehmenden.
#[tauri::command]
pub async fn update_event(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
    event_id: String,
    scope: EditScope,
    event: EventInput,
) -> CommandResult<()> {
    let times = event.validate()?;
    let account = state.account(&account_id)?;
    let account_id = account.id();
    let (stored, calendar) = editable_event(&state, account_id, &event_id).await?;
    check_scope(&stored, scope)?;
    if stored.is_organizer == Some(false) {
        return Err(invalid(
            "Nur wer eingeladen hat, kann den Termin ändern. Antworte stattdessen auf die Einladung.",
        ));
    }
    let (fields, local, series_time) = changes(&stored, &event, times, scope)?;
    if fields.is_online_meeting == Some(true) {
        check_teams(&calendar)?;
    }
    if fields.is_empty() && series_time.is_none() {
        return Ok(());
    }
    pending::queue_update(
        &state.db,
        account_id,
        &auth::pkce::random_token(),
        &stored,
        scope,
        fields,
        series_time,
        local,
    )
    .await?;
    spawn_pending_changes(app, account);
    Ok(())
}

/// Löscht einen Termin, ein Vorkommen oder die ganze Serie. Bei eigenen
/// Besprechungen bekommen die Teilnehmenden eine Absage.
#[tauri::command]
pub async fn delete_event(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
    event_id: String,
    scope: EditScope,
) -> CommandResult<()> {
    let account = state.account(&account_id)?;
    let account_id = account.id();
    let (stored, _) = editable_event(&state, account_id, &event_id).await?;
    check_scope(&stored, scope)?;
    pending::queue_delete(
        &state.db,
        account_id,
        &auth::pkce::random_token(),
        &stored,
        scope,
    )
    .await?;
    spawn_pending_changes(app, account);
    Ok(())
}

/// Antwortet auf eine Einladung, für ein Vorkommen oder die ganze Serie.
/// Mit `send_response` erfährt der Organisator die Antwort samt Kommentar.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn respond_to_event(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
    event_id: String,
    scope: EditScope,
    response: EventResponse,
    comment: Option<String>,
    send_response: bool,
) -> CommandResult<()> {
    let account = state.account(&account_id)?;
    let account_id = account.id();
    let (stored, _) = editable_event(&state, account_id, &event_id).await?;
    check_scope(&stored, scope)?;
    if stored.is_organizer != Some(false) {
        return Err(invalid("Auf eigene Termine gibt es nichts zu antworten."));
    }
    let comment = comment
        .map(|c| c.trim().to_owned())
        .filter(|c| !c.is_empty());
    pending::queue_respond(
        &state.db,
        account_id,
        &auth::pkce::random_token(),
        &stored,
        scope,
        response,
        comment,
        send_response,
    )
    .await?;
    spawn_pending_changes(app, account);
    Ok(())
}

#[derive(Debug, Serialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ChangeStatus {
    /// Wartet auf den nächsten Versuch.
    Queued,
    /// Vom Anbieter abgelehnt; wartet auf „Erneut versuchen“ oder „Verwerfen“.
    Failed,
}

/// Eine eigene Änderung an einem Termin, die noch nicht beim Anbieter ist.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarChange {
    id: String,
    /// `create`, `update`, `delete` oder `respond`.
    kind: &'static str,
    subject: String,
    status: ChangeStatus,
    attempts: i64,
    last_error: Option<String>,
    created_at: String,
    next_attempt_at: String,
}

/// Eigene Änderungen an Terminen, die noch nicht beim Anbieter angekommen
/// sind, älteste zuerst.
#[tauri::command]
pub async fn calendar_changes(
    state: State<'_, AppState>,
    account_id: String,
) -> CommandResult<Vec<CalendarChange>> {
    let account = state.account(&account_id)?;
    let ops = db::list_pending_ops(&state.db, account.id()).await?;
    Ok(ops
        .into_iter()
        .filter(|op| matches!(op.op, PendingChange::Event(_)))
        .map(|op| CalendarChange {
            kind: op.op.kind(),
            id: op.id,
            subject: op.label,
            status: match op.status {
                db::PendingStatus::Queued => ChangeStatus::Queued,
                db::PendingStatus::Failed => ChangeStatus::Failed,
            },
            attempts: op.attempts,
            last_error: op.last_error,
            created_at: op.created_at,
            next_attempt_at: op.next_attempt_at,
        })
        .collect())
}

/// Versucht eine wartende oder abgelehnte Änderung sofort erneut.
#[tauri::command]
pub async fn retry_calendar_change(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
    id: String,
) -> CommandResult<()> {
    let account = state.account(&account_id)?;
    if !db::requeue_op(&state.db, account.id(), &id).await? {
        return Err(CommandError::new(
            ErrorKind::NotFound,
            "Die Änderung wartet nicht mehr.",
        ));
    }
    spawn_pending_changes(app, account);
    Ok(())
}

/// Verwirft eine Änderung. Lokal gilt danach wieder der Stand des Anbieters:
/// Der Kalender wird dafür vollständig neu abgeglichen.
#[tauri::command]
pub async fn discard_calendar_change(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
    id: String,
) -> CommandResult<()> {
    let account = state.account(&account_id)?;
    let calendar = {
        let _pending = account.pending_lock.lock().await;
        let account_id = account.id();
        let calendar = pending::discard_op(&state.db, account_id, &id).await?;
        if let Some(calendar) = &calendar {
            db::clear_event_sync_states_except(&state.db, account_id, calendar, "").await?;
        }
        calendar
    };
    if let Some(calendar) = calendar {
        tauri::async_runtime::spawn(async move {
            let also = BTreeSet::from([calendar]);
            let synced = account.sync_calendar_now(false, &also).await;
            emit_sync(&app, &account, synced);
        });
    }
    Ok(())
}

impl AccountState {
    /// Schickt die fälligen eigenen Änderungen an Terminen und Mails an den Anbieter.
    pub(super) async fn process_pending_now(&self) -> CommandResult<PendingReport> {
        self.sign_out_signal
            .run(async {
                let _pending = self.pending_lock.lock().await;
                Ok(sync::process_pending_ops(&self.db, &self.graph()?, self.id()).await?)
            })
            .await
    }
}

/// Meldet das Ergebnis eines Kalenderabgleichs der Oberfläche.
pub(super) fn emit_sync(
    app: &AppHandle,
    account: &AccountState,
    result: CommandResult<CalendarSyncSummary>,
) {
    match result {
        Ok(summary) => emit_for(app, account, CALENDAR_SYNCED_EVENT, summary),
        Err(e) if e.kind == ErrorKind::SignedOut => {}
        Err(e) => emit_for(app, account, CALENDAR_SYNC_FAILED_EVENT, e),
    }
}

/// Schickt eigene Änderungen an Terminen, Mails und Kontakten an den Anbieter und
/// meldet der Oberfläche, wo sich etwas getan hat. Gibt die Kalender zurück,
/// die danach abgeglichen werden sollten, damit Serien und Antworten vom
/// Anbieter kommen.
pub(super) async fn process_pending_changes(
    app: &AppHandle,
    account: &AccountState,
) -> BTreeSet<String> {
    process_and_report(app, account)
        .await
        .map(|report| report.calendars)
        .unwrap_or_default()
}

/// Wie `spawn_pending_changes`, wartet aber und gibt den Bericht zurück;
/// `None`, wenn sich gerade nichts abarbeiten lässt, etwa abgemeldet.
pub(super) async fn send_pending_changes(
    app: &AppHandle,
    account: &AccountState,
) -> Option<PendingReport> {
    let report = process_and_report(app, account).await?;
    if !report.calendars.is_empty() {
        let synced = account.sync_calendar_now(false, &report.calendars).await;
        emit_sync(app, account, synced);
    }
    Some(report)
}

async fn process_and_report(app: &AppHandle, account: &AccountState) -> Option<PendingReport> {
    let report = account.process_pending_now().await.ok()?;
    if report.events_changed {
        emit_for(app, account, CALENDAR_CHANGES_EVENT, ());
    }
    if report.mail_changed {
        emit_for(app, account, super::MAIL_CHANGES_EVENT, ());
    }
    if report.contacts_changed {
        let summary = super::ContactChangesSummary::new(&report.created_contacts);
        emit_for(app, account, super::CONTACT_CHANGES_EVENT, summary);
    }
    Some(report)
}

/// Arbeitet die allgemeine Outbox sofort ab, etwa nach einer neuen Änderung.
pub(super) fn spawn_pending_changes(app: AppHandle, account: Arc<AccountState>) {
    tauri::async_runtime::spawn(async move {
        send_pending_changes(&app, &account).await;
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::civil::Weekday;

    #[test]
    fn accepts_only_utc_times() {
        assert_eq!(
            utc_seconds("2026-12-07T00:00:00.000Z").as_deref(),
            Some("2026-12-07T00:00:00Z")
        );
        assert_eq!(
            utc_seconds("2026-12-07T23:59:59Z").as_deref(),
            Some("2026-12-07T23:59:59Z")
        );
        for bad in [
            "2026-12-07T00:00:00",
            "2026-12-07T00:00:00+01:00",
            "2026-12-07",
            "2026-12-07T00:00:00.Z",
            "x026-12-07T00:00:00Z",
            "2026-12-07 00:00:00Z",
        ] {
            assert_eq!(utc_seconds(bad), None, "{bad}");
        }
    }

    #[test]
    fn keeps_only_valid_hex_colors() {
        let summary = |hex: &str| {
            CalendarSummary::from(Calendar {
                id: "c".into(),
                hex_color: Some(hex.into()),
                ..Calendar::default()
            })
            .hex_color
        };
        assert_eq!(summary("#e07a1f").as_deref(), Some("#e07a1f"));
        assert_eq!(summary(""), None);
        assert_eq!(summary("red"), None);
        assert_eq!(summary("#e07a1f;background:url(x)"), None);
    }

    #[test]
    fn event_without_start_is_skipped_and_series_are_marked() {
        assert!(EventSummary::from_event(Event::default()).is_none());
        let occurrence = EventSummary::from_event(Event {
            id: "e".into(),
            start: Some("2026-12-07T08:00:00Z".into()),
            event_type: Some("occurrence".into()),
            sensitivity: Some("private".into()),
            ..Event::default()
        })
        .unwrap();
        assert!(occurrence.is_recurring);
        assert!(occurrence.is_private);
        assert_eq!(occurrence.end, "2026-12-07T08:00:00Z");
    }

    fn input() -> EventInput {
        EventInput {
            calendar_id: None,
            subject: "Jour fixe".into(),
            is_all_day: false,
            start: "2027-04-05T09:00:00".into(),
            end: "2027-04-05T09:30:00".into(),
            start_utc: "2027-04-05T07:00:00Z".into(),
            end_utc: "2027-04-05T07:30:00Z".into(),
            time_zone: "Europe/Berlin".into(),
            location: "Raum Rhein".into(),
            body_html: None,
            attendees: vec![],
            show_as: "busy".into(),
            is_private: false,
            reminder_minutes: Some(15),
            recurrence: None,
            is_online_meeting: false,
        }
    }

    fn stored() -> Event {
        Event {
            id: "occ-0405".into(),
            calendar_id: "cal".into(),
            series_master_id: Some("series".into()),
            event_type: Some("occurrence".into()),
            subject: Some("Jour fixe".into()),
            start: Some("2027-04-05T07:00:00Z".into()),
            end: Some("2027-04-05T07:30:00Z".into()),
            is_all_day: Some(false),
            location: Some("Raum Rhein".into()),
            show_as: Some("busy".into()),
            sensitivity: Some("normal".into()),
            is_reminder_on: Some(true),
            reminder_minutes: Some(15),
            organizer: Some(Recipient {
                name: Some("Alex".into()),
                address: Some("alex@example.org".into()),
            }),
            attendees: Some(vec![
                Attendee {
                    name: Some("Alex".into()),
                    address: Some("Alex@example.org".into()),
                    kind: Some("required".into()),
                    response: Some("organizer".into()),
                },
                Attendee {
                    name: Some("Jana".into()),
                    address: Some("jana@example.org".into()),
                    kind: Some("required".into()),
                    response: Some("accepted".into()),
                },
                Attendee {
                    name: Some("Raum Rhein".into()),
                    address: Some("rhein@example.org".into()),
                    kind: Some("resource".into()),
                    response: Some("accepted".into()),
                },
            ]),
            ..Event::default()
        }
    }

    fn weekly() -> Recurrence {
        Recurrence {
            kind: RecurrenceKind::Weekly,
            interval: 1,
            weekdays: Vec::new(),
            until: None,
            count: None,
        }
    }

    fn jana(optional: bool) -> AttendeeInput {
        AttendeeInput {
            name: Some("Jana".into()),
            address: "JANA@example.org".into(),
            optional,
        }
    }

    #[test]
    fn validates_times_zone_and_details() {
        assert!(input().validate().is_ok());
        let mut series = input();
        series.recurrence = Some(Recurrence {
            interval: 2,
            weekdays: vec![Weekday::Monday, Weekday::Thursday],
            count: Some(10),
            ..weekly()
        });
        assert!(series.validate().is_ok());
        let mut all_day = input();
        all_day.is_all_day = true;
        all_day.start = "2027-04-05T00:00:00".into();
        all_day.end = "2027-04-06T00:00:00".into();
        let times = all_day.validate().unwrap();
        assert_eq!(times.start_utc, "2027-04-05T00:00:00Z");
        assert_eq!(times.end_utc, "2027-04-06T00:00:00Z");
        all_day.end = all_day.start.clone();
        assert!(all_day.validate().is_err());

        type Edit = fn(&mut EventInput);
        let cases: [(&str, Edit); 12] = [
            ("Ende vor Beginn", |i| i.end = "2027-04-05T08:00:00".into()),
            ("UTC fehlt", |i| i.start_utc = "2027-04-05T07:00:00".into()),
            ("Zone", |i| i.time_zone = "Europe/Berlin\"".into()),
            ("Adresse", |i| {
                i.attendees = vec![AttendeeInput {
                    name: None,
                    address: "jana".into(),
                    optional: false,
                }]
            }),
            ("Anzeige", |i| i.show_as = "busy;x".into()),
            ("Erinnerung", |i| i.reminder_minutes = Some(-5)),
            ("Abstand", |i| {
                i.recurrence = Some(Recurrence {
                    interval: 0,
                    ..weekly()
                })
            }),
            ("Ende der Serie", |i| {
                i.recurrence = Some(Recurrence {
                    until: Some("2027-04-04".into()),
                    ..weekly()
                })
            }),
            ("Anzahl", |i| {
                i.recurrence = Some(Recurrence {
                    count: Some(0),
                    ..weekly()
                })
            }),
            ("Ende und Anzahl", |i| {
                i.recurrence = Some(Recurrence {
                    until: Some("2027-06-30".into()),
                    count: Some(5),
                    ..weekly()
                })
            }),
            ("Wochentage ohne den ersten Tag", |i| {
                i.recurrence = Some(Recurrence {
                    weekdays: vec![Weekday::Tuesday],
                    ..weekly()
                })
            }),
            ("Wochentage einer täglichen Serie", |i| {
                i.recurrence = Some(Recurrence {
                    kind: RecurrenceKind::Daily,
                    weekdays: vec![Weekday::Monday],
                    ..weekly()
                })
            }),
        ];
        for (name, edit) in cases {
            let mut bad = input();
            edit(&mut bad);
            let err = bad
                .validate()
                .err()
                .unwrap_or_else(|| panic!("{name} angenommen"));
            assert_eq!(err.kind, ErrorKind::Invalid, "{name}");
        }
    }

    fn diff(
        input: &EventInput,
        scope: EditScope,
    ) -> CommandResult<(EventFields, LocalChange, Option<SeriesTime>)> {
        changes(&stored(), input, input.validate().unwrap(), scope)
    }

    #[test]
    fn unchanged_input_changes_nothing() {
        let mut same = input();
        same.attendees = vec![jana(false)];
        let (fields, local, series) = diff(&same, EditScope::Occurrence).unwrap();
        assert!(fields.is_empty());
        assert!(series.is_none());
        assert!(local.shift.is_none());
    }

    #[test]
    fn sends_only_changed_fields_and_keeps_rooms_and_answers() {
        let mut changed = input();
        changed.subject = " Jour fixe neu ".into();
        changed.location = String::new();
        changed.reminder_minutes = None;
        changed.attendees = vec![
            jana(true),
            AttendeeInput {
                name: None,
                address: "marek@example.org".into(),
                optional: false,
            },
        ];
        let (fields, _, _) = diff(&changed, EditScope::Occurrence).unwrap();
        assert_eq!(fields.subject.as_deref(), Some("Jour fixe neu"));
        assert_eq!(fields.location.as_deref(), Some(""));
        assert_eq!(fields.is_reminder_on, Some(false));
        assert_eq!(fields.reminder_minutes, None);
        assert_eq!(fields.start, None);
        let attendees = fields.attendees.unwrap();
        let summary: Vec<_> = attendees
            .iter()
            .map(|a| {
                (
                    a.address.as_deref().unwrap(),
                    a.kind.as_deref().unwrap(),
                    a.response.as_deref().unwrap(),
                )
            })
            .collect();
        assert_eq!(
            summary,
            [
                ("JANA@example.org", "optional", "accepted"),
                ("marek@example.org", "required", "none"),
                ("rhein@example.org", "resource", "accepted"),
            ]
        );
    }

    #[test]
    fn turns_events_into_teams_meetings_but_never_back() {
        let mut online = input();
        online.is_online_meeting = true;
        let (fields, local, _) = diff(&online, EditScope::Series).unwrap();
        assert_eq!(fields.is_online_meeting, Some(true));
        assert_eq!(local.change.is_online_meeting, Some(true));
        // Nur ein Vorkommen einer Serie geht nicht, ein einzelner Termin schon.
        assert!(diff(&online, EditScope::Occurrence).is_err());
        let single = Event {
            series_master_id: None,
            ..stored()
        };
        let times = online.validate().unwrap();
        let (fields, _, _) = changes(&single, &online, times, EditScope::Occurrence).unwrap();
        assert_eq!(fields.is_online_meeting, Some(true));

        let already = Event {
            is_online_meeting: Some(true),
            ..stored()
        };
        for wanted in [true, false] {
            let mut same = input();
            same.is_online_meeting = wanted;
            let times = same.validate().unwrap();
            let (fields, _, _) = changes(&already, &same, times, EditScope::Occurrence).unwrap();
            assert_eq!(fields.is_online_meeting, None);
        }
        let blocked = Calendar {
            teams_meetings: Some(false),
            ..Calendar::default()
        };
        assert!(check_teams(&blocked).is_err());
        assert!(check_teams(&Calendar::default()).is_ok());
    }

    #[test]
    fn hides_the_join_block_only_from_online_meetings() {
        let html = include_str!("../../fixtures/graph/teams_body.html");
        let mut event = Event {
            is_online_meeting: Some(true),
            body: Some(MessageBody {
                content_type: BodyType::Html,
                content: html.into(),
            }),
            ..stored()
        };
        let own = own_html(&event).unwrap();
        assert!(own.contains("Passt euch 12 Uhr?"));
        assert!(!own.contains("meetup-join"));
        event.is_online_meeting = Some(false);
        assert_eq!(own_html(&event), None);
    }

    #[test]
    fn moving_an_occurrence_sends_zoned_times() {
        let mut moved = input();
        moved.start = "2027-04-06T10:00:00".into();
        moved.end = "2027-04-06T11:00:00".into();
        moved.start_utc = "2027-04-06T08:00:00Z".into();
        moved.end_utc = "2027-04-06T09:00:00Z".into();
        let (fields, local, series) = diff(&moved, EditScope::Occurrence).unwrap();
        assert_eq!(fields.start.unwrap().date_time, "2027-04-06T10:00:00");
        assert_eq!(fields.end.unwrap().time_zone, "Europe/Berlin");
        assert_eq!(local.change.start.as_deref(), Some("2027-04-06T08:00:00Z"));
        assert!(series.is_none());
    }

    #[test]
    fn series_changes_only_time_of_day_and_duration() {
        let mut later = input();
        later.start = "2027-04-05T10:30:00".into();
        later.end = "2027-04-05T11:00:00".into();
        later.start_utc = "2027-04-05T08:30:00Z".into();
        later.end_utc = "2027-04-05T09:00:00Z".into();
        let (fields, local, series) = diff(&later, EditScope::Series).unwrap();
        assert_eq!(fields.start, None);
        assert_eq!(
            series,
            Some(SeriesTime {
                start_delta_minutes: 90,
                duration_minutes: 30,
                time_zone: "Europe/Berlin".into()
            })
        );
        assert_eq!(local.shift, Some((90, 30)));

        let mut other_day = later.clone();
        other_day.start = "2027-04-06T10:30:00".into();
        other_day.end = "2027-04-06T11:00:00".into();
        other_day.start_utc = "2027-04-06T08:30:00Z".into();
        other_day.end_utc = "2027-04-06T09:00:00Z".into();
        assert_eq!(
            diff(&other_day, EditScope::Series).unwrap_err().kind,
            ErrorKind::Invalid
        );
    }

    #[test]
    fn scope_series_needs_a_series() {
        let single = Event {
            series_master_id: None,
            ..stored()
        };
        assert!(check_scope(&single, EditScope::Series).is_err());
        assert!(check_scope(&single, EditScope::Occurrence).is_ok());
        assert!(check_scope(&stored(), EditScope::Series).is_ok());
    }
}
