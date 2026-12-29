import { ApplicationRef } from "@angular/core";
import { TestBed } from "@angular/core/testing";

import { ACCOUNT, MockCommands, pendingChange, settingsState, status } from "../../testing/mock-commands";
import { SettingsStore } from "../settings/settings-store";
import type { CalendarEvents, CalendarSummary, EventSummary } from "./calendar-api";
import {
  CALENDAR_CHANGES_EVENT,
  CALENDAR_SYNCED_EVENT,
  CALENDAR_SYNC_FAILED_EVENT,
  CalendarStore,
  VisibleRange,
} from "./calendar-store";

const CALENDARS: CalendarSummary[] = [
  { id: "cal-default", name: "Kalender", color: "auto", hexColor: null, isDefault: true, canEdit: true, teamsMeetings: true, isLocal: false },
  { id: "cal-birthdays", name: "Geburtstage", color: "lightOrange", hexColor: "#e07a1f", isDefault: false, canEdit: false, teamsMeetings: false, isLocal: false },
];

function event(overrides: Partial<EventSummary> = {}): EventSummary {
  return {
    id: "evt-1",
    calendarId: "cal-default",
    subject: "Abstimmung Projektplan",
    start: "2026-12-09T13:00:00Z",
    end: "2026-12-09T14:00:00Z",
    isAllDay: false,
    location: null,
    showAs: "busy",
    responseStatus: "organizer",
    isCancelled: false,
    isRecurring: false,
    isOnlineMeeting: false,
    isOrganizer: true,
    isPrivate: false,
    isPending: false,
    ...overrides,
  };
}

function events(list: EventSummary[]): CalendarEvents {
  return {
    events: list,
    syncedFrom: "2026-09-01T00:00:00Z",
    syncedUntil: "2028-01-01T00:00:00Z",
  };
}

const WEEK: VisibleRange = {
  start: new Date("2026-12-06T23:00:00Z"),
  end: new Date("2026-12-13T23:00:00Z"),
  title: "7.–13. Dezember 2026",
  anchor: new Date("2026-12-06T23:00:00Z"),
};

describe("CalendarStore", () => {
  let commands: MockCommands;

  beforeEach(() => {
    localStorage.clear();
    commands = new MockCommands()
      .returns("auth_status", status({ accounts: [ACCOUNT] }))
      .returns("calendars", CALENDARS)
      .returns(
        "calendar_events",
        events([
          event(),
          event({ id: "birthday", calendarId: "cal-birthdays", subject: "Geburtstag Jana", isAllDay: true, start: "2026-12-12T00:00:00Z", end: "2026-12-13T00:00:00Z" }),
          event({ id: "orphan", calendarId: "cal-unknown" }),
        ]),
      )
      .returns("pending_changes", [])
      .returns("event_detail", {
        organizer: null,
        attendees: [],
        body: null,
        ownHtml: null,
        joinUrl: null,
        categories: [],
        responseRequested: false,
        reminderMinutes: null,
      });
  });

  afterEach(() => commands.clear());

  function settle(): Promise<void> {
    return TestBed.inject(ApplicationRef).whenStable();
  }

  async function createStore(): Promise<CalendarStore> {
    const store = TestBed.inject(CalendarStore);
    await settle();
    return store;
  }

  it("lädt die Termine des Zeitraums, den FullCalendar meldet, als UTC", async () => {
    const store = await createStore();
    expect(commands.count("calendar_events")).toBe(0);

    store.setRange(WEEK);
    await settle();

    expect(commands.calls.find((c) => c.cmd === "calendar_events")?.args).toEqual({
      start: "2026-12-06T23:00:00.000Z",
      end: "2026-12-13T23:00:00.000Z",
    });
    // Termine aus unbekannten Kalendern fehlen.
    expect(store.entries().map((e) => e.id)).toEqual(["evt-1", "birthday"]);
    expect(store.entries()[1]).toMatchObject({ allDay: true, start: "2026-12-12" });
  });

  it("lädt bei unverändertem Zeitraum nicht erneut", async () => {
    const store = await createStore();
    store.setRange(WEEK);
    await settle();
    store.setRange({ ...WEEK, start: new Date(WEEK.start), end: new Date(WEEK.end) });
    await settle();
    expect(commands.count("calendar_events")).toBe(1);
  });

  it("blendet Kalender aus und merkt sich das", async () => {
    const store = await createStore();
    store.setRange(WEEK);
    await settle();

    store.toggleCalendar("cal-birthdays");

    expect(store.entries().map((e) => e.id)).toEqual(["evt-1"]);
    await vi.waitFor(() =>
      expect(commands.savedSettings()?.calendar.hiddenCalendars).toEqual(["cal-birthdays"]),
    );

    store.toggleCalendar("cal-birthdays");
    expect(store.entries()).toHaveLength(2);
  });

  it("liest ausgeblendete Kalender und Ansicht beim Start", async () => {
    commands.returns(
      "settings",
      settingsState({ calendar: { hiddenCalendars: ["cal-default"], view: "dayGridMonth" } }),
    );
    await TestBed.inject(SettingsStore).load();
    const store = await createStore();
    store.setRange(WEEK);
    await settle();

    expect(store.view()).toBe("dayGridMonth");
    expect(store.entries().map((e) => e.id)).toEqual(["birthday"]);
  });

  it("beginnt mit der Woche und merkt sich die gewählte Ansicht", async () => {
    const store = await createStore();
    expect(store.view()).toBe("timeGridWeek");
    store.setView("timeGridDay");
    expect(store.view()).toBe("timeGridDay");
    await vi.waitFor(() => expect(commands.savedSettings()?.calendar.view).toBe("timeGridDay"));
  });

  it("wählt einen Termin, lädt seine Details und vergisst ihn beim Ausblenden seines Kalenders", async () => {
    const store = await createStore();
    store.setRange(WEEK);
    await settle();

    store.select("birthday");
    await settle();

    expect(store.selectedEvent()?.subject).toBe("Geburtstag Jana");
    expect(store.selectedCalendar()?.name).toBe("Geburtstage");
    expect(commands.calls.find((c) => c.cmd === "event_detail")?.args).toEqual({
      eventId: "birthday",
    });

    store.toggleCalendar("cal-birthdays");
    expect(store.selectedEvent()).toBeNull();
  });

  it("meldet einen Zeitraum außerhalb des abgeglichenen", async () => {
    const store = await createStore();
    store.setRange(WEEK);
    await settle();
    expect(store.outsideSyncWindow()).toBe(false);

    store.setRange({
      start: new Date("2028-01-01T00:00:00Z"),
      end: new Date("2028-02-01T00:00:00Z"),
      title: "Januar 2028",
      anchor: new Date("2028-01-01T00:00:00Z"),
    });
    await settle();
    expect(store.outsideSyncWindow()).toBe(true);
  });

  it("nennt bei einem lokalen Kalender dessen eigene Grenze", async () => {
    commands.returns("calendars", [{ ...CALENDARS[0], isLocal: true }]);
    const store = await createStore();
    store.setRange({ ...WEEK, end: new Date("2028-02-01T00:00:00Z") });
    await settle();
    expect(store.hint()).toContain("fünf Jahre");
  });

  it("gleicht von Hand ab und lädt danach neu", async () => {
    commands.returns("sync_calendar", { calendarsChanged: 1, eventsChanged: 4 });
    const store = await createStore();
    store.setRange(WEEK);
    await settle();

    await store.sync.syncAll();
    await settle();

    expect(store.sync.lastSync()).toEqual({ calendarsChanged: 1, eventsChanged: 4 });
    expect(commands.count("calendars")).toBe(2);
    expect(commands.count("calendar_events")).toBe(2);
  });

  it("zeigt Fehler beim Abgleich von Hand", async () => {
    commands.fails("sync_calendar", { kind: "network", message: "offline" });
    const store = await createStore();

    await store.sync.syncAll();

    expect(store.sync.errors.shown()).toEqual({ kind: "network", message: "offline" });
    expect(store.sync.syncing()).toBe(false);
  });

  it("lädt nach einem Abgleich im Hintergrund nur bei Änderungen neu", async () => {
    const store = await createStore();
    store.setRange(WEEK);
    await settle();

    await commands.emit(CALENDAR_SYNCED_EVENT, { calendarsChanged: 0, eventsChanged: 0 });
    await settle();
    expect(commands.count("calendar_events")).toBe(1);

    await commands.emit(CALENDAR_SYNCED_EVENT, { calendarsChanged: 0, eventsChanged: 2 });
    await settle();
    expect(commands.count("calendar_events")).toBe(2);
    expect(commands.count("calendars")).toBe(1);
    expect(store.sync.lastSync()).toEqual({ calendarsChanged: 0, eventsChanged: 2 });
  });

  it("meldet im Hintergrund nur eine abgelaufene Anmeldung", async () => {
    const store = await createStore();

    await commands.emit(CALENDAR_SYNC_FAILED_EVENT, { kind: "network", message: "offline" });
    expect(store.sync.errors.shown()).toBeNull();

    await commands.emit(CALENDAR_SYNC_FAILED_EVENT, { kind: "reauthRequired", message: "abgelaufen" });
    expect(store.sync.errors.shown()?.kind).toBe("reauthRequired");
  });

  describe("eigene Änderungen", () => {
    const INPUT = {
      calendarId: null,
      subject: "Zahnarzt",
      isAllDay: false,
      start: "2026-12-10T10:00:00",
      end: "2026-12-10T11:00:00",
      startUtc: "2026-12-10T09:00:00Z",
      endUtc: "2026-12-10T10:00:00Z",
      timeZone: "Europe/Berlin",
      location: "",
      bodyHtml: null,
      attendees: [],
      showAs: "busy" as const,
      isPrivate: false,
      reminderMinutes: 15,
      recurrence: null,
      isOnlineMeeting: false,
    };

    it("legt an, schließt das Formular und wählt den neuen Termin", async () => {
      commands.returns("create_event", "local:op-1");
      const store = await createStore();
      store.setRange(WEEK);
      await settle();
      store.startCreate(new Date("2026-12-10T09:00:00Z"), new Date("2026-12-10T10:00:00Z"), false);
      expect(store.editor()).toMatchObject({ mode: "create", allDay: false });

      await store.createEvent(INPUT);
      await settle();

      expect(store.editor()).toBeNull();
      expect(store.selectedEventId()).toBe("local:op-1");
      expect(commands.count("calendar_events")).toBe(2);
      expect(commands.count("pending_changes")).toBe(2);
    });

    it("öffnet das Formular für den gewählten Termin samt Details", async () => {
      const store = await createStore();
      store.setRange(WEEK);
      await settle();
      store.select("evt-1");
      await settle();
      store.startEdit("occurrence");
      expect(store.editor()).toMatchObject({ mode: "edit", scope: "occurrence", event: { id: "evt-1" } });
      expect(store.editor()?.mode === "edit" && store.editor()).toHaveProperty("detail.reminderMinutes", null);
    });

    it("meldet Fehler beim Löschen und Antworten, ohne zu werfen", async () => {
      commands.fails("delete_event", { kind: "notFound", message: "Diesen Termin gibt es nicht mehr." });
      commands.returns("respond_to_event", null);
      const store = await createStore();
      expect(await store.deleteEvent("evt-1", "occurrence")).toBe(false);
      expect(store.actionError()?.kind).toBe("notFound");

      expect(await store.respond("evt-1", "series", "decline", null, false)).toBe(true);
      expect(store.actionError()).toBeNull();
      expect(commands.calls.find((c) => c.cmd === "respond_to_event")?.args).toEqual({
        eventId: "evt-1",
        scope: "series",
        response: "decline",
        comment: null,
        sendResponse: false,
      });
    });

    it("zeigt abgelehnte und wartende Änderungen und lädt nach Meldung neu", async () => {
      commands.returns("pending_changes", [
        pendingChange({ area: "calendar", id: "op-1", action: "update", subject: "A", status: "failed", attempts: 1, lastError: "HTTP 400" }),
        pendingChange({ area: "calendar", id: "op-2", action: "create", subject: "B", status: "queued", attempts: 2, lastError: "offline" }),
        pendingChange({ area: "calendar", id: "op-3", action: "delete", subject: "C", status: "queued", attempts: 0, lastError: null }),
      ]);
      const store = await createStore();
      store.setRange(WEEK);
      await settle();
      expect(store.changes.failed().map((c) => c.id)).toEqual(["op-1"]);
      // Nur schon vergeblich versuchte Änderungen warten auf die Verbindung.
      expect(store.changes.deferred()).toBe(1);

      await commands.emit(CALENDAR_CHANGES_EVENT);
      await settle();
      expect(commands.count("pending_changes")).toBe(2);
      expect(commands.count("calendar_events")).toBe(2);
    });
  });
});
