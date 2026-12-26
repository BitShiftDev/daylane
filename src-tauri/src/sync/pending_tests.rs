//! Allgemeine Outbox für Termine gegen den nachgebauten Kalender des
//! `ScriptedProvider`: Anlegen, Ändern, Löschen, Antworten, Serien,
//! verlorene Antworten, Ablehnung und Abgleich während einer Änderung.

use std::sync::atomic::Ordering;

use super::*;
use crate::db::PendingStatus;
use crate::graph::scripted::{Fault, RemoteEvent, ScriptedProvider, Step, TEAMS_BLOCK};
use crate::model::{
    Attendee, Calendar, EditScope, Event, EventFields, EventResponse, Recurrence, RecurrenceKind,
    SeriesTime, TimeWindow, ZonedTime,
};
use crate::sync::pending::{
    LocalChange, discard_op, queue_create, queue_delete, queue_respond, queue_update,
};

const ACCOUNT: &str = "acc-1";
const CAL: &str = "cal-default";

const EVENTS_INITIAL_1: &str = include_str!("../../fixtures/graph/events_initial_1.json");
const EVENTS_INITIAL_2: &str = include_str!("../../fixtures/graph/events_initial_2.json");
const EVENTS_DST: &str = include_str!("../../fixtures/graph/events_dst_series.json");
const EVENTS_DST_DELTA: &str = include_str!("../../fixtures/graph/events_dst_series_delta.json");

async fn setup() -> Db {
    let db = db::open_in_memory().await;
    db::upsert_account(&db, ACCOUNT, "alex.neumann@example.org", None)
        .await
        .unwrap();
    db
}

fn utc(date_time: &str) -> ZonedTime {
    ZonedTime {
        date_time: date_time.into(),
        time_zone: "UTC".into(),
    }
}

fn fields(subject: &str) -> EventFields {
    EventFields {
        subject: Some(subject.into()),
        start: Some(utc("2026-12-15T10:00:00")),
        end: Some(utc("2026-12-15T11:00:00")),
        is_all_day: Some(false),
        ..EventFields::default()
    }
}

fn local(subject: &str) -> Event {
    Event {
        subject: Some(subject.into()),
        start: Some("2026-12-15T10:00:00Z".into()),
        end: Some("2026-12-15T11:00:00Z".into()),
        is_all_day: Some(false),
        is_organizer: Some(true),
        response_status: Some("organizer".into()),
        event_type: Some("singleInstance".into()),
        ..Event::default()
    }
}

fn subject_change(subject: &str) -> (EventFields, LocalChange) {
    (
        EventFields {
            subject: Some(subject.into()),
            ..EventFields::default()
        },
        LocalChange {
            change: Event {
                subject: Some(subject.into()),
                ..Event::default()
            },
            shift: None,
        },
    )
}

async fn stored(db: &Db, id: &str) -> Option<Event> {
    db::get_event(db, ACCOUNT, id).await.unwrap()
}

async fn all_events(db: &Db) -> Vec<Event> {
    db::events_between(db, ACCOUNT, "2000-01-01T00:00:00Z", "2100-01-01T00:00:00Z")
        .await
        .unwrap()
}

async fn ops(db: &Db) -> Vec<db::PendingOp> {
    db::list_pending_ops(db, ACCOUNT).await.unwrap()
}

async fn create(db: &Db, op_id: &str, subject: &str) {
    queue_create(
        db,
        ACCOUNT,
        op_id,
        CAL,
        fields(subject),
        None,
        local(subject),
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn new_event_is_local_first_then_created_once() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    create(&db, "op-1", "Zahnarzt").await;

    let local = stored(&db, "local:op-1").await.unwrap();
    assert_eq!(local.subject.as_deref(), Some("Zahnarzt"));
    assert_eq!(local.calendar_id, CAL);

    let report = process_pending_ops(&db, &provider, ACCOUNT).await.unwrap();
    assert_eq!(report.done, 1);
    assert!(report.calendars.contains(CAL));
    assert!(ops(&db).await.is_empty());
    assert!(stored(&db, "local:op-1").await.is_none());
    let created = stored(&db, "evt-new-1").await.unwrap();
    assert_eq!(created.subject.as_deref(), Some("Zahnarzt"));
    assert_eq!(created.start.as_deref(), Some("2026-12-15T10:00:00Z"));
    let remote = provider.remote_event("evt-new-1").unwrap();
    assert_eq!(remote.transaction_id.as_deref(), Some("op-1"));
}

#[tokio::test]
async fn lost_response_on_create_does_not_duplicate() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    provider.fault("create_event", Fault::LoseResponse);
    create(&db, "op-1", "Zahnarzt").await;

    let report = process_pending_ops(&db, &provider, ACCOUNT).await.unwrap();
    assert_eq!(report.deferred, 1);
    assert!(stored(&db, "local:op-1").await.is_some());
    let op = &ops(&db).await[0];
    assert!(op.started);
    assert_eq!(op.attempts, 1);

    db::requeue_op(&db, ACCOUNT, "op-1").await.unwrap();
    process_pending_ops(&db, &provider, ACCOUNT).await.unwrap();
    assert_eq!(provider.remote_events.lock().unwrap().len(), 1);
    assert_eq!(provider.count("create_event"), 2);
    assert!(stored(&db, "evt-new-1").await.is_some());
}

#[tokio::test]
async fn change_before_sending_is_merged_into_create() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    create(&db, "op-1", "Zahnarzt").await;
    let event = stored(&db, "local:op-1").await.unwrap();
    let (change, local) = subject_change("Zahnarzt Dr. Weber");
    queue_update(
        &db,
        ACCOUNT,
        "op-2",
        &event,
        EditScope::Occurrence,
        change,
        None,
        local,
    )
    .await
    .unwrap();

    assert_eq!(ops(&db).await.len(), 1);
    assert_eq!(
        stored(&db, "local:op-1").await.unwrap().subject.as_deref(),
        Some("Zahnarzt Dr. Weber")
    );
    process_pending_ops(&db, &provider, ACCOUNT).await.unwrap();
    let remote = provider.remote_event("evt-new-1").unwrap();
    assert_eq!(remote.fields.subject.as_deref(), Some("Zahnarzt Dr. Weber"));
    assert_eq!(provider.count("update_event"), 0);
}

#[tokio::test]
async fn change_after_sending_follows_the_created_event() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    provider.fault("create_event", Fault::LoseResponse);
    create(&db, "op-1", "Zahnarzt").await;
    process_pending_ops(&db, &provider, ACCOUNT).await.unwrap();

    // Das Anlegen ist unterwegs; die Änderung folgt als eigene.
    let event = stored(&db, "local:op-1").await.unwrap();
    let (change, local) = subject_change("Verschoben");
    queue_update(
        &db,
        ACCOUNT,
        "op-2",
        &event,
        EditScope::Occurrence,
        change,
        None,
        local,
    )
    .await
    .unwrap();
    assert_eq!(ops(&db).await.len(), 2);

    db::requeue_op(&db, ACCOUNT, "op-1").await.unwrap();
    let report = process_pending_ops(&db, &provider, ACCOUNT).await.unwrap();
    assert_eq!(report.done, 2);
    assert!(ops(&db).await.is_empty());
    let remote = provider.remote_event("evt-new-1").unwrap();
    assert_eq!(remote.fields.subject.as_deref(), Some("Verschoben"));
    assert_eq!(
        stored(&db, "evt-new-1").await.unwrap().subject.as_deref(),
        Some("Verschoben")
    );
}

#[tokio::test]
async fn deleting_an_unsent_event_needs_no_provider() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    create(&db, "op-1", "Zahnarzt").await;
    let event = stored(&db, "local:op-1").await.unwrap();
    queue_delete(&db, ACCOUNT, "op-2", &event, EditScope::Occurrence)
        .await
        .unwrap();

    assert!(ops(&db).await.is_empty());
    assert!(all_events(&db).await.is_empty());
    let report = process_pending_ops(&db, &provider, ACCOUNT).await.unwrap();
    assert!(!report.changed());
    assert!(provider.calls.lock().unwrap().is_empty());
}

/// Ein Termin, den es lokal und beim Anbieter gibt.
async fn existing(db: &Db, provider: &ScriptedProvider, id: &str, subject: &str) -> Event {
    let mut conn = db.acquire().await.unwrap();
    let event = Event {
        id: id.into(),
        calendar_id: CAL.into(),
        ..local(subject)
    };
    db::upsert_event(&mut conn, ACCOUNT, &event).await.unwrap();
    provider.put_event(
        id,
        RemoteEvent {
            calendar_id: CAL.into(),
            fields: fields(subject),
            ..RemoteEvent::default()
        },
    );
    event
}

#[tokio::test]
async fn offline_changes_wait_in_order() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    let a = existing(&db, &provider, "evt-a", "A").await;
    let b = existing(&db, &provider, "evt-b", "B").await;
    let (change, local) = subject_change("A2");
    queue_update(
        &db,
        ACCOUNT,
        "op-1",
        &a,
        EditScope::Occurrence,
        change,
        None,
        local,
    )
    .await
    .unwrap();
    queue_delete(&db, ACCOUNT, "op-2", &b, EditScope::Occurrence)
        .await
        .unwrap();
    provider.fault(
        "update_event",
        Fault::Fail(ProviderError::Network("offline".into())),
    );

    let report = process_pending_ops(&db, &provider, ACCOUNT).await.unwrap();
    assert_eq!((report.done, report.deferred), (0, 1));
    // Das Löschen wurde gar nicht erst versucht.
    assert_eq!(provider.count("delete_event"), 0);
    assert!(stored(&db, "evt-b").await.is_none());
    assert_eq!(
        stored(&db, "evt-a").await.unwrap().subject.as_deref(),
        Some("A2")
    );

    db::requeue_op(&db, ACCOUNT, "op-1").await.unwrap();
    let report = process_pending_ops(&db, &provider, ACCOUNT).await.unwrap();
    assert_eq!(report.done, 2);
    assert!(provider.remote_event("evt-b").is_none());
    assert_eq!(
        provider
            .remote_event("evt-a")
            .unwrap()
            .fields
            .subject
            .as_deref(),
        Some("A2")
    );
}

#[tokio::test]
async fn later_change_does_not_overtake_one_still_waiting() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    let a = existing(&db, &provider, "evt-a", "A").await;
    let b = existing(&db, &provider, "evt-b", "B").await;
    let (change, local) = subject_change("A2");
    queue_update(
        &db,
        ACCOUNT,
        "op-1",
        &a,
        EditScope::Occurrence,
        change,
        None,
        local,
    )
    .await
    .unwrap();
    provider.fault(
        "update_event",
        Fault::Fail(ProviderError::Network("offline".into())),
    );
    let report = process_pending_ops(&db, &provider, ACCOUNT).await.unwrap();
    assert_eq!(report.deferred, 1);

    // Während op-1 seine Wartezeit abwartet, kommen weitere Änderungen dazu.
    let a = stored(&db, "evt-a").await.unwrap();
    let (change, local) = subject_change("A3");
    queue_update(
        &db,
        ACCOUNT,
        "op-2",
        &a,
        EditScope::Occurrence,
        change,
        None,
        local,
    )
    .await
    .unwrap();
    queue_delete(&db, ACCOUNT, "op-3", &b, EditScope::Occurrence)
        .await
        .unwrap();

    // Das Netz ist wieder da, die Wartezeit von op-1 aber noch nicht um:
    // A bleibt unberührt, B ist davon unabhängig.
    let report = process_pending_ops(&db, &provider, ACCOUNT).await.unwrap();
    assert_eq!(report.done, 1);
    assert_eq!(provider.count("update_event"), 1);
    assert!(provider.remote_event("evt-b").is_none());
    let left: Vec<_> = ops(&db).await.into_iter().map(|o| o.id).collect();
    assert_eq!(left, ["op-1", "op-2"]);

    // Ist op-1 fällig, gehen beide in ihrer Reihenfolge; es gilt die letzte.
    db::requeue_op(&db, ACCOUNT, "op-1").await.unwrap();
    let report = process_pending_ops(&db, &provider, ACCOUNT).await.unwrap();
    assert_eq!(report.done, 2);
    assert_eq!(
        provider
            .remote_event("evt-a")
            .unwrap()
            .fields
            .subject
            .as_deref(),
        Some("A3")
    );
}

#[tokio::test]
async fn a_change_declined_without_a_reason_fails_after_some_tries() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    let a = existing(&db, &provider, "evt-a", "A").await;
    queue_delete(&db, ACCOUNT, "op-1", &a, EditScope::Occurrence)
        .await
        .unwrap();
    for left in (0..5).rev() {
        provider.fault(
            "delete_event",
            Fault::Fail(ProviderError::Declined("Nein".into())),
        );
        let report = process_pending_ops(&db, &provider, ACCOUNT).await.unwrap();
        let expected = if left > 0 { (1, 0) } else { (0, 1) };
        assert_eq!((report.deferred, report.failed), expected, "noch {left}");
        if left > 0 {
            db::requeue_op(&db, ACCOUNT, "op-1").await.unwrap();
        }
    }
}

#[tokio::test]
async fn rejected_change_blocks_only_its_event() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    let a = existing(&db, &provider, "evt-a", "A").await;
    let b = existing(&db, &provider, "evt-b", "B").await;
    provider.fault(
        "update_event",
        Fault::Fail(ProviderError::Rejected("Ungültig".into())),
    );
    let (change, local) = subject_change("A2");
    queue_update(
        &db,
        ACCOUNT,
        "op-1",
        &a,
        EditScope::Occurrence,
        change,
        None,
        local,
    )
    .await
    .unwrap();
    queue_delete(&db, ACCOUNT, "op-2", &a, EditScope::Occurrence)
        .await
        .unwrap();
    let (change, local) = subject_change("B2");
    queue_update(
        &db,
        ACCOUNT,
        "op-3",
        &b,
        EditScope::Occurrence,
        change,
        None,
        local,
    )
    .await
    .unwrap();

    let report = process_pending_ops(&db, &provider, ACCOUNT).await.unwrap();
    assert_eq!((report.done, report.failed), (1, 1));
    let left = ops(&db).await;
    assert_eq!(left.len(), 2);
    assert_eq!(left[0].status, PendingStatus::Failed);
    assert!(left[0].last_error.as_deref().unwrap().contains("Ungültig"));
    // Das Löschen von A wartet hinter der Ablehnung, auch im nächsten Lauf.
    process_pending_ops(&db, &provider, ACCOUNT).await.unwrap();
    assert!(provider.remote_event("evt-a").is_some());

    // Verwerfen gibt den Weg frei und nennt den Kalender für den Neuabgleich.
    assert_eq!(
        discard_op(&db, ACCOUNT, "op-1").await.unwrap().as_deref(),
        Some(CAL)
    );
    process_pending_ops(&db, &provider, ACCOUNT).await.unwrap();
    assert!(provider.remote_event("evt-a").is_none());
}

#[tokio::test]
async fn without_a_calendar_an_event_is_rejected_and_nothing_is_sent() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    provider.mail_only.store(true, Ordering::Relaxed);
    create(&db, "op-1", "Zahnarzt").await;

    let report = process_pending_ops(&db, &provider, ACCOUNT).await.unwrap();

    assert_eq!((report.done, report.failed), (0, 1));
    assert_eq!(ops(&db).await[0].status, PendingStatus::Failed);
    assert!(provider.remote_events.lock().unwrap().is_empty());
}

#[tokio::test]
async fn vanished_event_ends_the_change() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    let a = existing(&db, &provider, "evt-a", "A").await;
    provider.remote_events.lock().unwrap().clear();
    let (change, local) = subject_change("A2");
    queue_update(
        &db,
        ACCOUNT,
        "op-1",
        &a,
        EditScope::Occurrence,
        change,
        None,
        local,
    )
    .await
    .unwrap();
    queue_respond(
        &db,
        ACCOUNT,
        "op-2",
        &a,
        EditScope::Occurrence,
        EventResponse::Accept,
        None,
        true,
    )
    .await
    .unwrap();
    let report = process_pending_ops(&db, &provider, ACCOUNT).await.unwrap();
    assert_eq!(report.done, 2);
    assert!(ops(&db).await.is_empty());
}

#[tokio::test]
async fn responds_to_invitation_with_comment() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    let invite = existing(&db, &provider, "evt-a", "Einladung").await;
    queue_respond(
        &db,
        ACCOUNT,
        "op-1",
        &invite,
        EditScope::Occurrence,
        EventResponse::TentativelyAccept,
        Some("Komme etwas später".into()),
        true,
    )
    .await
    .unwrap();
    assert_eq!(
        stored(&db, "evt-a")
            .await
            .unwrap()
            .response_status
            .as_deref(),
        Some("tentativelyAccepted")
    );
    process_pending_ops(&db, &provider, ACCOUNT).await.unwrap();
    let remote = provider.remote_event("evt-a").unwrap();
    assert_eq!(
        remote.responses,
        [(
            EventResponse::TentativelyAccept,
            Some("Komme etwas später".into()),
            true
        )]
    );
}

#[tokio::test]
async fn sync_does_not_overwrite_pending_change() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    let calendar = Calendar {
        id: CAL.into(),
        is_default: true,
        ..Calendar::default()
    };
    let window = TimeWindow {
        start: "2026-09-01T00:00:00Z".into(),
        end: "2028-01-01T00:00:00Z".into(),
    };
    provider
        .events(
            CAL,
            [Step::Page(EVENTS_INITIAL_1), Step::Page(EVENTS_INITIAL_2)],
        )
        .events(
            CAL,
            [Step::Page(EVENTS_INITIAL_1), Step::Page(EVENTS_INITIAL_2)],
        );
    sync_events(&db, &provider, ACCOUNT, &calendar, &window)
        .await
        .unwrap();
    create(&db, "op-0", "Neu und lokal").await;
    let meeting = stored(&db, "evt-meeting").await.unwrap();
    queue_respond(
        &db,
        ACCOUNT,
        "op-1",
        &meeting,
        EditScope::Occurrence,
        EventResponse::Accept,
        None,
        true,
    )
    .await
    .unwrap();

    // Neuabgleich: liefert die Einladung noch unbeantwortet und kennt den neuen Termin nicht.
    db::clear_event_sync_states_except(&db, ACCOUNT, CAL, "")
        .await
        .unwrap();
    let report = sync_events(&db, &provider, ACCOUNT, &calendar, &window)
        .await
        .unwrap();
    assert!(report.full);
    assert_eq!(
        stored(&db, "evt-meeting")
            .await
            .unwrap()
            .response_status
            .as_deref(),
        Some("accepted")
    );
    assert!(stored(&db, "local:op-0").await.is_some());
}

#[tokio::test]
async fn new_series_is_created_with_recurrence_and_without_local_master() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    let recurrence = Recurrence {
        kind: RecurrenceKind::Weekly,
        interval: 1,
        weekdays: Vec::new(),
        until: Some("2027-06-30".into()),
        count: None,
    };
    queue_create(
        &db,
        ACCOUNT,
        "op-1",
        CAL,
        fields("Jour fixe"),
        Some(recurrence.clone()),
        local("Jour fixe"),
    )
    .await
    .unwrap();
    let report = process_pending_ops(&db, &provider, ACCOUNT).await.unwrap();
    assert_eq!(report.done, 1);
    assert_eq!(
        provider.remote_event("evt-new-1").unwrap().recurrence,
        Some(recurrence)
    );
    // Die Vorlage wird nicht gespeichert; die Vorkommen bringt der Abgleich.
    assert!(all_events(&db).await.is_empty());
}

// ---------- Serien, Sommerzeit und fremde Zeitzonen ----------

/// Wöchentliche Serie „Jour fixe“ montags 9:00 Uhr Berliner Zeit über die
/// Umstellung auf Sommerzeit (29.3.2027): im Winter 08:00Z, im Sommer 07:00Z.
/// Dazu eine verschobene Ausnahme und ein Termin aus New York.
async fn dst_series(db: &Db) -> ScriptedProvider {
    let provider = ScriptedProvider::default();
    provider.events(CAL, [Step::Page(EVENTS_DST), Step::Page(EVENTS_DST_DELTA)]);
    let calendar = Calendar {
        id: CAL.into(),
        is_default: true,
        ..Calendar::default()
    };
    let window = TimeWindow {
        start: "2027-01-01T00:00:00Z".into(),
        end: "2028-02-01T00:00:00Z".into(),
    };
    sync_events(db, &provider, ACCOUNT, &calendar, &window)
        .await
        .unwrap();
    provider.put_event(
        "series-jour-fixe",
        RemoteEvent {
            calendar_id: CAL.into(),
            fields: EventFields {
                subject: Some("Jour fixe".into()),
                start: Some(ZonedTime {
                    date_time: "2027-03-15T09:00:00".into(),
                    time_zone: "Europe/Berlin".into(),
                }),
                end: Some(ZonedTime {
                    date_time: "2027-03-15T09:30:00".into(),
                    time_zone: "Europe/Berlin".into(),
                }),
                ..EventFields::default()
            },
            recurrence: Some(Recurrence {
                kind: RecurrenceKind::Weekly,
                interval: 1,
                weekdays: Vec::new(),
                until: None,
                count: None,
            }),
            ..RemoteEvent::default()
        },
    );
    provider
}

#[tokio::test]
async fn series_across_daylight_saving_keeps_utc_times_from_provider() {
    let db = setup().await;
    dst_series(&db).await;
    let times: Vec<(String, String, Option<String>)> = all_events(&db)
        .await
        .into_iter()
        .filter(|e| e.series_master_id.as_deref() == Some("series-jour-fixe"))
        .map(|e| (e.id, e.start.unwrap(), e.event_type))
        .collect();
    assert_eq!(
        times,
        [
            (
                "occ-0315".into(),
                "2027-03-15T08:00:00Z".into(),
                Some("occurrence".into())
            ),
            (
                "occ-0322".into(),
                "2027-03-22T08:00:00Z".into(),
                Some("occurrence".into())
            ),
            // Nach der Umstellung: dieselbe Ortszeit, eine Stunde früher in UTC.
            (
                "occ-0405".into(),
                "2027-04-05T07:00:00Z".into(),
                Some("occurrence".into())
            ),
            // Ausnahme: an diesem Montag erst um 11 Uhr Ortszeit.
            (
                "occ-0412".into(),
                "2027-04-12T09:00:00Z".into(),
                Some("exception".into())
            ),
        ]
    );
    // Das Vorkommen am 29.3. wurde abgesagt (im Delta entfernt).
    assert!(stored(&db, "occ-0329").await.is_none());
    // Ein Termin, der in New York angelegt wurde, kommt ebenfalls in UTC.
    let call = stored(&db, "evt-new-york").await.unwrap();
    assert_eq!(call.start.as_deref(), Some("2027-03-10T14:00:00Z"));
    let in_march = db::events_between(&db, ACCOUNT, "2027-03-10T00:00:00Z", "2027-03-11T00:00:00Z")
        .await
        .unwrap();
    assert_eq!(in_march.len(), 1);
}

#[tokio::test]
async fn whole_series_gets_new_time_in_its_zone() {
    let db = setup().await;
    let provider = dst_series(&db).await;
    let occurrence = stored(&db, "occ-0405").await.unwrap();
    let change = EventFields {
        subject: Some("Jour fixe (neu)".into()),
        ..EventFields::default()
    };
    let series_time = SeriesTime {
        start_delta_minutes: 60,
        duration_minutes: 45,
        time_zone: "Europe/Berlin".into(),
    };
    queue_update(
        &db,
        ACCOUNT,
        "op-1",
        &occurrence,
        EditScope::Series,
        change,
        Some(series_time),
        LocalChange {
            change: Event {
                subject: Some("Jour fixe (neu)".into()),
                ..Event::default()
            },
            shift: Some((60, 45)),
        },
    )
    .await
    .unwrap();

    // Lokal sofort: alle Vorkommen eine Stunde später, 45 Minuten lang.
    let winter = stored(&db, "occ-0315").await.unwrap();
    assert_eq!(winter.subject.as_deref(), Some("Jour fixe (neu)"));
    assert_eq!(winter.start.as_deref(), Some("2027-03-15T09:00:00Z"));
    assert_eq!(winter.end.as_deref(), Some("2027-03-15T09:45:00Z"));
    let summer = stored(&db, "occ-0405").await.unwrap();
    assert_eq!(summer.start.as_deref(), Some("2027-04-05T08:00:00Z"));

    process_pending_ops(&db, &provider, ACCOUNT).await.unwrap();
    // Beim Anbieter: Vorlage in Berliner Ortszeit verschoben, nicht in UTC.
    let master = provider.remote_event("series-jour-fixe").unwrap();
    assert_eq!(
        master.fields.start,
        Some(ZonedTime {
            date_time: "2027-03-15T10:00:00".into(),
            time_zone: "Europe/Berlin".into()
        })
    );
    assert_eq!(master.fields.end.unwrap().date_time, "2027-03-15T10:45:00");
    assert_eq!(master.fields.subject.as_deref(), Some("Jour fixe (neu)"));
}

#[tokio::test]
async fn single_occurrence_becomes_exception_and_series_stays() {
    let db = setup().await;
    let provider = dst_series(&db).await;
    provider.put_event(
        "occ-0322",
        RemoteEvent {
            calendar_id: CAL.into(),
            fields: fields("Jour fixe"),
            ..RemoteEvent::default()
        },
    );
    let occurrence = stored(&db, "occ-0322").await.unwrap();
    let (change, local) = subject_change("Jour fixe mit Gästen");
    queue_update(
        &db,
        ACCOUNT,
        "op-1",
        &occurrence,
        EditScope::Occurrence,
        change,
        None,
        local,
    )
    .await
    .unwrap();
    let changed = stored(&db, "occ-0322").await.unwrap();
    assert_eq!(changed.event_type.as_deref(), Some("exception"));
    assert_eq!(
        stored(&db, "occ-0315").await.unwrap().subject.as_deref(),
        Some("Jour fixe")
    );
    process_pending_ops(&db, &provider, ACCOUNT).await.unwrap();
    assert_eq!(provider.count("event_times"), 0);
    assert_eq!(
        provider
            .remote_event("series-jour-fixe")
            .unwrap()
            .fields
            .subject
            .as_deref(),
        Some("Jour fixe")
    );
}

#[tokio::test]
async fn deleting_and_declining_a_series_targets_its_master() {
    let db = setup().await;
    let provider = dst_series(&db).await;
    let occurrence = stored(&db, "occ-0322").await.unwrap();
    queue_respond(
        &db,
        ACCOUNT,
        "op-1",
        &occurrence,
        EditScope::Series,
        EventResponse::Decline,
        None,
        false,
    )
    .await
    .unwrap();
    assert!(
        all_events(&db)
            .await
            .iter()
            .filter(|e| e.series_master_id.as_deref() == Some("series-jour-fixe"))
            .all(|e| e.response_status.as_deref() == Some("declined"))
    );
    queue_delete(&db, ACCOUNT, "op-2", &occurrence, EditScope::Series)
        .await
        .unwrap();
    assert!(
        all_events(&db)
            .await
            .iter()
            .all(|e| e.series_master_id.as_deref() != Some("series-jour-fixe"))
    );
    assert!(
        ops(&db)
            .await
            .iter()
            .all(|o| o.target_id == "series-jour-fixe")
    );
    process_pending_ops(&db, &provider, ACCOUNT).await.unwrap();
    assert!(provider.remote_event("series-jour-fixe").is_none());
}

#[tokio::test]
async fn attendees_are_sent_with_their_kind() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    let mut with_guests = fields("Planung");
    with_guests.attendees = Some(vec![Attendee {
        name: Some("Jana Köhler".into()),
        address: Some("jana.koehler@example.org".into()),
        kind: Some("optional".into()),
        response: None,
    }]);
    queue_create(
        &db,
        ACCOUNT,
        "op-1",
        CAL,
        with_guests,
        None,
        local("Planung"),
    )
    .await
    .unwrap();
    process_pending_ops(&db, &provider, ACCOUNT).await.unwrap();
    let attendees = provider
        .remote_event("evt-new-1")
        .unwrap()
        .fields
        .attendees
        .unwrap();
    assert_eq!(attendees[0].kind.as_deref(), Some("optional"));
}

// ---------- Teams-Besprechungen ----------

#[tokio::test]
async fn new_description_keeps_the_join_block_of_a_meeting() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    let new = EventFields {
        body_html: Some("<p>Agenda</p>".into()),
        is_online_meeting: Some(true),
        ..fields("Abstimmung")
    };
    queue_create(&db, ACCOUNT, "op-1", CAL, new, None, local("Abstimmung"))
        .await
        .unwrap();
    process_pending_ops(&db, &provider, ACCOUNT).await.unwrap();
    let event = stored(&db, "evt-new-1").await.unwrap();
    assert_eq!(event.is_online_meeting, Some(true));

    // Lokal fehlt die Einwahl noch; der Kern holt sie vor dem Ändern.
    queue_update(
        &db,
        ACCOUNT,
        "op-2",
        &event,
        EditScope::Occurrence,
        EventFields {
            body_html: Some("<p>Neue Agenda</p>".into()),
            ..EventFields::default()
        },
        None,
        LocalChange {
            change: Event::default(),
            shift: None,
        },
    )
    .await
    .unwrap();
    process_pending_ops(&db, &provider, ACCOUNT).await.unwrap();

    let remote = provider.remote_event("evt-new-1").unwrap().fields;
    assert_eq!(remote.is_online_meeting, Some(true));
    assert_eq!(
        remote.body_html,
        Some(format!("<p>Neue Agenda</p>{TEAMS_BLOCK}"))
    );
}

#[tokio::test]
async fn turning_a_series_into_a_meeting_marks_all_occurrences() {
    let db = setup().await;
    let provider = dst_series(&db).await;
    let event = stored(&db, "occ-0405").await.unwrap();
    queue_update(
        &db,
        ACCOUNT,
        "op-1",
        &event,
        EditScope::Series,
        EventFields {
            is_online_meeting: Some(true),
            ..EventFields::default()
        },
        None,
        LocalChange {
            change: Event {
                is_online_meeting: Some(true),
                ..Event::default()
            },
            shift: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(
        stored(&db, "occ-0315").await.unwrap().is_online_meeting,
        Some(true)
    );
    process_pending_ops(&db, &provider, ACCOUNT).await.unwrap();
    let master = provider.remote_event("series-jour-fixe").unwrap().fields;
    assert_eq!(master.is_online_meeting, Some(true));
}
