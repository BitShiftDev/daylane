use super::*;
use crate::graph::scripted::{ScriptedProvider, Step};
use crate::model::{Calendar, TimeWindow};

const ACCOUNT: &str = "acc-1";

const CALENDARS: &str = include_str!("../../fixtures/graph/calendars.json");
const CALENDARS_WITHOUT_HOLIDAYS: &str =
    include_str!("../../fixtures/graph/calendars_without_holidays.json");
const EVENTS_INITIAL_1: &str = include_str!("../../fixtures/graph/events_initial_1.json");
const EVENTS_INITIAL_2: &str = include_str!("../../fixtures/graph/events_initial_2.json");
const EVENTS_DELTA_1: &str = include_str!("../../fixtures/graph/events_delta_1.json");
const EVENTS_RESYNC: &str = include_str!("../../fixtures/graph/events_resync.json");
const BIRTHDAYS: &str = include_str!("../../fixtures/graph/birthdays_view.json");
const BIRTHDAYS_EMPTY: &str = include_str!("../../fixtures/graph/birthdays_view_empty.json");

const EVENTS_PAGE_2_LINK: &str =
    "https://graph.microsoft.com/v1.0/me/calendarView/delta?$skiptoken=events-p2";
const EVENTS_DELTA_LINK_1: &str =
    "https://graph.microsoft.com/v1.0/me/calendarView/delta?$deltatoken=events-1";

fn window(key: &str) -> TimeWindow {
    TimeWindow {
        start: format!("{key}-01T00:00:00Z"),
        end: "2028-01-01T00:00:00Z".into(),
    }
}

fn default_calendar() -> Calendar {
    Calendar {
        id: "cal-default".into(),
        is_default: true,
        ..Calendar::default()
    }
}

fn birthdays() -> Calendar {
    Calendar {
        id: "cal-birthdays".into(),
        ..Calendar::default()
    }
}

async fn setup() -> Db {
    let db = db::open_in_memory().await;
    db::upsert_account(&db, ACCOUNT, "alex.neumann@example.org", None)
        .await
        .unwrap();
    db
}

async fn event_ids(db: &Db) -> Vec<String> {
    let mut ids: Vec<String> =
        db::events_between(db, ACCOUNT, "2000-01-01T00:00:00Z", "2100-01-01T00:00:00Z")
            .await
            .unwrap()
            .into_iter()
            .map(|e| e.id)
            .collect();
    ids.sort();
    ids
}

/// Standardkalender mit evt-meeting, evt-standup-1, evt-standup-2 und evt-offsite.
async fn synced_default(db: &Db, provider: &ScriptedProvider, key: &str) {
    provider.events(
        "cal-default",
        [Step::Page(EVENTS_INITIAL_1), Step::Page(EVENTS_INITIAL_2)],
    );
    sync_events(db, provider, ACCOUNT, &default_calendar(), &window(key))
        .await
        .unwrap();
}

#[tokio::test]
async fn calendar_list_is_replaced_on_every_run() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    provider.calendars([
        Step::Page(CALENDARS),
        Step::Page(CALENDARS),
        Step::Page(CALENDARS_WITHOUT_HOLIDAYS),
    ]);

    let first = sync_calendar_list(&db, &provider, ACCOUNT).await.unwrap();
    assert_eq!((first.upserted, first.removed), (3, 0));
    let names: Vec<_> = db::list_calendars(&db, ACCOUNT)
        .await
        .unwrap()
        .into_iter()
        .map(|c| (c.name.unwrap(), c.is_default))
        .collect();
    assert_eq!(
        names,
        [
            ("Kalender".to_owned(), true),
            ("Geburtstage".to_owned(), false),
            ("Feiertage Deutschland".to_owned(), false)
        ]
    );

    // Unverändert: keine Änderung gemeldet.
    let second = sync_calendar_list(&db, &provider, ACCOUNT).await.unwrap();
    assert_eq!((second.upserted, second.removed), (0, 0));

    let third = sync_calendar_list(&db, &provider, ACCOUNT).await.unwrap();
    assert_eq!((third.upserted, third.removed), (1, 1));
    let calendars = db::list_calendars(&db, ACCOUNT).await.unwrap();
    assert_eq!(calendars.len(), 2);
    assert_eq!(calendars[1].name.as_deref(), Some("Geburtstage privat"));
}

#[tokio::test]
async fn removed_calendar_takes_its_events_along() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    provider.calendars([
        Step::Page(CALENDARS),
        Step::Page(CALENDARS_WITHOUT_HOLIDAYS),
    ]);
    sync_calendar_list(&db, &provider, ACCOUNT).await.unwrap();
    provider.view("cal-holidays", [Step::Page(BIRTHDAYS)]);
    let holidays = Calendar {
        id: "cal-holidays".into(),
        ..Calendar::default()
    };
    sync_events(&db, &provider, ACCOUNT, &holidays, &window("2026-09"))
        .await
        .unwrap();
    assert_eq!(event_ids(&db).await, ["evt-birthday-jana"]);

    sync_calendar_list(&db, &provider, ACCOUNT).await.unwrap();

    assert!(event_ids(&db).await.is_empty());
}

#[tokio::test]
async fn default_calendar_initial_sync_stores_delta_link_for_window() {
    let db = setup().await;
    let provider = ScriptedProvider::default();

    synced_default(&db, &provider, "2026-09").await;

    assert_eq!(
        event_ids(&db).await,
        [
            "evt-meeting",
            "evt-offsite",
            "evt-standup-1",
            "evt-standup-2"
        ]
    );
    assert_eq!(
        provider.cursors("events:cal-default"),
        [None, Some(EVENTS_PAGE_2_LINK.to_owned())]
    );
    assert_eq!(*provider.windows.lock().unwrap(), [window("2026-09")]);
    assert_eq!(
        db::delta_link(&db, ACCOUNT, &db::events_resource("cal-default", "2026-09"))
            .await
            .unwrap()
            .as_deref(),
        Some(EVENTS_DELTA_LINK_1)
    );
}

#[tokio::test]
async fn delta_applies_changes_and_removals() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    synced_default(&db, &provider, "2026-09").await;
    provider.events("cal-default", [Step::Page(EVENTS_DELTA_1)]);

    let report = sync_events(
        &db,
        &provider,
        ACCOUNT,
        &default_calendar(),
        &window("2026-09"),
    )
    .await
    .unwrap();

    assert_eq!(
        report,
        SyncReport {
            upserted: 1,
            removed: 1,
            full: false,
            partial: false,
        }
    );
    assert_eq!(
        provider
            .cursors("events:cal-default")
            .last()
            .unwrap()
            .as_deref(),
        Some(EVENTS_DELTA_LINK_1)
    );
    let meeting = db::get_event(&db, ACCOUNT, "evt-meeting")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(meeting.start.as_deref(), Some("2026-12-10T09:00:00Z"));
    assert_eq!(meeting.response_status.as_deref(), Some("accepted"));
    // Nicht mitgelieferte Felder bleiben erhalten.
    assert_eq!(meeting.attendees.map(|a| a.len()), Some(3));
    assert_eq!(meeting.location.as_deref(), Some("Online-Besprechung"));
    assert!(
        db::get_event(&db, ACCOUNT, "evt-standup-2")
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn invalid_delta_link_reloads_and_drops_stale_events() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    synced_default(&db, &provider, "2026-09").await;
    provider.events(
        "cal-default",
        [Step::Fail(ProviderError::Reset), Step::Page(EVENTS_RESYNC)],
    );

    let report = sync_events(
        &db,
        &provider,
        ACCOUNT,
        &default_calendar(),
        &window("2026-09"),
    )
    .await
    .unwrap();

    assert!(report.full);
    assert_eq!(event_ids(&db).await, ["evt-offsite"]);
    let cursors = provider.cursors("events:cal-default");
    assert_eq!(
        cursors[cursors.len() - 2].as_deref(),
        Some(EVENTS_DELTA_LINK_1)
    );
    assert_eq!(cursors.last().unwrap(), &None);
}

#[tokio::test]
async fn moved_window_starts_over_without_old_delta_link() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    synced_default(&db, &provider, "2026-09").await;
    provider.events("cal-default", [Step::Page(EVENTS_RESYNC)]);

    let report = sync_events(
        &db,
        &provider,
        ACCOUNT,
        &default_calendar(),
        &window("2026-10"),
    )
    .await
    .unwrap();

    assert!(report.full);
    assert_eq!(
        provider.cursors("events:cal-default").last().unwrap(),
        &None
    );
    assert_eq!(
        provider.windows.lock().unwrap().last(),
        Some(&window("2026-10"))
    );
    assert_eq!(event_ids(&db).await, ["evt-offsite"]);
    assert!(
        db::delta_link(&db, ACCOUNT, &db::events_resource("cal-default", "2026-09"))
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        db::delta_link(&db, ACCOUNT, &db::events_resource("cal-default", "2026-10"))
            .await
            .unwrap()
            .is_some()
    );
}

#[tokio::test]
async fn other_calendars_are_listed_in_full_every_time() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    provider.view(
        "cal-birthdays",
        [Step::Page(BIRTHDAYS), Step::Page(BIRTHDAYS_EMPTY)],
    );

    let first = sync_events(&db, &provider, ACCOUNT, &birthdays(), &window("2026-09"))
        .await
        .unwrap();
    assert_eq!((first.upserted, first.full), (1, true));
    let birthday = db::get_event(&db, ACCOUNT, "evt-birthday-jana")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(birthday.calendar_id, "cal-birthdays");
    assert_eq!(birthday.is_all_day, Some(true));
    assert!(
        db::delta_link(
            &db,
            ACCOUNT,
            &db::events_resource("cal-birthdays", "2026-09")
        )
        .await
        .unwrap()
        .is_none(),
        "ohne Delta wird kein Link gespeichert"
    );

    let second = sync_events(&db, &provider, ACCOUNT, &birthdays(), &window("2026-09"))
        .await
        .unwrap();
    assert_eq!((second.removed, second.full), (1, true));
    assert!(event_ids(&db).await.is_empty());
    assert_eq!(provider.cursors("view:cal-birthdays"), [None, None]);
}

#[tokio::test]
async fn events_of_one_calendar_leave_other_calendars_alone() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    synced_default(&db, &provider, "2026-09").await;
    provider.view("cal-birthdays", [Step::Page(BIRTHDAYS_EMPTY)]);

    sync_events(&db, &provider, ACCOUNT, &birthdays(), &window("2026-09"))
        .await
        .unwrap();

    assert_eq!(event_ids(&db).await.len(), 4);
}

#[tokio::test]
async fn throttled_listing_waits_and_retries() {
    let db = setup().await;
    let provider = ScriptedProvider::default();
    provider.view(
        "cal-birthdays",
        [
            Step::Fail(ProviderError::Throttled {
                retry_after: std::time::Duration::from_millis(1),
            }),
            Step::Page(BIRTHDAYS),
        ],
    );

    sync_events(&db, &provider, ACCOUNT, &birthdays(), &window("2026-09"))
        .await
        .unwrap();

    assert_eq!(event_ids(&db).await, ["evt-birthday-jana"]);
}
