import type { EventDetail, EventSummary } from "./calendar-api";
import { droppedTimes, fitsSeries, invited, moveInput } from "./event-move";

const BERLIN = "Europe/Berlin";
const EVENT: EventSummary = {
  id: "evt-1",
  calendarId: "cal-default",
  subject: "Sprint-Planung",
  start: "2026-12-21T12:00:00Z",
  end: "2026-12-21T13:30:00Z",
  isAllDay: false,
  location: "Raum Rhein",
  showAs: "busy",
  responseStatus: "organizer",
  isCancelled: false,
  isRecurring: false,
  isOnlineMeeting: false,
  isOrganizer: true,
  isPrivate: false,
  isPending: false,
};
const DETAIL: EventDetail = {
  organizer: { name: "Alex Neumann", address: "alex.neumann@example.org" },
  attendees: [
    { name: "Alex Neumann", address: "Alex.Neumann@example.org", kind: "required", response: "organizer" },
    { name: "Marek Nowak", address: "marek.nowak@example.org", kind: "optional", response: "accepted" },
    { name: "Raum Rhein", address: "raum.rhein@example.org", kind: "resource", response: "accepted" },
  ],
  body: { contentType: "html", content: "<p>Agenda</p>" },
  ownHtml: null,
  joinUrl: null,
  categories: [],
  responseRequested: true,
  reminderMinutes: 15,
};

describe("droppedTimes", () => {
  it("nimmt bei ganztägigen Terminen den Tag der Ortszeit", () => {
    // Mitternacht in Berlin ist in UTC noch der Vortag.
    const start = new Date("2026-12-21T23:00:00Z");
    expect(droppedTimes(start, new Date("2026-12-23T23:00:00Z"), true, BERLIN)).toEqual({
      start: "2026-12-22T00:00:00Z",
      end: "2026-12-24T00:00:00Z",
      isAllDay: true,
    });
    expect(droppedTimes(start, null, true, BERLIN).end).toBe("2026-12-23T00:00:00Z");
  });

  it("gibt einem vorher ganztägigen Termin eine Stunde", () => {
    expect(droppedTimes(new Date("2026-12-22T08:00:00Z"), null, false, BERLIN)).toEqual({
      start: "2026-12-22T08:00:00Z",
      end: "2026-12-22T09:00:00Z",
      isAllDay: false,
    });
  });
});

describe("fitsSeries", () => {
  it("erlaubt nur Uhrzeit und Dauer am selben Tag der Ortszeit", () => {
    const at = (start: string, isAllDay = false) => ({ start, end: start, isAllDay });
    expect(fitsSeries(EVENT, at("2026-12-21T22:30:00Z"), BERLIN)).toBe(true);
    expect(fitsSeries(EVENT, at("2026-12-21T23:30:00Z"), BERLIN)).toBe(false);
    expect(fitsSeries(EVENT, at("2026-12-21T00:00:00Z", true), BERLIN)).toBe(false);
  });
});

describe("moveInput", () => {
  it("ändert nur den Platz und lässt Beschreibung, Teilnehmende und Erinnerung stehen", () => {
    const times = { start: "2026-12-22T13:00:00Z", end: "2026-12-22T14:30:00Z", isAllDay: false };
    expect(moveInput(EVENT, DETAIL, times, BERLIN)).toEqual({
      calendarId: null,
      subject: "Sprint-Planung",
      isAllDay: false,
      start: "2026-12-22T14:00:00",
      end: "2026-12-22T15:30:00",
      startUtc: times.start,
      endUtc: times.end,
      timeZone: BERLIN,
      location: "Raum Rhein",
      bodyHtml: null,
      attendees: [{ name: "Marek Nowak", address: "marek.nowak@example.org", optional: true }],
      showAs: "busy",
      isPrivate: false,
      reminderMinutes: 15,
      recurrence: null,
      isOnlineMeeting: false,
    });
  });

  it("schreibt ganze Tage als Mitternacht ohne Zeitzone", () => {
    const times = { start: "2026-12-22T00:00:00Z", end: "2026-12-23T00:00:00Z", isAllDay: true };
    expect(moveInput(EVENT, DETAIL, times, BERLIN)).toMatchObject({
      start: "2026-12-22T00:00:00",
      end: "2026-12-23T00:00:00",
    });
  });
});

it("invited trennt Menschen und Räume und lässt den Organisator weg", () => {
  const { people, rooms } = invited(DETAIL);
  expect(people.map((a) => a.name)).toEqual(["Marek Nowak"]);
  expect(rooms.map((a) => a.name)).toEqual(["Raum Rhein"]);
});
