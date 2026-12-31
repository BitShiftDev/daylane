//! Abgleich der Kalender und ihrer Termine.
//!
//! - Die Kalenderliste kommt bei jedem Lauf vollständig; Graph kennt dafür kein Delta.
//! - Termine liegen in einem festen Zeitraum (`window_around`), der sich mit
//!   dem Monat verschiebt. Serien löst der Anbieter darin zu einzelnen
//!   Vorkommen auf; die App rechnet Wiederholungen nicht selbst aus.
//! - Der Standardkalender wird per `calendarView/delta` abgeglichen. Ein
//!   Delta-Link gilt nur für seinen Zeitraum; verschiebt sich der Zeitraum,
//!   beginnt ein Vollabgleich, der alles außerhalb entfernt.
//! - Für weitere Kalender bietet Graph v1.0 kein Delta. Sie werden vollständig
//!   abgefragt; seltener, das entscheidet der Aufrufer.

use std::collections::HashSet;

use sqlx::SqliteConnection;

use super::{SyncError, SyncReport, Target, run, with_retry};
use crate::civil::civil_from_days;
use crate::db::{self, Db};
use crate::model::{Calendar, Event, Page, TimeWindow};
use crate::provider::{CalendarProvider, ProviderError};

/// So viele Monate vor dem laufenden beginnt der Zeitraum.
pub const MONTHS_BACK: i64 = 3;
/// Der Zeitraum endet am Ersten des Monats, der so viele Monate nach dem
/// laufenden liegt; er umfasst also die nächsten zwölf Monate vollständig.
pub const MONTHS_AHEAD: i64 = 13;

/// Zeitraum für den Abgleich zum Zeitpunkt `unix_seconds` (UTC): vom Ersten
/// des Monats `MONTHS_BACK` Monate zuvor bis zum Ersten `MONTHS_AHEAD` Monate danach.
pub fn window_around(unix_seconds: i64) -> TimeWindow {
    months_around(unix_seconds, MONTHS_BACK, MONTHS_AHEAD)
}

/// Vom Ersten des Monats `back` Monate vor dem laufenden bis zum Ersten `ahead` Monate danach.
pub fn months_around(unix_seconds: i64, back: i64, ahead: i64) -> TimeWindow {
    let (year, month, _) = civil_from_days(unix_seconds.div_euclid(86_400));
    let first = |delta: i64| {
        let index = year * 12 + (month - 1) + delta;
        format!(
            "{:04}-{:02}-01T00:00:00Z",
            index.div_euclid(12),
            index.rem_euclid(12) + 1
        )
    };
    TimeWindow {
        start: first(-back),
        end: first(ahead),
    }
}

/// Gleicht die Kalenderliste ab. Kalender, die der Anbieter nicht mehr
/// nennt, verschwinden samt ihren Terminen.
pub async fn sync_calendar_list<P: CalendarProvider>(
    db: &Db,
    provider: &P,
    account_id: &str,
) -> Result<SyncReport, SyncError> {
    let calendars = with_retry(|| provider.calendars()).await?;
    let mut report = SyncReport {
        full: true,
        ..SyncReport::default()
    };
    let mut tx = db::begin_write(db).await?;
    let known = db::calendar_ids(&mut tx, account_id).await?;
    let current: HashSet<&str> = calendars.iter().map(|c| c.id.as_str()).collect();
    let before = db::list_calendars_in(&mut tx, account_id).await?;
    for (position, calendar) in calendars.iter().enumerate() {
        let changed = before.iter().find(|c| c.id == calendar.id) != Some(calendar);
        db::upsert_calendar(&mut tx, account_id, calendar, position as i64).await?;
        if changed {
            report.upserted += 1;
        }
    }
    for stale in known.iter().filter(|id| !current.contains(id.as_str())) {
        db::delete_calendar(&mut tx, account_id, stale).await?;
        report.removed += 1;
    }
    tx.commit().await?;
    Ok(report)
}

/// Gleicht die Termine eines Kalenders im Zeitraum `window` ab: den
/// Standardkalender per Delta, andere vollständig.
pub async fn sync_events<P: CalendarProvider>(
    db: &Db,
    provider: &P,
    account_id: &str,
    calendar: &Calendar,
    window: &TimeWindow,
) -> Result<SyncReport, SyncError> {
    if calendar.is_default {
        let target = EventsDelta {
            provider,
            account_id,
            calendar_id: &calendar.id,
            window,
        };
        // Stände für frühere Zeiträume sind wertlos; ohne Stand für den
        // aktuellen beginnt `run` einen Vollabgleich.
        db::clear_event_sync_states_except(db, account_id, &calendar.id, &target.resource())
            .await?;
        run(db, &target).await
    } else {
        db::clear_event_sync_states_except(db, account_id, &calendar.id, "").await?;
        run(
            db,
            &EventsList {
                provider,
                account_id,
                calendar_id: &calendar.id,
                window,
            },
        )
        .await
    }
}

/// Speichert einen Termin vom Anbieter, außer es steht eine eigene Änderung
/// an ihm oder seiner Serie aus: Die gilt lokal schon und soll nicht vom
/// älteren Stand des Anbieters überschrieben werden. Nach der Änderung
/// meldet der Anbieter den Termin ohnehin erneut.
async fn upsert_unless_pending(
    conn: &mut SqliteConnection,
    account_id: &str,
    event: &Event,
) -> sqlx::Result<()> {
    if db::event_has_pending_op(
        conn,
        account_id,
        &event.id,
        event.series_master_id.as_deref(),
    )
    .await?
    {
        return Ok(());
    }
    db::upsert_event(conn, account_id, event).await
}

struct EventsDelta<'a, P> {
    provider: &'a P,
    account_id: &'a str,
    calendar_id: &'a str,
    window: &'a TimeWindow,
}

impl<P: CalendarProvider> Target for EventsDelta<'_, P> {
    type Item = Event;

    fn account_id(&self) -> &str {
        self.account_id
    }
    fn resource(&self) -> String {
        db::events_resource(self.calendar_id, self.window.key())
    }
    fn id(item: &Event) -> &str {
        &item.id
    }
    async fn fetch(&self, cursor: Option<&str>) -> Result<Page<Event>, ProviderError> {
        self.provider
            .events_delta(self.calendar_id, self.window, cursor)
            .await
    }
    async fn upsert(&self, conn: &mut SqliteConnection, item: &Event) -> sqlx::Result<()> {
        upsert_unless_pending(conn, self.account_id, item).await
    }
    async fn remove(&self, conn: &mut SqliteConnection, id: &str) -> sqlx::Result<()> {
        db::delete_event_in_calendar(conn, self.account_id, self.calendar_id, id).await
    }
    async fn known_ids(&self, conn: &mut SqliteConnection) -> sqlx::Result<HashSet<String>> {
        db::event_ids_in_calendar(conn, self.account_id, self.calendar_id).await
    }
}

struct EventsList<'a, P> {
    provider: &'a P,
    account_id: &'a str,
    calendar_id: &'a str,
    window: &'a TimeWindow,
}

impl<P: CalendarProvider> Target for EventsList<'_, P> {
    type Item = Event;
    const INCREMENTAL: bool = false;

    fn account_id(&self) -> &str {
        self.account_id
    }
    fn resource(&self) -> String {
        db::events_resource(self.calendar_id, self.window.key())
    }
    fn id(item: &Event) -> &str {
        &item.id
    }
    async fn fetch(&self, cursor: Option<&str>) -> Result<Page<Event>, ProviderError> {
        self.provider
            .calendar_view(self.calendar_id, self.window, cursor)
            .await
    }
    async fn upsert(&self, conn: &mut SqliteConnection, item: &Event) -> sqlx::Result<()> {
        upsert_unless_pending(conn, self.account_id, item).await
    }
    async fn remove(&self, conn: &mut SqliteConnection, id: &str) -> sqlx::Result<()> {
        db::delete_event_in_calendar(conn, self.account_id, self.calendar_id, id).await
    }
    async fn known_ids(&self, conn: &mut SqliteConnection) -> sqlx::Result<HashSet<String>> {
        db::event_ids_in_calendar(conn, self.account_id, self.calendar_id).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sekunden seit 1970 für einen Tag um Mitternacht UTC.
    fn at(year: i64, month: i64, day: i64) -> i64 {
        // Rückweg zu `civil_from_days`, nur für Tests: Tage bis zum Datum zählen.
        let mut days = 0;
        while civil_from_days(days) < (year, month, day) {
            days += 1;
        }
        days * 86_400
    }

    #[test]
    fn window_spans_three_months_back_and_a_year_ahead() {
        let window = window_around(at(2026, 12, 11) + 13 * 3600);
        assert_eq!(window.start, "2026-09-01T00:00:00Z");
        assert_eq!(window.end, "2028-01-01T00:00:00Z");
        assert_eq!(window.key(), "2026-09");
    }

    #[test]
    fn window_crosses_year_boundaries() {
        let window = window_around(at(2027, 2, 1));
        assert_eq!(window.start, "2026-11-01T00:00:00Z");
        assert_eq!(window.end, "2028-03-01T00:00:00Z");
    }

    #[test]
    fn window_moves_with_the_month() {
        let last = window_around(at(2026, 12, 31) + 86_399);
        let next = window_around(at(2027, 1, 1));
        assert_eq!(last.key(), "2026-09");
        assert_eq!(next.key(), "2026-10");
    }
}
