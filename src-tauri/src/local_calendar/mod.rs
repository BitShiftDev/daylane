//! Lokaler Kalender eines IMAP-Kontos: Termine, die es nur auf diesem Rechner gibt.
//!
//! Er hat keinen Anbieter, also auch keinen Abgleich und keine Outbox. Eigene
//! Änderungen gelten sofort. Gespeichert sind sie in `local_event`, Serien als
//! Vorlage. Daraus rechnet `series` die einzelnen Termine aus und legt sie wie die
//! eines Anbieters in `event` ab: So kommen Ansichten, Suche und Erinnerungen ohne
//! eigenen Weg an sie heran.
//!
//! Vorkommen von Serien stehen nur in einem Zeitraum um heute (`window`), einzelne
//! Termine immer. Verschiebt er sich mit dem Monat, entsteht `event` neu.

mod series;

use std::sync::atomic::Ordering;

use sqlx::SqliteConnection;

use crate::accounts::AccountState;
use crate::auth::pkce::random_token;
use crate::background::calendar::CalendarSyncSummary;
use crate::civil::{format_wall, now_seconds, parse_utc, parse_wall};
use crate::db::{self, LocalEvent};
use crate::error::{CommandError, CommandResult, ErrorKind};
use crate::model::{Calendar, EditScope, Event, EventFields, Recurrence, SeriesTime, TimeWindow};
use crate::provider::ProviderError;
use crate::sync;
use crate::texts;

/// So viele Monate vor und nach dem laufenden sind Vorkommen von Serien zu sehen.
const MONTHS_AROUND: i64 = 5 * 12;

fn window() -> TimeWindow {
    sync::months_around(now_seconds(), MONTHS_AROUND, MONTHS_AROUND + 1)
}

/// Eindeutig über alle Konten, denn die Einstellungen merken sich ausgeblendete
/// Kalender nur nach ihrer ID.
fn calendar_id(account_id: &str) -> String {
    format!("local-calendar:{account_id}")
}

fn calendar(account_id: &str) -> Calendar {
    Calendar {
        id: calendar_id(account_id),
        name: Some(texts::calendar::local_name().to_owned()),
        // Hebt sich unter „Alle Konten“ vom Standardkalender eines Microsoft-Kontos ab.
        color: Some("lightTeal".into()),
        is_default: true,
        can_edit: Some(true),
        teams_meetings: Some(false),
        ..Calendar::default()
    }
}

fn invalid(message: impl Into<String>) -> CommandError {
    CommandError::new(ErrorKind::Invalid, message)
}

impl AccountState {
    /// Ob der lokale Kalender eingeschaltet ist.
    pub(crate) fn has_local_calendar(&self) -> bool {
        self.local_calendar
            .as_ref()
            .is_some_and(|on| on.load(Ordering::Relaxed))
    }

    /// Zeitraum, in dem der Kalender vollständig ist.
    pub(crate) fn calendar_window(&self) -> TimeWindow {
        if self.has_local_calendar() {
            window()
        } else {
            sync::window_around(now_seconds())
        }
    }

    /// Schaltet den lokalen Kalender ein oder aus. Ausgeschaltet ist er nur nicht zu
    /// sehen; seine Termine sind beim Einschalten wieder da.
    pub(crate) async fn switch_local_calendar(&self, on: bool) -> CommandResult<()> {
        let Some(state) = &self.local_calendar else {
            return Err(ProviderError::Unsupported.into());
        };
        let _calendar = self.calendar_lock.lock().await;
        let mut tx = db::begin_write(&self.db).await?;
        db::set_local_calendar(&mut tx, self.id(), on).await?;
        // Auch beim Einschalten: Dann rechnet `refresh` alles neu aus.
        db::delete_calendar(&mut tx, self.id(), &calendar_id(self.id())).await?;
        tx.commit().await?;
        state.store(on, Ordering::Relaxed);
        if on {
            self.refresh().await?;
        }
        Ok(())
    }

    /// Bringt `calendar` und `event` auf den Stand von heute. Nur mit der Sperre
    /// `calendar_lock` aufrufen.
    pub(crate) async fn refresh(&self) -> CommandResult<CalendarSyncSummary> {
        let account_id = self.id();
        let calendar = calendar(account_id);
        let known = db::list_calendars(&self.db, account_id).await?;
        // Mit der Sprache ändert sich auch der Name.
        let calendars_changed = usize::from(!known.contains(&calendar));
        let window = window();
        let resource = db::events_resource(&calendar.id, window.key());
        let current = db::delta_link(&self.db, account_id, &resource).await?;
        if current.is_some() && calendars_changed == 0 {
            return Ok(CalendarSyncSummary::default());
        }

        let mut tx = db::begin_write(&self.db).await?;
        let mut events_changed = 0;
        if current.is_none() {
            db::delete_calendar(&mut tx, account_id, &calendar.id).await?;
            for event in db::local_events(&mut tx, account_id, None).await? {
                events_changed += show(&mut tx, account_id, &event, &window).await?;
            }
            db::set_delta_link(&mut tx, account_id, &resource, "").await?;
        }
        db::upsert_calendar(&mut tx, account_id, &calendar, 0).await?;
        tx.commit().await?;
        Ok(CalendarSyncSummary {
            calendars_changed,
            events_changed,
        })
    }

    /// Legt einen Termin oder eine Serie an und gibt die ID des (ersten) Termins zurück.
    pub(crate) async fn create_local_event(
        &self,
        fields: EventFields,
        recurrence: Option<Recurrence>,
    ) -> CommandResult<String> {
        check_time_zones(&fields)?;
        let event = LocalEvent {
            id: format!("local-event-{}", random_token()),
            fields,
            recurrence,
            exceptions: Default::default(),
        };
        let first = event.first_id();
        self.save(&event).await?;
        Ok(first)
    }

    /// Ändert einen Termin, ein Vorkommen oder die ganze Serie von `stored`.
    pub(crate) async fn update_local_event(
        &self,
        stored: &Event,
        scope: EditScope,
        fields: &EventFields,
        series_time: Option<&SeriesTime>,
    ) -> CommandResult<()> {
        check_time_zones(fields)?;
        self.change(stored, |event| {
            if scope == EditScope::Occurrence
                && let Some(day) = event.occurrence(stored)?
            {
                let exception = event.exceptions.entry(day).or_default();
                exception.get_or_insert_default().merge(fields);
                return Ok(());
            }
            event.fields.merge(fields);
            series_time.map_or(Ok(()), |time| event.move_series(time))
        })
        .await
    }

    /// Löscht einen Termin, ein Vorkommen oder die ganze Serie von `stored`.
    pub(crate) async fn delete_local_event(
        &self,
        stored: &Event,
        scope: EditScope,
    ) -> CommandResult<()> {
        if scope == EditScope::Occurrence && stored.series_master_id.is_some() {
            return self
                .change(stored, |event| {
                    if let Some(day) = event.occurrence(stored)? {
                        event.exceptions.insert(day, None);
                    }
                    Ok(())
                })
                .await;
        }
        let id = stored.series_master_id.as_deref().unwrap_or(&stored.id);
        let _calendar = self.calendar_lock.lock().await;
        let mut tx = db::begin_write(&self.db).await?;
        db::delete_local_event(&mut tx, self.id(), id).await?;
        hide(&mut tx, self.id(), id).await?;
        Ok(tx.commit().await?)
    }

    /// Wendet `change` auf den Termin oder die Serie hinter `stored` an.
    async fn change(
        &self,
        stored: &Event,
        change: impl FnOnce(&mut LocalEvent) -> CommandResult<()>,
    ) -> CommandResult<()> {
        let id = stored.series_master_id.as_deref().unwrap_or(&stored.id);
        let _calendar = self.calendar_lock.lock().await;
        let mut tx = db::begin_write(&self.db).await?;
        let mut event = db::local_events(&mut tx, self.id(), Some(id))
            .await?
            .pop()
            .ok_or_else(gone)?;
        change(&mut event)?;
        self.write(&mut tx, &event).await?;
        Ok(tx.commit().await?)
    }

    async fn save(&self, event: &LocalEvent) -> CommandResult<()> {
        let _calendar = self.calendar_lock.lock().await;
        let mut tx = db::begin_write(&self.db).await?;
        self.write(&mut tx, event).await?;
        Ok(tx.commit().await?)
    }

    async fn write(&self, conn: &mut SqliteConnection, event: &LocalEvent) -> CommandResult<()> {
        // Während jemand wartete, kann der Kalender ausgeschaltet worden sein.
        if !self.has_local_calendar() {
            return Err(ProviderError::Unsupported.into());
        }
        db::save_local_event(conn, self.id(), event).await?;
        hide(conn, self.id(), &event.id).await?;
        show(conn, self.id(), event, &window()).await?;
        Ok(())
    }
}

fn gone() -> CommandError {
    CommandError::new(ErrorKind::NotFound, texts::calendar::gone())
}

/// Nimmt einen Termin oder alle Vorkommen einer Serie aus `event`.
async fn hide(conn: &mut SqliteConnection, account_id: &str, id: &str) -> sqlx::Result<()> {
    db::delete_event(conn, account_id, id).await?;
    db::delete_series(conn, account_id, id).await
}

/// Legt einen Termin oder die Vorkommen einer Serie in `event` ab; gibt ihre Zahl zurück.
async fn show(
    conn: &mut SqliteConnection,
    account_id: &str,
    event: &LocalEvent,
    window: &TimeWindow,
) -> sqlx::Result<usize> {
    let from = parse_utc(&window.start).unwrap_or(i64::MIN);
    let until = parse_utc(&window.end).unwrap_or(0);
    let rows = series::events(event, &calendar_id(account_id), from, until);
    for row in &rows {
        db::upsert_event(conn, account_id, row).await?;
    }
    Ok(rows.len())
}

/// Ein Name, den die Zeitzonen des Systems nicht kennen, ergäbe falsche Zeiten.
fn check_time_zones(fields: &EventFields) -> CommandResult<()> {
    for time in [&fields.start, &fields.end].into_iter().flatten() {
        if series::time_zone(&time.time_zone).is_none() {
            let message = texts::calendar::unknown_time_zone(&time.time_zone);
            return Err(invalid(message));
        }
    }
    Ok(())
}

impl LocalEvent {
    /// Die ID, unter der ein neuer Termin in `event` steht, bei einer Serie die des ersten.
    fn first_id(&self) -> String {
        match (&self.recurrence, &self.fields.start) {
            (Some(_), Some(start)) => {
                let day = start.date_time.get(..10).unwrap_or_default();
                series::occurrence_id(&self.id, day)
            }
            _ => self.id.clone(),
        }
    }

    /// Der Tag des Vorkommens `stored`; `None`, wenn der Termin keine Serie ist.
    fn occurrence(&self, stored: &Event) -> CommandResult<Option<String>> {
        if self.recurrence.is_none() {
            return Ok(None);
        }
        let day = series::occurrence_day(&self.id, &stored.id).ok_or_else(gone)?;
        Ok(Some(day.to_owned()))
    }

    /// Verschiebt die Uhrzeit aller Vorkommen; ihre Tage bleiben, denn an ihnen
    /// hängen die einzeln geänderten.
    fn move_series(&mut self, time: &SeriesTime) -> CommandResult<()> {
        let unreadable = || invalid(texts::calendar::series_times_unreadable());
        let (Some(start), Some(end)) = (&mut self.fields.start, &mut self.fields.end) else {
            return Err(unreadable());
        };
        let before = parse_wall(&start.date_time).ok_or_else(unreadable)?;
        let after = before + time.start_delta_minutes * 60;
        if before.div_euclid(86_400) != after.div_euclid(86_400) {
            return Err(invalid(texts::calendar::series_keeps_day()));
        }
        start.date_time = format_wall(after);
        end.date_time = format_wall(after + time.duration_minutes * 60);
        end.time_zone.clone_from(&start.time_zone);
        Ok(())
    }
}
