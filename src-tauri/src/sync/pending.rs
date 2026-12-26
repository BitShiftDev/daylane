//! Allgemeine Outbox (`pending_op`): eigene Änderungen an Terminen, Mails
//! und Kontakten erst lokal anwenden, dann mit Wiederholung an den Anbieter
//! schicken. Was nur Mails betrifft, steht in `mail_ops`, was nur Kontakte
//! betrifft, in `contact_ops`.
//!
//! - Abgearbeitet wird in der Reihenfolge der Änderungen. Ist der Anbieter
//!   nicht erreichbar oder drosselt er, warten alle übrigen auf den nächsten Lauf.
//! - Lehnt der Anbieter eine Änderung ab, bleibt sie als „abgelehnt“
//!   liegen; spätere Änderungen am selben Termin warten, bis sie erneut
//!   versucht oder verworfen ist. Ebenso warten sie hinter einer Änderung,
//!   deren nächster Versuch noch nicht fällig ist, und überholen sie nie.
//! - Neue Termine tragen lokal die ID `local:<Änderung>`. Graph bekommt die ID
//!   der Änderung als `transactionId`; ging die Antwort verloren, ergibt der
//!   nächste Versuch denselben Termin statt eines zweiten. Danach gelten
//!   spätere Änderungen dem Termin mit seiner ID beim Anbieter.
//! - Gibt es den Termin beim Anbieter nicht mehr, ist die Änderung erledigt.
//! - Vor einer neuen Beschreibung liest der Kern die alte, damit die Einwahl
//!   einer Online-Besprechung darin stehen bleibt.
//! - Serien bekommen eine neue Uhrzeit, indem Beginn und Ende der Vorlage
//!   beim Anbieter (in der Zeitzone der Oberfläche) verschoben werden.

use std::collections::{BTreeSet, HashMap, HashSet};

use super::outbox::{Retry, backoff, classify};
use super::{contact_ops, mail_ops};
use crate::civil::{format_wall, parse_wall};
use crate::db::{self, Db, LOCAL_PREFIX, NewPendingOp, PendingOp};
use crate::meeting;
use crate::model::{
    EditScope, Event, EventBody, EventFields, EventOp, EventResponse, PendingChange, Recurrence,
    SeriesTime, ZonedTime,
};
use crate::provider::{CalendarProvider, Provider, ProviderError};
use crate::texts;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct PendingReport {
    /// Vom Anbieter angenommene Änderungen.
    pub done: usize,
    /// Änderungen, die auf einen späteren Versuch warten.
    pub deferred: usize,
    /// Vom Anbieter abgelehnte Änderungen.
    pub failed: usize,
    /// Kalender mit angenommenen Änderungen; sie sollten neu abgeglichen werden.
    pub calendars: BTreeSet<String>,
    /// Änderungen an Terminen wurden angenommen, verschoben oder abgelehnt.
    pub events_changed: bool,
    /// Änderungen an Mails wurden angenommen, verschoben oder abgelehnt.
    pub mail_changed: bool,
    /// Änderungen an Kontakten wurden angenommen, verschoben oder abgelehnt.
    pub contacts_changed: bool,
    /// Neue Kontakte, die beim Anbieter angelegt wurden: (lokale ID, neue ID).
    pub created_contacts: Vec<(String, String)>,
}

impl PendingReport {
    pub fn changed(&self) -> bool {
        self.done + self.deferred + self.failed > 0
    }
}

pub(super) enum Step {
    Provider(ProviderError),
    Db(sqlx::Error),
}

impl From<ProviderError> for Step {
    fn from(e: ProviderError) -> Self {
        Step::Provider(e)
    }
}

impl From<sqlx::Error> for Step {
    fn from(e: sqlx::Error) -> Self {
        Step::Db(e)
    }
}

/// Schickt alle fälligen Änderungen an den Anbieter.
pub async fn process_pending_ops<P: Provider>(
    db: &Db,
    provider: &P,
    account_id: &str,
) -> Result<PendingReport, sqlx::Error> {
    let mut report = PendingReport::default();
    let due: HashSet<String> = db::due_pending_ops(db, account_id)
        .await?
        .into_iter()
        .map(|op| op.id)
        .collect();
    // Hinter einer Änderung, die nicht fällig ist (abgelehnt oder noch in
    // ihrer Wartezeit), warten alle späteren am selben Termin.
    let mut blocked: HashSet<String> = HashSet::new();
    // Neue Termine, die in diesem Lauf beim Anbieter angelegt wurden, und
    // Mails, die beim Verschieben eine neue ID bekamen.
    let mut created: HashMap<String, String> = HashMap::new();

    for op in db::list_pending_ops(db, account_id).await? {
        let target = created
            .get(&op.target_id)
            .cloned()
            .unwrap_or_else(|| op.target_id.clone());
        if !due.contains(&op.id) {
            blocked.insert(target);
            continue;
        }
        let is_create = op.op.kind() == "create";
        if blocked.contains(&target) || (target.starts_with(LOCAL_PREFIX) && !is_create) {
            blocked.insert(target);
            continue;
        }
        match &op.op {
            PendingChange::Event(_) => report.events_changed = true,
            PendingChange::Mail(_) => report.mail_changed = true,
            PendingChange::Contact(_) => report.contacts_changed = true,
        }
        let result = match &op.op {
            PendingChange::Event(event_op) => match provider.calendar() {
                Some(calendar) => apply(db, calendar, account_id, &op, event_op, &target).await,
                None => Err(ProviderError::Unsupported.into()),
            },
            PendingChange::Mail(_) => mail_ops::apply(db, provider, account_id, &op, &target).await,
            PendingChange::Contact(contact_op) => match provider.contacts() {
                Some(contacts) => {
                    contact_ops::apply(db, contacts, account_id, &op, contact_op, &target).await
                }
                None => Err(ProviderError::Unsupported.into()),
            },
        };
        match result {
            Ok(new_id) => {
                if let Some(new_id) = new_id {
                    if matches!(op.op, PendingChange::Contact(_)) {
                        report
                            .created_contacts
                            .push((op.target_id.clone(), new_id.clone()));
                    }
                    created.insert(op.target_id.clone(), new_id);
                }
                report.done += 1;
                if let Some(calendar) = &op.calendar_id {
                    report.calendars.insert(calendar.clone());
                }
            }
            Err(Step::Db(e)) => return Err(e),
            Err(Step::Provider(error)) => {
                let message = error.to_string();
                match classify(&error, op.attempts) {
                    Retry::Later(delay) => {
                        let delay = delay.unwrap_or_else(|| backoff(op.attempts));
                        db::retry_op_later(db, account_id, &op.id, delay.as_secs(), &message)
                            .await?;
                        report.deferred += 1;
                        // Offline oder gedrosselt: die übrigen hätten dasselbe Problem.
                        return Ok(report);
                    }
                    Retry::Never => {
                        db::fail_op(db, account_id, &op.id, &message).await?;
                        blocked.insert(target);
                        report.failed += 1;
                    }
                }
            }
        }
    }
    Ok(report)
}

/// Schickt eine Änderung an einem Termin an den Anbieter und übernimmt das
/// Ergebnis. Gibt bei neuen Terminen deren ID beim Anbieter zurück.
async fn apply<P: CalendarProvider>(
    db: &Db,
    provider: &P,
    account_id: &str,
    op: &PendingOp,
    event_op: &EventOp,
    target: &str,
) -> Result<Option<String>, Step> {
    match event_op {
        EventOp::Create { .. } => create(db, provider, account_id, op).await.map(Some),
        EventOp::Update {
            fields,
            series_time,
        } => {
            let mut fields = fields.clone();
            if let Some(series_time) = series_time {
                match series_times(provider, target, series_time).await? {
                    Some((start, end)) => {
                        fields.start = Some(start);
                        fields.end = Some(end);
                    }
                    None => return finish(db, account_id, op, None).await.map(|_| None),
                }
            }
            if let Some(new) = &fields.body_html {
                // Die Einwahl einer Online-Besprechung steht im Text; ohne sie
                // wäre der Termin keine mehr (siehe `meeting`).
                match provider.event_body(target).await? {
                    Some(EventBody {
                        is_online_meeting: true,
                        body: Some(current),
                    }) => fields.body_html = Some(meeting::keep_block(new, &current.content)),
                    Some(_) => {}
                    None => return finish(db, account_id, op, None).await.map(|_| None),
                }
            }
            let calendar_id = op.calendar_id.as_deref().unwrap_or_default();
            let updated = provider.update_event(target, calendar_id, &fields).await?;
            // Die Vorlage einer Serie wird nicht gespeichert; ihre Vorkommen
            // bringt der nächste Abgleich.
            let updated = updated.filter(|e| e.event_type.as_deref() != Some("seriesMaster"));
            finish(db, account_id, op, updated).await.map(|_| None)
        }
        EventOp::Delete => {
            provider.delete_event(target).await?;
            finish(db, account_id, op, None).await.map(|_| None)
        }
        EventOp::Respond {
            response,
            comment,
            send_response,
        } => {
            // `false`: Den Termin gibt es nicht mehr, nichts zu beantworten.
            provider
                .respond_to_event(target, *response, comment.as_deref(), *send_response)
                .await?;
            finish(db, account_id, op, None).await.map(|_| None)
        }
    }
}

/// Entfernt die erledigte Änderung und speichert den Termin, wie der Anbieter
/// ihn danach meldet, sofern keine weitere Änderung an ihm aussteht.
async fn finish(
    db: &Db,
    account_id: &str,
    op: &PendingOp,
    event: Option<Event>,
) -> Result<(), Step> {
    let mut tx = db::begin_write(db).await?;
    db::delete_op(&mut tx, account_id, &op.id).await?;
    if let Some(event) = event
        && !db::event_has_pending_op(
            &mut tx,
            account_id,
            &event.id,
            event.series_master_id.as_deref(),
        )
        .await?
    {
        db::upsert_event(&mut tx, account_id, &event).await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Legt einen neuen Termin beim Anbieter an und ersetzt die lokale Kopie.
async fn create<P: CalendarProvider>(
    db: &Db,
    provider: &P,
    account_id: &str,
    op: &PendingOp,
) -> Result<String, Step> {
    if !op.started {
        db::mark_op_started(db, account_id, &op.id).await?;
    }
    // Bis zum Markieren durften Änderungen den Inhalt noch ersetzen.
    let current = db::get_pending_op(db, account_id, &op.id)
        .await?
        .map(|o| o.op)
        .unwrap_or_else(|| op.op.clone());
    let PendingChange::Event(EventOp::Create {
        calendar_id,
        fields,
        recurrence,
    }) = current
    else {
        return Err(Step::Provider(ProviderError::InvalidResponse(
            texts::provider::create_without_content().into(),
        )));
    };
    let created = provider
        .create_event(&calendar_id, &fields, recurrence.as_ref(), &op.id)
        .await?;

    let local_id = db::local_event_id(&op.id);
    let mut tx = db::begin_write(db).await?;
    db::delete_op(&mut tx, account_id, &op.id).await?;
    db::delete_event(&mut tx, account_id, &local_id).await?;
    db::retarget_ops(&mut tx, account_id, &op.target_id, &created.id).await?;
    let has_more = db::event_has_pending_op(&mut tx, account_id, &created.id, None).await?;
    if created.event_type.as_deref() != Some("seriesMaster") && created.start.is_some() && !has_more
    {
        db::upsert_event(&mut tx, account_id, &created).await?;
    }
    tx.commit().await?;
    Ok(created.id)
}

/// Neue Zeiten der Serienvorlage `master_id`: Beginn verschoben, neue Dauer.
/// `None`, wenn es die Serie nicht mehr gibt.
async fn series_times<P: CalendarProvider>(
    provider: &P,
    master_id: &str,
    change: &SeriesTime,
) -> Result<Option<(ZonedTime, ZonedTime)>, Step> {
    let Some((start, _)) = provider.event_times(master_id, &change.time_zone).await? else {
        return Ok(None);
    };
    let Some(seconds) = parse_wall(&start.date_time) else {
        return Err(Step::Provider(ProviderError::InvalidResponse(
            texts::provider::series_start_unreadable(&start.date_time),
        )));
    };
    let new_start = seconds + change.start_delta_minutes * 60;
    let zone = if start.time_zone.is_empty() {
        change.time_zone.clone()
    } else {
        start.time_zone
    };
    Ok(Some((
        ZonedTime {
            date_time: format_wall(new_start),
            time_zone: zone.clone(),
        },
        ZonedTime {
            date_time: format_wall(new_start + change.duration_minutes * 60),
            time_zone: zone,
        },
    )))
}

// ---------- Lokal anwenden und einreihen ----------

/// Ein neuer Termin: lokal unter `local:<op_id>` sofort sichtbar, beim
/// Anbieter angelegt mit dem nächsten Lauf. `local` ist die lokale Kopie
/// mit Zeiten in UTC.
pub async fn queue_create(
    db: &Db,
    account_id: &str,
    op_id: &str,
    calendar_id: &str,
    fields: EventFields,
    recurrence: Option<Recurrence>,
    local: Event,
) -> sqlx::Result<()> {
    let target = db::local_event_id(op_id);
    let label = fields.subject.clone().unwrap_or_default();
    let op = EventOp::Create {
        calendar_id: calendar_id.to_owned(),
        fields,
        recurrence,
    };
    let mut tx = db::begin_write(db).await?;
    db::upsert_event(
        &mut tx,
        account_id,
        &Event {
            id: target.clone(),
            calendar_id: calendar_id.to_owned(),
            ..local
        },
    )
    .await?;
    db::insert_pending_op(
        &mut tx,
        account_id,
        &NewPendingOp {
            id: op_id,
            target_id: &target,
            calendar_id: Some(calendar_id),
            label: &label,
            op: &PendingChange::Event(op),
        },
    )
    .await?;
    tx.commit().await
}

/// Lokale Wirkung einer Änderung: die neuen Werte (Zeiten in UTC) und bei
/// Serien die Verschiebung (Minuten, Dauer) aller Vorkommen.
#[derive(Debug)]
pub struct LocalChange {
    pub change: Event,
    pub shift: Option<(i64, i64)>,
}

/// Ändert einen Termin, ein Vorkommen oder (mit `EditScope::Series`) die
/// ganze Serie von `event`. Ein neuer Termin, der noch nicht unterwegs ist,
/// wird gleich mit den neuen Werten angelegt.
#[allow(clippy::too_many_arguments)]
pub async fn queue_update(
    db: &Db,
    account_id: &str,
    op_id: &str,
    event: &Event,
    scope: EditScope,
    fields: EventFields,
    series_time: Option<SeriesTime>,
    local: LocalChange,
) -> sqlx::Result<()> {
    let label = fields
        .subject
        .clone()
        .or_else(|| event.subject.clone())
        .unwrap_or_default();
    let mut tx = db::begin_write(db).await?;
    let target = match (scope, &event.series_master_id) {
        (EditScope::Series, Some(master)) => {
            db::update_series_local(&mut tx, account_id, master, &local.change, local.shift)
                .await?;
            master.clone()
        }
        _ => {
            let change = Event {
                id: event.id.clone(),
                calendar_id: event.calendar_id.clone(),
                // Ein geändertes Vorkommen wird beim Anbieter zur Ausnahme.
                event_type: (event.event_type.as_deref() == Some("occurrence"))
                    .then(|| "exception".to_owned()),
                ..local.change
            };
            db::upsert_event(&mut tx, account_id, &change).await?;
            event.id.clone()
        }
    };

    if target.starts_with(LOCAL_PREFIX)
        && let Some(create) = db::create_op_for_target(&mut tx, account_id, &target).await?
        && let PendingChange::Event(EventOp::Create {
            calendar_id,
            fields: mut created,
            recurrence,
        }) = create.op
    {
        created.merge(&fields);
        let merged = EventOp::Create {
            calendar_id,
            fields: created,
            recurrence,
        };
        if db::merge_into_unstarted_create(
            &mut tx,
            account_id,
            &target,
            &PendingChange::Event(merged),
            &label,
        )
        .await?
        {
            return tx.commit().await;
        }
    }

    let op = EventOp::Update {
        fields,
        series_time,
    };
    db::insert_pending_op(
        &mut tx,
        account_id,
        &NewPendingOp {
            id: op_id,
            target_id: &target,
            calendar_id: Some(&event.calendar_id),
            label: &label,
            op: &PendingChange::Event(op),
        },
    )
    .await?;
    tx.commit().await
}

/// Löscht einen Termin, ein Vorkommen oder die ganze Serie. Einen neuen
/// Termin, den der Anbieter noch nicht kennt, gibt es danach einfach nicht.
pub async fn queue_delete(
    db: &Db,
    account_id: &str,
    op_id: &str,
    event: &Event,
    scope: EditScope,
) -> sqlx::Result<()> {
    let mut tx = db::begin_write(db).await?;
    let target = match (scope, &event.series_master_id) {
        (EditScope::Series, Some(master)) => {
            db::delete_series(&mut tx, account_id, master).await?;
            master.clone()
        }
        _ => {
            db::delete_event(&mut tx, account_id, &event.id).await?;
            event.id.clone()
        }
    };
    if target.starts_with(LOCAL_PREFIX)
        && db::drop_unstarted_target(&mut tx, account_id, &target).await?
    {
        return tx.commit().await;
    }
    db::insert_pending_op(
        &mut tx,
        account_id,
        &NewPendingOp {
            id: op_id,
            target_id: &target,
            calendar_id: Some(&event.calendar_id),
            label: event.subject.as_deref().unwrap_or_default(),
            op: &PendingChange::Event(EventOp::Delete),
        },
    )
    .await?;
    tx.commit().await
}

/// Antwortet auf eine Einladung, für ein Vorkommen oder die ganze Serie.
#[allow(clippy::too_many_arguments)]
pub async fn queue_respond(
    db: &Db,
    account_id: &str,
    op_id: &str,
    event: &Event,
    scope: EditScope,
    response: EventResponse,
    comment: Option<String>,
    send_response: bool,
) -> sqlx::Result<()> {
    let change = Event {
        id: event.id.clone(),
        calendar_id: event.calendar_id.clone(),
        response_status: Some(response.status().to_owned()),
        ..Event::default()
    };
    let mut tx = db::begin_write(db).await?;
    let target = match (scope, &event.series_master_id) {
        (EditScope::Series, Some(master)) => {
            db::update_series_local(&mut tx, account_id, master, &change, None).await?;
            master.clone()
        }
        _ => {
            db::upsert_event(&mut tx, account_id, &change).await?;
            event.id.clone()
        }
    };
    db::insert_pending_op(
        &mut tx,
        account_id,
        &NewPendingOp {
            id: op_id,
            target_id: &target,
            calendar_id: Some(&event.calendar_id),
            label: event.subject.as_deref().unwrap_or_default(),
            op: &PendingChange::Event(EventOp::Respond {
                response,
                comment,
                send_response,
            }),
        },
    )
    .await?;
    tx.commit().await
}

/// Verwirft eine wartende oder abgelehnte Änderung an einem Termin. Ein neuer Termin
/// verschwindet samt allen Änderungen an ihm. Gibt den Kalender zurück, der
/// neu abgeglichen werden muss, damit lokal wieder der Stand des Anbieters gilt.
pub async fn discard_op(db: &Db, account_id: &str, op_id: &str) -> sqlx::Result<Option<String>> {
    let Some(op) = db::get_pending_op(db, account_id, op_id).await? else {
        return Ok(None);
    };
    // Mail-Aktionen verwirft `mail_ops::discard`.
    if !matches!(op.op, PendingChange::Event(_)) {
        return Ok(None);
    }
    let mut tx = db::begin_write(db).await?;
    if matches!(op.op, PendingChange::Event(EventOp::Create { .. })) {
        db::delete_event(&mut tx, account_id, &op.target_id).await?;
        db::delete_ops_for_target(&mut tx, account_id, &op.target_id).await?;
    } else {
        db::delete_op(&mut tx, account_id, &op.id).await?;
    }
    tx.commit().await?;
    Ok(op.calendar_id)
}
