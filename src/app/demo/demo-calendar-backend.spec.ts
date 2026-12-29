import type { EventInput, Recurrence } from "../features/calendar/calendar-api";
import { mailAccount, workAccount } from "./demo-accounts";
import { DemoCalendarBackend } from "./demo-calendar-backend";

function input(recurrence: Recurrence | null): EventInput {
  return {
    calendarId: null,
    subject: "Serie",
    isAllDay: true,
    // Ein Mittwoch.
    start: "2027-03-17T00:00:00",
    end: "2027-03-18T00:00:00",
    startUtc: "2027-03-17T00:00:00Z",
    endUtc: "2027-03-18T00:00:00Z",
    timeZone: "Europe/Berlin",
    location: "",
    bodyHtml: null,
    attendees: [],
    showAs: "free",
    isPrivate: false,
    reminderMinutes: null,
    recurrence,
    isOnlineMeeting: false,
  };
}

function days(recurrence: Partial<Recurrence>): string[] {
  const backend = new DemoCalendarBackend(workAccount(), true);
  backend.createEvent(
    input({ kind: "weekly", interval: 1, weekdays: [], until: null, count: null, ...recurrence }),
  );
  return backend
    .calendarEvents("2027-01-01T00:00:00Z", "2035-01-01T00:00:00Z")
    .events.filter((e) => e.subject === "Serie")
    .map((e) => e.start.slice(0, 10));
}

describe("Serien in der Demo", () => {
  it("zählt Wochen ab Montag und beginnt mit dem ersten Termin", () => {
    expect(days({ interval: 2, weekdays: ["monday", "wednesday"], count: 5 })).toEqual([
      "2027-03-17",
      "2027-03-29",
      "2027-03-31",
      "2027-04-12",
      "2027-04-14",
    ]);
  });

  it("endet am letzten Tag einschließlich", () => {
    expect(days({ kind: "daily", interval: 3, until: "2027-03-23" })).toEqual([
      "2027-03-17",
      "2027-03-20",
      "2027-03-23",
    ]);
  });

  it("rechnet Monate und Jahre", () => {
    expect(days({ kind: "monthly", interval: 6, count: 3 })).toEqual([
      "2027-03-17",
      "2027-09-17",
      "2028-03-17",
    ]);
    expect(days({ kind: "yearly", interval: 2, count: 2 })).toEqual(["2027-03-17", "2029-03-17"]);
  });
});

describe("Lokaler Kalender in der Demo", () => {
  it("behält Termine sofort, ohne dass etwas auf den Abgleich wartet", () => {
    const backend = new DemoCalendarBackend(mailAccount(), true);
    expect(backend.hasEvents()).toBe(false);
    backend.createEvent(input(null));
    const { events } = backend.calendarEvents("2027-03-01T00:00:00Z", "2027-04-01T00:00:00Z");
    expect(events).toMatchObject([{ subject: "Serie", isPending: false }]);
    expect(backend.list()).toEqual([]);
  });
});
