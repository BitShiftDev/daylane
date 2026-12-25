//! Kalender: Termine, Einladungen und freie Zeiten.

use std::future::Future;

use super::ProviderError;
use crate::model::{
    Calendar, Event, EventBody, EventFields, EventResponse, Page, Recurrence, Schedule, TimeWindow,
    ZonedTime,
};

/// Zugang zu den Kalendern eines Kontos. `cursor` wie bei
/// [`MailProvider`](super::MailProvider).
pub trait CalendarProvider: Sync {
    /// Alle Kalender des Kontos, vollständig; genau einer ist der Standardkalender.
    fn calendars(&self) -> impl Future<Output = Result<Vec<Calendar>, ProviderError>> + Send;

    /// Delta-Abgleich der Termine im Standardkalender im Zeitraum `window`.
    /// Graph bietet Delta nur für den Standardkalender; `calendar_id` ist
    /// seine ID und wird den Terminen mitgegeben. Mit `cursor` gilt der
    /// Zeitraum, mit dem der Abgleich begann.
    fn events_delta(
        &self,
        calendar_id: &str,
        window: &TimeWindow,
        cursor: Option<&str>,
    ) -> impl Future<Output = Result<Page<Event>, ProviderError>> + Send;

    /// Alle Termine eines Kalenders im Zeitraum `window`, ohne Delta. Die
    /// letzte Seite endet mit `Next::Done` und leerem Cursor.
    fn calendar_view(
        &self,
        calendar_id: &str,
        window: &TimeWindow,
        cursor: Option<&str>,
    ) -> impl Future<Output = Result<Page<Event>, ProviderError>> + Send;

    /// Legt einen Termin (mit `recurrence` eine Serie) im Kalender an und gibt
    /// ihn zurück, bei Serien die Vorlage. Mit derselben `transaction_id`
    /// entsteht auch bei einem zweiten Versuch nur ein Termin.
    fn create_event(
        &self,
        calendar_id: &str,
        fields: &EventFields,
        recurrence: Option<&Recurrence>,
        transaction_id: &str,
    ) -> impl Future<Output = Result<Event, ProviderError>> + Send;

    /// Ändert die gesetzten Felder eines Termins, Vorkommens oder einer Serie
    /// und gibt den Termin danach zurück. `None`, wenn es ihn nicht mehr gibt.
    fn update_event(
        &self,
        event_id: &str,
        calendar_id: &str,
        fields: &EventFields,
    ) -> impl Future<Output = Result<Option<Event>, ProviderError>> + Send;

    /// Löscht einen Termin, ein Vorkommen oder eine Serie; der Organisator
    /// sagt damit allen ab. Fehlt der Termin schon, ist das kein Fehler.
    fn delete_event(
        &self,
        event_id: &str,
    ) -> impl Future<Output = Result<(), ProviderError>> + Send;

    /// Antwortet auf eine Einladung. `false`, wenn es den Termin nicht mehr gibt.
    fn respond_to_event(
        &self,
        event_id: &str,
        response: EventResponse,
        comment: Option<&str>,
        send_response: bool,
    ) -> impl Future<Output = Result<bool, ProviderError>> + Send;

    /// Beginn und Ende eines Termins (etwa einer Serienvorlage) als Ortszeit
    /// in `time_zone`. `None`, wenn es ihn nicht mehr gibt.
    fn event_times(
        &self,
        event_id: &str,
        time_zone: &str,
    ) -> impl Future<Output = Result<Option<(ZonedTime, ZonedTime)>, ProviderError>> + Send;

    /// Beschreibung eines Termins, Vorkommens oder einer Serienvorlage, wie sie
    /// gerade beim Anbieter steht. `None`, wenn es den Termin nicht mehr gibt.
    fn event_body(
        &self,
        event_id: &str,
    ) -> impl Future<Output = Result<Option<EventBody>, ProviderError>> + Send;

    /// Belegte Zeiten der Adressen im Zeitraum `window`, soweit die
    /// jeweilige Person sie freigibt. Reihenfolge und
    /// Vollständigkeit sind nicht zugesichert.
    fn schedules(
        &self,
        addresses: &[String],
        window: &TimeWindow,
    ) -> impl Future<Output = Result<Vec<Schedule>, ProviderError>> + Send;
}
