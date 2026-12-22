import type { EventSummary } from "../calendar/calendar-api";
import type { VisibleEvent } from "../calendar/calendar-store";
import {
  atMinute,
  clockLabel,
  dayKey,
  hourWindow,
  layoutDay,
  percentAt,
  placeSlips,
  shiftDays,
  snapRange,
  startOfWeek,
} from "./lane-layout";

const DAY = new Date(2026, 11, 22);

/** Termin am 22.12. von `start` bis `end` in Stunden; negative und über 24 liegen an den Nachbartagen. */
function timed(id: string, start: number, end: number): VisibleEvent {
  const at = (hours: number) => atMinute(DAY, hours * 60).toISOString();
  return visible({ id, start: at(start), end: at(end) });
}

function visible(overrides: Partial<EventSummary>): VisibleEvent {
  return {
    color: "#3b7fd4",
    event: {
      id: "evt",
      calendarId: "cal",
      subject: "Termin",
      start: "",
      end: "",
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
    },
  };
}

function rowsOf(...events: VisibleEvent[]) {
  return layoutDay(DAY, events).timed.map((e) => [e.event.id, e.row, e.rows]);
}

describe("layoutDay", () => {
  it("legt Termine nach Ortszeit auf die Spur, sortiert nach Beginn", () => {
    const day = layoutDay(DAY, [timed("b", 14, 15), timed("a", 9.25, 11)]);
    expect(day.key).toBe("2026-12-22");
    expect(day.timed.map((e) => [e.event.id, e.start, e.end])).toEqual([
      ["a", 555, 660],
      ["b", 840, 900],
    ]);
    expect(day.rows).toBe(1);
  });

  it("stapelt gleichzeitige Termine und nutzt frei gewordene Reihen wieder", () => {
    expect(
      rowsOf(timed("lang", 9, 12), timed("a", 9, 10), timed("b", 10, 11), timed("danach", 12, 13)),
    ).toEqual([
      ["lang", 0, 2],
      ["a", 1, 2],
      ["b", 1, 2],
      ["danach", 0, 1],
    ]);
  });

  it("hält neben kurzen Terminen Platz für den Titel frei", () => {
    const beside = (...events: VisibleEvent[]) =>
      layoutDay(DAY, events).timed.map((e) => [e.event.id, e.row, e.beside]);
    expect(beside(timed("kurz", 9, 9.25))).toEqual([["kurz", 0, true]]);
    // Direkt danach geht es weiter: kein Platz neben dem Block.
    expect(beside(timed("kurz", 9, 9.25), timed("dann", 9.5, 10.5))).toEqual([
      ["kurz", 0, false],
      ["dann", 0, false],
    ]);
    // In einem Stapel bekommt der Titel seine Reihe.
    expect(beside(timed("lang", 9, 12), timed("kurz", 9.25, 9.5), timed("dann", 10, 11))).toEqual([
      ["lang", 0, false],
      ["kurz", 1, true],
      ["dann", 2, false],
    ]);
    // Am Rand der Spur auch nicht.
    expect(beside(timed("spät", 18.5, 18.75))).toEqual([["spät", 0, false]]);
  });

  it("schneidet Termine über Mitternacht am Tag ab", () => {
    const [night] = layoutDay(DAY, [timed("nacht", 22, 26)]).timed;
    expect(night).toMatchObject({ start: 1320, end: 1440, continuesBefore: false, continuesAfter: true });
    const [morning] = layoutDay(DAY, [timed("nacht", -2, 2)]).timed;
    expect(morning).toMatchObject({ start: 0, end: 120, continuesBefore: true, continuesAfter: false });
    // Endet um Mitternacht: gehört nicht mehr zum Folgetag.
    expect(layoutDay(DAY, [timed("vortag", -2, 0)]).timed).toEqual([]);
    expect(layoutDay(DAY, [timed("heute", 22, 24)]).timed[0].continuesAfter).toBe(false);
  });

  it("zeigt Termine ohne Dauer eine Viertelstunde breit an ihrem Tag", () => {
    expect(layoutDay(DAY, [timed("punkt", 9, 9)]).timed[0]).toMatchObject({ start: 540, end: 555 });
    expect(layoutDay(DAY, [timed("mitternacht", 0, 0)]).timed[0]).toMatchObject({ start: 0, end: 15 });
    expect(layoutDay(DAY, [timed("spät", 23.95, 23.95)]).timed[0]).toMatchObject({ start: 1425, end: 1440 });
  });

  it("ordnet ganztägige Termine nach Datum zu, das Ende zählt nicht mit", () => {
    const allDay = (start: string, end: string) =>
      layoutDay(DAY, [
        visible({ isAllDay: true, start: `${start}T00:00:00Z`, end: `${end}T00:00:00Z` }),
      ]).allDay.length;
    expect(allDay("2026-12-22", "2026-12-23")).toBe(1);
    expect(allDay("2026-12-20", "2026-12-24")).toBe(1);
    expect(allDay("2026-12-21", "2026-12-22")).toBe(0);
    expect(allDay("2026-12-23", "2026-12-24")).toBe(0);
  });

  it("zeigt den mittleren Tag eines mehrtägigen Termins mit Uhrzeit als ganztägig", () => {
    const day = layoutDay(DAY, [timed("reise", -10, 34)]);
    expect(day.allDay.map((e) => e.event.id)).toEqual(["reise"]);
    expect(day.timed).toEqual([]);
  });
});

describe("hourWindow", () => {
  const window = (now: number | null, ...events: VisibleEvent[]) =>
    hourWindow([layoutDay(DAY, events)], 450, now);

  it("reicht ohne Ausreißer von der eingestellten Stunde bis 19 Uhr", () => {
    expect(window(null, timed("a", 9, 10))).toEqual({ from: 7, to: 19 });
  });

  it("wächst mit frühen und späten Terminen und mit jetzt", () => {
    expect(window(null, timed("a", 5.75, 6), timed("b", 19.5, 21))).toEqual({ from: 5, to: 21 });
    expect(window(21 * 60 + 50)).toEqual({ from: 7, to: 23 });
    expect(window(5 * 60)).toEqual({ from: 5, to: 19 });
    expect(window(1439)).toEqual({ from: 7, to: 24 });
  });

  it("zeigt von Terminen über Mitternacht nur den Anfang bzw. das Ende", () => {
    expect(window(null, timed("nachts", 20, 30))).toEqual({ from: 7, to: 21 });
    expect(window(null, timed("nachts", -4, 6))).toEqual({ from: 5, to: 19 });
  });
});

describe("Hilfen", () => {
  it("rechnet Minuten in Prozent um und begrenzt auf den Ausschnitt", () => {
    const window = { from: 7, to: 19 };
    expect(percentAt(13 * 60, window)).toBe(50);
    expect(percentAt(0, window)).toBe(0);
    expect(percentAt(1440, window)).toBe(100);
  });

  it("erweitert aufgezogene Zeiträume auf Viertelstunden, in beide Richtungen", () => {
    expect(snapRange(547, 601)).toEqual({ start: 540, end: 615 });
    expect(snapRange(601, 547)).toEqual({ start: 540, end: 615 });
    expect(snapRange(540, 540)).toEqual({ start: 540, end: 555 });
  });

  it("beginnt die Woche am eingestellten Tag", () => {
    expect(dayKey(startOfWeek(DAY, 1))).toBe("2026-12-21");
    expect(dayKey(startOfWeek(DAY, 0))).toBe("2026-12-20");
    expect(dayKey(startOfWeek(DAY, 6))).toBe("2026-12-19");
    expect(dayKey(shiftDays(new Date(2026, 11, 31), 1))).toBe("2027-01-01");
  });

  it("schreibt Uhrzeiten zweistellig", () => {
    expect(clockLabel(555)).toBe("09:15");
    expect(clockLabel(1440)).toBe("24:00");
  });
});

describe("placeSlips", () => {
  const slip = (id: string, hour: number) => ({ id, minute: hour * 60, from: "Ben", subject: "Plan" });
  const place = (...slips: ReturnType<typeof slip>[]) =>
    placeSlips(slips, { from: 7, to: 19 }, 120).map((s) => [s.id, s.left / 60, s.row]);

  it("stapelt, was sich überdeckt, und rückt am Rand nach links", () => {
    expect(place(slip("c", 18.5), slip("b", 10.5), slip("a", 10), slip("d", 12))).toEqual([
      ["a", 10, 0],
      ["b", 10.5, 1],
      ["d", 12, 0],
      ["c", 17, 0],
    ]);
  });

  it("erweitert den Ausschnitt um eingeplante Mails", () => {
    const day = layoutDay(DAY, []);
    expect(hourWindow([day], 7 * 60, null, [slip("a", 20.25)])).toEqual({ from: 7, to: 21 });
  });
});
