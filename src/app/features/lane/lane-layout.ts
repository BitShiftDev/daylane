import { formatClock } from "../../texts/format";
import type { EventSummary } from "../calendar/calendar-api";
import type { VisibleEvent } from "../calendar/calendar-store";

/**
 * Rechnet Termine in Plätze auf der Zeitspur um. Alle Zeiten sind Minuten seit
 * Mitternacht nach der Uhr an der Wand; so liegt 9:00 Uhr auch an Tagen mit
 * Zeitumstellung an derselben Stelle.
 */

export const DAY_MINUTES = 24 * 60;
/** Schritt beim Aufziehen; so breit ist auch der kürzeste Termin. */
export const STEP_MINUTES = 15;

/** Bis zu dieser Dauer steht der Titel neben dem Block, wenn dort frei ist. */
const SHORT_MINUTES = 30;
/** So viel freie Zeit braucht ein Titel neben dem Block. */
export const BESIDE_MINUTES = 75;
/** Ende des gezeigten Tags, wenn nichts später liegt. */
const EVENING_HOUR = 19;

/** Ein Termin (oder sein Teil an diesem Tag) auf der Spur. */
export interface PlacedEvent extends VisibleEvent {
  start: number;
  end: number;
  /** Begann schon am Vortag bzw. geht am nächsten Tag weiter. */
  continuesBefore: boolean;
  continuesAfter: boolean;
  /** Reihe unter gleichzeitigen Terminen, von oben, und wie viele es sind. */
  row: number;
  rows: number;
  /** Der Titel passt nicht in den Block, aber rechts daneben. */
  beside: boolean;
}

export interface LaneDay {
  /** `YYYY-MM-DD` in Ortszeit. */
  key: string;
  date: Date;
  allDay: VisibleEvent[];
  timed: PlacedEvent[];
  /** Größte Zahl gleichzeitiger Termine, mindestens 1; bestimmt die Höhe. */
  rows: number;
}

/** Eine eingeplante Mail auf der Spur; `id` ist die Mail-ID. */
export interface LaneSlip {
  id: string;
  /** Minuten seit Mitternacht. */
  minute: number;
  from: string;
  subject: string;
}

/** Gezeigter Ausschnitt des Tags in vollen Stunden, `to` ausschließlich. */
export interface HourWindow {
  from: number;
  to: number;
}

export function startOfDay(date: Date): Date {
  return new Date(date.getFullYear(), date.getMonth(), date.getDate());
}

/** Tag plus `days`; rechnet im Kalender, nicht in 24 Stunden. */
export function shiftDays(date: Date, days: number): Date {
  return new Date(date.getFullYear(), date.getMonth(), date.getDate() + days);
}

/** Erster Tag der Woche von `date`; `firstDay` wie `Date.getDay()`. */
export function startOfWeek(date: Date, firstDay: number): Date {
  return shiftDays(date, -((date.getDay() - firstDay + 7) % 7));
}

/** `YYYY-MM-DD` in Ortszeit. */
export function dayKey(date: Date): string {
  const pad = (n: number, width = 2) => String(n).padStart(width, "0");
  return `${pad(date.getFullYear(), 4)}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;
}

export function minuteOfDay(date: Date): number {
  return date.getHours() * 60 + date.getMinutes();
}

/** Zeitpunkt der Minute `minute` am Tag `day`; 1440 ist Mitternacht danach. */
export function atMinute(day: Date, minute: number): Date {
  return new Date(day.getFullYear(), day.getMonth(), day.getDate(), 0, minute);
}

/** Verteilt die Termine, die `date` berühren, auf ganztägig und Spur. */
export function layoutDay(date: Date, events: readonly VisibleEvent[]): LaneDay {
  const key = dayKey(date);
  const allDay: VisibleEvent[] = [];
  const timed: PlacedEvent[] = [];
  for (const item of events) {
    if (item.event.isAllDay) {
      if (coversDay(item.event, key)) {
        allDay.push(item);
      }
      continue;
    }
    const segment = segmentOf(item, date);
    if (segment?.continuesBefore && segment.continuesAfter) {
      allDay.push(item);
    } else if (segment) {
      timed.push(segment);
    }
  }
  timed.sort((a, b) => a.start - b.start || b.end - a.end);
  stackOverlaps(timed);
  return { key, date, allDay, timed, rows: Math.max(1, ...timed.map((e) => e.rows)) };
}

/** Bei ganztägigen Terminen zählt nur der Datumsteil; das Ende gehört nicht dazu. */
function coversDay(event: EventSummary, key: string): boolean {
  const first = event.start.slice(0, 10);
  return first === key || (first < key && key < event.end.slice(0, 10));
}

function segmentOf(item: VisibleEvent, date: Date): PlacedEvent | null {
  const from = startOfDay(date);
  const until = shiftDays(date, 1);
  const eventStart = new Date(item.event.start);
  const eventEnd = new Date(item.event.end);
  // Ohne Dauer zählt der Termin zu dem Tag, an dem er beginnt.
  if (eventStart >= until || eventEnd < from || (eventEnd <= from && eventStart < from)) {
    return null;
  }
  const continuesBefore = eventStart < from;
  const continuesAfter = eventEnd > until;
  const start = Math.min(
    continuesBefore ? 0 : minuteOfDay(eventStart),
    DAY_MINUTES - STEP_MINUTES,
  );
  const end = eventEnd >= until ? DAY_MINUTES : minuteOfDay(eventEnd);
  return {
    ...item,
    start,
    end: Math.max(end, start + STEP_MINUTES),
    continuesBefore,
    continuesAfter,
    row: 0,
    rows: 1,
    beside: false,
  };
}

/** Gleichzeitige Termine untereinander; `timed` ist nach Beginn sortiert. */
function stackOverlaps(timed: PlacedEvent[]): void {
  const groups: PlacedEvent[][] = [];
  let groupEnd = -1;
  for (const event of timed) {
    if (event.start >= groupEnd) {
      groups.push([]);
    }
    groups.at(-1)!.push(event);
    groupEnd = Math.max(groupEnd, event.end);
  }
  groups.forEach((group, i) => stackGroup(group, groups[i + 1]?.[0].start ?? DAY_MINUTES));
}

/**
 * Verteilt eine Gruppe auf Reihen. Kurze Termine halten ihre Reihe auch für
 * den Titel rechts daneben frei; `nextStart` ist der Beginn der nächsten Gruppe.
 */
function stackGroup(group: PlacedEvent[], nextStart: number): void {
  const limit = Math.min(nextStart, EVENING_HOUR * 60);
  const rowEnds: number[] = [];
  for (const event of group) {
    const titleEnd = event.end + BESIDE_MINUTES;
    event.beside = event.end - event.start <= SHORT_MINUTES && titleEnd <= limit;
    const free = rowEnds.findIndex((end) => end <= event.start);
    event.row = free === -1 ? rowEnds.length : free;
    rowEnds[event.row] = event.beside ? titleEnd : event.end;
  }
  group.forEach((event) => (event.rows = rowEnds.length));
}

/**
 * Verteilt Zettel unter den Terminen auf Reihen. Jeder braucht `span` Minuten
 * Breite; am rechten Rand rückt er dafür nach links. `left` ist seine linke
 * Kante in Minuten.
 */
export function placeSlips(
  slips: readonly LaneSlip[],
  window: HourWindow,
  span: number,
): (LaneSlip & { left: number; row: number })[] {
  const rowEnds: number[] = [];
  return [...slips]
    .sort((a, b) => a.minute - b.minute)
    .map((slip) => {
      const left = Math.max(window.from * 60, Math.min(slip.minute, window.to * 60 - span));
      const free = rowEnds.findIndex((end) => end <= left);
      const row = free === -1 ? rowEnds.length : free;
      rowEnds[row] = left + span;
      return { ...slip, left, row };
    });
}

/**
 * Ausschnitt für alle `days` zusammen: ab der eingestellten Stunde bis 19 Uhr,
 * erweitert um frühere und spätere Termine, eingeplante Mails (`slips`) und um
 * `now`. Was nur über
 * Mitternacht hinweg läuft, erweitert ihn nicht bis Mitternacht.
 */
export function hourWindow(
  days: readonly LaneDay[],
  dayStartMinutes: number,
  now: number | null,
  slips: readonly LaneSlip[] = [],
): HourWindow {
  const from = Math.min(Math.floor(dayStartMinutes / 60), EVENING_HOUR - 1);
  const points = days.flatMap((day) =>
    day.timed.flatMap((e) => [
      ...(e.continuesBefore ? [] : [e.start]),
      ...(e.continuesAfter ? [] : [e.end]),
      // Vom angeschnittenen Rand bleibt eine Stunde sichtbar.
      ...(e.continuesBefore ? [Math.max(0, e.end - 60)] : []),
      ...(e.continuesAfter ? [Math.min(DAY_MINUTES, e.start + 60)] : []),
    ]),
  );
  for (const { minute } of slips) {
    points.push(minute, Math.min(DAY_MINUTES, minute + STEP_MINUTES));
  }
  if (now !== null) {
    points.push(now, Math.min(DAY_MINUTES, now + STEP_MINUTES));
  }
  return {
    from: Math.min(from, ...points.map((p) => Math.floor(p / 60))),
    to: Math.max(EVENING_HOUR, ...points.map((p) => Math.ceil(p / 60))),
  };
}

/** Stelle von `minute` im Ausschnitt in Prozent, auf den Rand begrenzt. */
export function percentAt(minute: number, window: HourWindow): number {
  const share = (minute - window.from * 60) / ((window.to - window.from) * 60);
  return Math.min(1, Math.max(0, share)) * 100;
}

/** Aufgezogener Zeitraum zwischen zwei Minuten, auf Viertelstunden erweitert. */
export function snapRange(a: number, b: number): { start: number; end: number } {
  const start = Math.floor(Math.min(a, b) / STEP_MINUTES) * STEP_MINUTES;
  const end = Math.ceil(Math.max(a, b) / STEP_MINUTES) * STEP_MINUTES;
  return { start, end: Math.max(end, start + STEP_MINUTES) };
}

/** Minute als Uhrzeit zum Lesen, etwa `09:15` oder `9:15 AM`; 1440 ist `24:00`. */
export const clockLabel = formatClock;

/** Minute als Wert für `<input type="time">`, in jeder Sprache `09:15`. */
export function clockValue(minute: number): string {
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${pad(Math.floor(minute / 60))}:${pad(minute % 60)}`;
}
