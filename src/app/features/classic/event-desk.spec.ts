import { TestBed } from "@angular/core/testing";
import { render, screen } from "@testing-library/angular";

import { germanIn, inEnglish } from "../../testing/language";
import { ACCOUNT, MockCommands, status } from "../../testing/mock-commands";
import type { EventDetail, EventInput, EventSummary } from "../calendar/calendar-api";
import { CalendarStore } from "../calendar/calendar-store";
import { SessionStore } from "../account/session-store";
import { EventDesk } from "./event-desk";
import { MoveQuestion } from "./move-question";

const CALENDAR = {
  id: "cal-default",
  name: "Kalender",
  color: "auto",
  hexColor: null,
  isDefault: true,
  canEdit: true,
};
const MAREK = {
  name: "Marek Nowak",
  address: "marek.nowak@example.org",
  kind: "required" as const,
  response: "accepted" as const,
};
const DETAIL: EventDetail = {
  organizer: { name: "Alex Neumann", address: "alex.neumann@example.org" },
  attendees: [],
  body: null,
  ownHtml: null,
  joinUrl: null,
  categories: [],
  responseRequested: true,
  reminderMinutes: 15,
};

describe("EventDesk", () => {
  let commands: MockCommands;
  let stored: EventSummary;

  beforeEach(() => {
    stored = {
      id: "evt-1",
      calendarId: "cal-default",
      subject: "Wochenrückblick",
      start: "2026-12-22T10:00:00Z",
      end: "2026-12-22T11:00:00Z",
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
    };
    commands = new MockCommands()
      .returns("auth_status", status({ accounts: [ACCOUNT] }))
      .returns("calendars", [CALENDAR])
      .handles("calendar_events", () => ({
        events: [{ ...stored }],
        syncedFrom: "2026-09-01T00:00:00Z",
        syncedUntil: "2028-01-01T00:00:00Z",
      }))
      .returns("pending_changes", [])
      .returns("event_detail", DETAIL)
      .handles("update_event", (args) => {
        const input = args["event"] as EventInput;
        stored = { ...stored, start: input.startUtc, end: input.endUtc };
        return null;
      });
  });

  afterEach(() => commands.clear());

  async function setup() {
    const { fixture } = await render(MoveQuestion);
    TestBed.inject(SessionStore);
    const store = TestBed.inject(CalendarStore);
    store.setRange({
      start: new Date("2026-12-20T23:00:00Z"),
      end: new Date("2026-12-27T23:00:00Z"),
      title: "",
      anchor: new Date("2026-12-21T00:00:00Z"),
    });
    await vi.waitFor(() => expect(store.entries()).toHaveLength(1));
    const desk = TestBed.inject(EventDesk);
    const drop = async (start: string, end: string) => {
      await desk.move("evt-1", new Date(start), new Date(end), false);
      await fixture.whenStable();
    };
    return { fixture, store, desk, drop };
  }

  const updates = () => commands.calls.filter((c) => c.cmd === "update_event").map((c) => c.args);

  it("speichert ohne Eingeladene sofort und nimmt es zurück", async () => {
    const { fixture, store, desk, drop } = await setup();
    await drop("2026-12-22T12:00:00Z", "2026-12-22T13:00:00Z");

    expect(screen.queryByRole("dialog")).toBeNull();
    expect(updates()).toMatchObject([
      { eventId: "evt-1", scope: "occurrence", event: { startUtc: "2026-12-22T12:00:00Z" } },
    ]);
    expect(desk.undoStep()?.text).toContain("„Wochenrückblick“: jetzt");

    // Was sich inzwischen sonst geändert hat, bleibt beim Zurücknehmen erhalten.
    stored = { ...stored, subject: "Rückblick" };
    await store.sync.syncAll().catch(() => undefined);
    store.events.reload();
    await fixture.whenStable();
    await desk.undo();
    await fixture.whenStable();
    expect(updates()[1]).toMatchObject({
      event: { subject: "Rückblick", startUtc: "2026-12-22T10:00:00Z", endUtc: "2026-12-22T11:00:00Z" },
    });
    expect(desk.undoStep()).toBeNull();
    expect(store.entries()[0].start).toBe("2026-12-22T10:00:00Z");
  });

  it("fragt mit Eingeladenen erst nach und setzt bei „Abbrechen“ zurück", async () => {
    commands.returns("event_detail", { ...DETAIL, attendees: [MAREK] });
    const { fixture, store, desk, drop } = await setup();
    await drop("2026-12-22T12:00:00Z", "2026-12-22T13:00:00Z");

    const dialog = screen.getByRole("dialog", { name: "Termin verschieben?" });
    expect(dialog.textContent).toContain("Eingeladen: Marek Nowak.");
    expect(updates()).toEqual([]);
    expect(store.entries()[0].start).toBe("2026-12-22T12:00:00Z");

    // Ein Abgleich während der Rückfrage lässt den Termin am neuen Platz.
    store.events.reload();
    await fixture.whenStable();
    expect(store.entries()[0].start).toBe("2026-12-22T12:00:00Z");

    screen.getByRole("button", { name: "Abbrechen" }).click();
    await fixture.whenStable();
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(updates()).toEqual([]);
    expect(store.entries()[0].start).toBe("2026-12-22T10:00:00Z");

    await drop("2026-12-22T10:00:00Z", "2026-12-22T12:00:00Z");
    screen.getByRole("button", { name: "Verlängern" }).click();
    await fixture.whenStable();
    expect(updates()).toMatchObject([
      { event: { endUtc: "2026-12-22T12:00:00Z", attendees: [{ address: MAREK.address }] } },
    ]);
    // Zurücknehmen schickte allen eine zweite Nachricht.
    expect(desk.undoStep()).toBeNull();
  });

  it("lässt bei einer Serie wählen, am anderen Tag aber nur den einen Termin", async () => {
    stored.isRecurring = true;
    const { fixture, desk, drop } = await setup();
    await drop("2026-12-22T12:00:00Z", "2026-12-22T13:00:00Z");
    screen.getByRole("button", { name: "Ganze Serie" }).click();
    await fixture.whenStable();
    expect(updates()).toMatchObject([{ scope: "series" }]);

    await drop("2026-12-23T12:00:00Z", "2026-12-23T13:00:00Z");
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(updates()[1]).toMatchObject({ scope: "occurrence" });
    expect(desk.undoStep()?.text).toContain("(nur dieser Termin)");
  });

  it("springt bei einem Fehler zurück und speichert nie ohne die Teilnehmenden zu kennen", async () => {
    const { store, drop } = await setup();
    commands.fails("update_event", { kind: "invalid", message: "geht nicht" });
    await drop("2026-12-22T12:00:00Z", "2026-12-22T13:00:00Z");
    expect(store.entries()[0].start).toBe("2026-12-22T10:00:00Z");
    expect(store.sync.errors.shown()?.message).toBe("geht nicht");

    commands.fails("event_detail", { kind: "notFound", message: "weg" });
    await drop("2026-12-22T12:00:00Z", "2026-12-22T13:00:00Z");
    expect(updates()).toHaveLength(1);
    expect(store.entries()[0].start).toBe("2026-12-22T10:00:00Z");
    expect(store.sync.errors.shown()?.message).toBe("weg");
  });

  it("macht nur eigene Termine ziehbar, und nicht neben einem offenen Formular", async () => {
    const { fixture, store } = await setup();
    expect(store.entries()[0].editable).toBe(true);
    store.select("evt-1");
    store.startEdit("occurrence");
    expect(store.entries()[0].editable).toBe(false);
    store.closeEditor();

    stored.isOrganizer = false;
    store.events.reload();
    await fixture.whenStable();
    expect(store.entries()[0].editable).toBe(false);
  });

  describe("auf Englisch", () => {
    inEnglish();

    it("fragt beim Ziehen in ganzen Sätzen", async () => {
      stored.subject = "Review";
      const people = ["Marek", "Jana", "Ben", "Anna", "Carla"].map((name) => ({ ...MAREK, name }));
      const room = { ...MAREK, name: "Room 4", kind: "resource" as const };
      commands.returns("event_detail", { ...DETAIL, attendees: [...people, room] });
      const { fixture, desk, drop } = await setup();
      await drop("2026-12-22T10:00:00Z", "2026-12-22T12:00:00Z");

      const dialog = screen.getByRole("dialog", { name: "Extend event?" });
      expect([...dialog.querySelectorAll("#move-note p")].map((p) => p.textContent)).toEqual([
        "Invited: Marek, Jana, Ben and 2 others. They’ll all be told about the new time.",
        "Booked: Room 4. A new request will be sent for this.",
      ]);
      expect(germanIn(dialog)).toEqual([]);
      screen.getByRole("button", { name: "Cancel" }).click();
      await fixture.whenStable();

      commands.returns("event_detail", DETAIL);
      await drop("2026-12-22T12:00:00Z", "2026-12-22T13:00:00Z");
      expect(desk.undoStep()?.text).toMatch(/^“Review”: now Tuesday,? 22 December 2026, \d\d:00–\d\d:00$/);
    });
  });
});
