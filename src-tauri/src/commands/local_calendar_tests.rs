//! Der lokale Kalender eines IMAP-Kontos: einschalten, Termine und Serien ändern,
//! ausschalten, neu starten, abmelden.

use std::collections::BTreeSet;
use std::sync::Arc;

use super::accounts_tests::snapshot;
use super::mail_accounts_tests::Setup;
use super::*;
use crate::civil::{civil_from_days, now_seconds};
use crate::model::{
    EditScope, Event, EventFields, Recurrence, RecurrenceKind, SeriesTime, ZonedTime,
};

/// Ein Tag im Januar des nächsten Jahres, also ohne Zeitumstellung: `YYYY-01-<day>`.
fn january(day: u32) -> String {
    let (year, ..) = civil_from_days(now_seconds() / 86_400);
    format!("{}-01-{day:02}", year + 1)
}

/// Von `from` bis `to` Uhr in Berlin, eine Stunde vor UTC.
fn times(day: &str, from: &str, to: &str) -> EventFields {
    let zoned = |time: &str| ZonedTime {
        date_time: format!("{day}T{time}:00"),
        time_zone: "Europe/Berlin".into(),
    };
    EventFields {
        start: Some(zoned(from)),
        end: Some(zoned(to)),
        is_all_day: Some(false),
        ..EventFields::default()
    }
}

fn titled(subject: &str) -> EventFields {
    EventFields {
        subject: Some(subject.into()),
        ..EventFields::default()
    }
}

fn daily(count: u32) -> Option<Recurrence> {
    Some(Recurrence {
        kind: RecurrenceKind::Daily,
        interval: 1,
        weekdays: Vec::new(),
        until: None,
        count: Some(count),
    })
}

async fn events(account: &AccountState) -> Vec<Event> {
    let all = ("0001-01-01T00:00:00Z", "9999-01-01T00:00:00Z");
    db::events_between(&account.db, account.id(), all.0, all.1)
        .await
        .unwrap()
}

/// „Titel Tag Uhrzeit“ aller Termine, Zeiten in UTC.
async fn seen(account: &AccountState) -> Vec<String> {
    let line = |e: Event| {
        let start = e.start.unwrap();
        format!(
            "{} {} {}",
            e.subject.unwrap(),
            &start[8..10],
            &start[11..16]
        )
    };
    events(account).await.into_iter().map(line).collect()
}

/// Ein IMAP-Konto mit eingeschaltetem Kalender; `None` ohne Dovecot.
async fn with_calendar(test: &str) -> Option<(Setup, Arc<AccountState>)> {
    let setup = Setup::new(test).await?;
    let id = setup.add().await;
    let account = setup.pair.account(&id);
    account.switch_local_calendar(true).await.unwrap();
    Some((setup, account))
}

#[tokio::test]
async fn a_mail_account_gets_a_calendar_on_request() {
    let Some(setup) = Setup::new("kalender-an").await else {
        return;
    };
    let id = setup.add().await;
    let account = setup.pair.account(&id);
    let has_calendar = || setup.state().capable(&id, |c| c.calendar).is_ok();
    assert!(!has_calendar());
    assert!(
        account
            .create_local_event(titled("Nie"), None)
            .await
            .is_err()
    );

    account.switch_local_calendar(true).await.unwrap();
    assert!(has_calendar());
    // Alles Übrige gibt es weiterhin nicht.
    let only_calendar = Capabilities {
        calendar: true,
        changes_mail: true,
        ..Capabilities::default()
    };
    assert_eq!(account.capabilities(), only_calendar);
    let calendars = db::list_calendars(&account.db, &id).await.unwrap();
    assert_eq!(calendars.len(), 1);
    assert!(calendars[0].is_default && calendars[0].can_edit == Some(true));

    // Bei Microsoft liegt der Kalender beim Anbieter.
    let microsoft = setup.pair.account(&setup.pair.a);
    assert!(microsoft.switch_local_calendar(true).await.is_err());
    assert!(LocalCalendar::of(&microsoft).await.unwrap().is_none());
    setup.pair.close().await;
}

#[tokio::test]
async fn events_survive_hiding_and_a_restart_but_not_signing_out() {
    let Some((mut setup, account)) = with_calendar("kalender-bleibt").await else {
        return;
    };
    let id = account.id().to_owned();
    let mut dentist = times(&january(5), "09:00", "10:00");
    dentist.merge(&titled("Zahnarzt"));
    let event_id = account.create_local_event(dentist, None).await.unwrap();
    let mut old = times("1999-01-05", "09:00", "10:00");
    old.merge(&titled("Früher"));
    account.create_local_event(old, None).await.unwrap();
    // Auch weit außerhalb des Zeitraums, in dem Serien stehen.
    let both = ["Früher 05 08:00", "Zahnarzt 05 08:00"];
    assert_eq!(seen(&account).await, both);
    assert_eq!(events(&account).await[1].id, event_id);

    // Ein Abgleich ohne neuen Monat ändert nichts, und nichts wartet auf einen Anbieter.
    let before = snapshot(&account.db, &id).await;
    let summary = account.sync_calendar_now(true, &BTreeSet::new()).await;
    assert_eq!(summary.unwrap().events_changed, 0);
    assert_eq!(snapshot(&account.db, &id).await, before);
    assert!(before["pending_op"].is_empty());

    account.switch_local_calendar(false).await.unwrap();
    assert!(!account.capabilities().calendar);
    assert!(events(&account).await.is_empty());
    let off = LocalCalendar::of(&account).await.unwrap().unwrap();
    assert!(!off.on && off.has_events);
    setup.restart().await;
    let account = setup.pair.account(&id);
    assert!(!account.has_local_calendar());

    account.switch_local_calendar(true).await.unwrap();
    assert_eq!(seen(&account).await, both);
    setup.restart().await;
    let account = setup.pair.account(&id);
    assert!(account.has_local_calendar());
    assert_eq!(seen(&account).await, both);

    // Das Konto noch einmal hinzuzufügen ändert am Kalender nichts.
    setup.add().await;
    assert_eq!(seen(&account).await, both);

    setup.state().dismiss(&id).await.unwrap();
    let left = snapshot(&setup.state().db, &id).await;
    assert!(left.values().all(Vec::is_empty), "{left:?}");
    setup.pair.close().await;
}

#[tokio::test]
async fn a_new_month_recalculates_series() {
    let Some((setup, account)) = with_calendar("kalender-monat").await else {
        return;
    };
    let mut choir = times(&january(5), "19:00", "21:00");
    choir.merge(&titled("Chor"));
    account.create_local_event(choir, daily(3)).await.unwrap();
    let before = events(&account).await;
    // So sähe es aus, wenn der letzte Abgleich im Vormonat war.
    sqlx::query("UPDATE sync_state SET resource = resource || '-alt' WHERE account_id = ?")
        .bind(account.id())
        .execute(&account.db)
        .await
        .unwrap();
    sqlx::query("DELETE FROM event WHERE account_id = ? AND id = ?")
        .bind(account.id())
        .bind(&before[2].id)
        .execute(&account.db)
        .await
        .unwrap();
    let summary = account.sync_calendar_now(false, &BTreeSet::new()).await;
    assert_eq!(summary.unwrap().events_changed, 3);
    assert_eq!(events(&account).await, before);
    setup.pair.close().await;
}

#[tokio::test]
async fn single_events_change_and_go() {
    let Some((setup, account)) = with_calendar("kalender-termin").await else {
        return;
    };
    let mut fields = times(&january(5), "09:00", "10:00");
    fields.merge(&titled("Zahnarzt"));
    fields.location = Some("Praxis".into());
    fields.is_reminder_on = Some(true);
    fields.reminder_minutes = Some(15);
    account.create_local_event(fields, None).await.unwrap();

    let stored = events(&account).await.remove(0);
    let change = EventFields {
        // Leer entfernt den Ort.
        location: Some(String::new()),
        is_reminder_on: Some(false),
        ..times(&january(6), "11:00", "11:30")
    };
    let scope = EditScope::Occurrence;
    let updated = account.update_local_event(&stored, scope, &change, None);
    updated.await.unwrap();
    let changed = events(&account).await.remove(0);
    assert_eq!(changed.id, stored.id);
    assert_eq!(changed.start, Some(format!("{}T10:00:00Z", january(6))));
    assert_eq!(changed.end, Some(format!("{}T10:30:00Z", january(6))));
    assert_eq!(changed.subject.as_deref(), Some("Zahnarzt"));
    assert_eq!(changed.location, None);
    assert_eq!(changed.is_reminder_on, Some(false));

    // Eine Zone, die es nicht gibt, ergäbe eine falsche Uhrzeit.
    let mut nowhere = change.clone();
    nowhere.start.as_mut().unwrap().time_zone = "Europe/Nirgendwo".into();
    let refused = account.update_local_event(&stored, scope, &nowhere, None);
    assert_eq!(refused.await.unwrap_err().kind, ErrorKind::Invalid);

    account.delete_local_event(&changed, scope).await.unwrap();
    assert!(events(&account).await.is_empty());
    assert!(
        !db::has_local_events(&account.db, account.id())
            .await
            .unwrap()
    );
    let gone = account.update_local_event(&changed, scope, &change, None);
    assert_eq!(gone.await.unwrap_err().kind, ErrorKind::NotFound);
    setup.pair.close().await;
}

#[tokio::test]
async fn series_change_as_a_whole_or_one_by_one() {
    let Some((setup, account)) = with_calendar("kalender-serie").await else {
        return;
    };
    let mut choir = times(&january(5), "19:00", "21:00");
    choir.merge(&titled("Chor"));
    let first = account.create_local_event(choir, daily(4)).await.unwrap();
    let all = events(&account).await;
    assert_eq!((all.len(), &all[0].id), (4, &first));

    // Eines umbenennen, eines verschieben, eines löschen.
    let one = EditScope::Occurrence;
    let concert = titled("Konzert");
    account
        .update_local_event(&all[1], one, &concert, None)
        .await
        .unwrap();
    let later = times(&january(20), "10:00", "11:00");
    account
        .update_local_event(&all[2], one, &later, None)
        .await
        .unwrap();
    account.delete_local_event(&all[3], one).await.unwrap();
    assert_eq!(
        seen(&account).await,
        ["Chor 05 18:00", "Konzert 06 18:00", "Chor 20 09:00"]
    );

    // Die ganze Serie: Was einzeln geändert ist, behält seinen Titel und seinen Platz.
    let whole = EditScope::Series;
    let time = |delta| SeriesTime {
        start_delta_minutes: delta,
        duration_minutes: 30,
        time_zone: "Europe/Berlin".into(),
    };
    account
        .update_local_event(&all[0], whole, &titled("Probe"), Some(&time(60)))
        .await
        .unwrap();
    assert_eq!(
        seen(&account).await,
        ["Probe 05 19:00", "Konzert 06 19:00", "Probe 20 09:00"]
    );
    let rows = events(&account).await;
    assert_eq!(rows[0].end, Some(format!("{}T19:30:00Z", january(5))));

    // Über Mitternacht hinaus wäre es ein anderer Tag.
    let refused = account
        .update_local_event(&all[0], whole, &titled("Nacht"), Some(&time(300)))
        .await;
    assert_eq!(refused.unwrap_err().kind, ErrorKind::Invalid);
    assert_eq!(events(&account).await, rows);

    account.delete_local_event(&rows[1], whole).await.unwrap();
    let left = snapshot(&account.db, account.id()).await;
    for table in ["event", "local_event", "local_event_exception"] {
        assert!(left[table].is_empty(), "{table}");
    }
    setup.pair.close().await;
}
