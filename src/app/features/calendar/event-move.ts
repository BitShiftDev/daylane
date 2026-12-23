import type { Attendee, EventDetail, EventInput, EventSummary } from "./calendar-api";
import { addDays, splitWall, systemTimeZone, toCoreUtc, toWall } from "./calendar-time";

/** Platz eines Termins im Format des Kerns, wie in `EventSummary`. */
export type EventTimes = Pick<EventSummary, "start" | "end" | "isAllDay">;

const HOUR_MS = 3_600_000;

/**
 * Platz, an dem ein Termin im Raster losgelassen wurde. Wechselt er zwischen
 * „Ganztägig“ und einer Uhrzeit, kennt FullCalendar kein Ende; dann gilt ein
 * Tag bzw. eine Stunde.
 */
export function droppedTimes(
  start: Date,
  end: Date | null,
  isAllDay: boolean,
  timeZone: string = systemTimeZone(),
): EventTimes {
  if (isAllDay) {
    const first = splitWall(start, timeZone).date;
    const after = end ? splitWall(end, timeZone).date : addDays(first, 1);
    return { start: `${first}T00:00:00Z`, end: `${after}T00:00:00Z`, isAllDay };
  }
  return {
    start: toCoreUtc(start),
    end: toCoreUtc(end ?? new Date(start.getTime() + HOUR_MS)),
    isAllDay,
  };
}

export function sameTimes(a: EventTimes, b: EventTimes): boolean {
  return a.start === b.start && a.end === b.end && a.isAllDay === b.isAllDay;
}

/** Eine ganze Serie kann nur Uhrzeit und Dauer ändern, nicht den Tag. */
export function fitsSeries(
  from: EventTimes,
  to: EventTimes,
  timeZone: string = systemTimeZone(),
): boolean {
  const day = (t: EventTimes) => splitWall(new Date(t.start), timeZone).date;
  return !from.isAllDay && !to.isAllDay && day(from) === day(to);
}

/** Wer außer dem Organisator dabei ist, getrennt nach Menschen und gebuchten Räumen oder Geräten. */
export function invited(detail: EventDetail): { people: Attendee[]; rooms: Attendee[] } {
  const organizer = detail.organizer?.address?.toLowerCase();
  const others = detail.attendees.filter(
    (a) => !organizer || a.address?.toLowerCase() !== organizer,
  );
  return {
    people: others.filter((a) => a.kind !== "resource"),
    rooms: others.filter((a) => a.kind === "resource"),
  };
}

/** Eingabe für den Kern, die nur den Platz des Termins ändert. */
export function moveInput(
  event: EventSummary,
  detail: EventDetail,
  times: EventTimes,
  timeZone: string = systemTimeZone(),
): EventInput {
  const wall = (utc: string) => (times.isAllDay ? utc.slice(0, 19) : toWall(new Date(utc), timeZone));
  return {
    calendarId: null,
    subject: event.subject ?? "",
    isAllDay: times.isAllDay,
    start: wall(times.start),
    end: wall(times.end),
    startUtc: times.start,
    endUtc: times.end,
    timeZone,
    location: event.location ?? "",
    bodyHtml: null,
    attendees: invited(detail).people.flatMap((a) =>
      a.address ? [{ name: a.name, address: a.address, optional: a.kind === "optional" }] : [],
    ),
    showAs: event.showAs && event.showAs !== "unknown" ? event.showAs : "busy",
    isPrivate: event.isPrivate,
    reminderMinutes: detail.reminderMinutes,
    recurrence: null,
    isOnlineMeeting: event.isOnlineMeeting,
  };
}
