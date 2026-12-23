import type { BusyTime, EventSummary } from "./calendar-api";

/** Ob der Termin Zeit belegt; Abgesagtes, Abgelehntes und „Frei“ tut es nicht. */
export function takesTime(event: EventSummary): boolean {
  return (
    !event.isCancelled &&
    event.responseStatus !== "declined" &&
    event.showAs !== "free" &&
    event.showAs !== "workingElsewhere"
  );
}

/** Belegte Zeiten aus eigenen Terminen, so wie der Anbieter die von anderen nennt. */
export function busyTimes(events: readonly EventSummary[]): BusyTime[] {
  return events.filter(takesTime).map((event) => ({
    start: event.isAllDay ? localMidnight(event.start) : event.start,
    end: event.isAllDay ? localMidnight(event.end) : event.end,
    status: event.showAs === "tentative" || event.showAs === "oof" ? event.showAs : "busy",
  }));
}

/** Ganztägige stehen auf Mitternacht in UTC, gemeint ist aber der Tag in Ortszeit. */
function localMidnight(utc: string): string {
  return new Date(`${utc.slice(0, 10)}T00:00:00`).toISOString();
}
