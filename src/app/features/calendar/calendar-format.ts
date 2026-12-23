import type { CalendarSummary, EventSummary, ResponseStatus } from "./calendar-api";

/**
 * Farben der Graph-Farbnamen (`calendarColor`). Kräftig genug für den Rand
 * eines Termins; Hintergrund und Schrift mischt `eventColors` daraus.
 */
const NAMED_COLORS: Record<string, string> = {
  lightBlue: "#3b7fd4",
  lightGreen: "#3f9b5a",
  lightOrange: "#e07a1f",
  lightGray: "#7a7f87",
  lightYellow: "#c49a12",
  lightTeal: "#1f9e9e",
  lightPink: "#d4568e",
  lightBrown: "#9a6b3f",
  lightRed: "#d64545",
};

/** Farbe für Kalender mit `auto`: die Akzentfarbe der App. */
export const DEFAULT_CALENDAR_COLOR = "var(--accent)";

const HEX = /^#[0-9a-f]{6}$/i;

/** Farbe eines Kalenders: eigene Farbe, sonst Farbname, sonst Akzentfarbe. */
export function calendarColor(calendar: Pick<CalendarSummary, "color" | "hexColor">): string {
  if (calendar.hexColor && HEX.test(calendar.hexColor)) {
    return calendar.hexColor;
  }
  return (calendar.color && NAMED_COLORS[calendar.color]) || DEFAULT_CALENDAR_COLOR;
}

/**
 * Füllung (`color`) und Schrift (`contrastColor`) eines Termins aus der
 * Kalenderfarbe, wie FullCalendar 7 sie erwartet. Die Mischung mit `--bg`
 * und `--text` passt sich hellem und dunklem Modus an. Ohne eigene Farbe gilt
 * der Ton der Auswahl: Der dunkle Akzent ergäbe mit `--bg` gemischt ein Grau,
 * das nach abgesagt aussieht.
 */
export function eventColors(color: string): { color: string; contrastColor: string } {
  if (color === DEFAULT_CALENDAR_COLOR) {
    return {
      color: "color-mix(in srgb, var(--accent) 10%, var(--selected-bg))",
      contrastColor: "var(--selected-fg)",
    };
  }
  return {
    color: `color-mix(in srgb, ${color} 20%, var(--bg))`,
    contrastColor: `color-mix(in srgb, ${color} 50%, var(--text))`,
  };
}

/** Eintrag für FullCalendar, ohne dessen Typen, damit er ohne FullCalendar testbar bleibt. */
export interface CalendarEntry {
  id: string;
  title: string;
  start: string;
  end: string;
  allDay: boolean;
  color: string;
  contrastColor: string;
  /** Klassen durch Leerzeichen getrennt, z. B. `dl-pending`. */
  className: string;
  /** Lässt sich im Raster ziehen; fehlt es, dann nicht. */
  editable?: boolean;
}

/** Eigene Termine in beschreibbaren Kalendern lassen sich ändern und löschen, abgesagte nicht. */
export function canChange(
  event: Pick<EventSummary, "isOrganizer" | "isCancelled">,
  calendar: Pick<CalendarSummary, "canEdit"> | null | undefined,
): boolean {
  return Boolean(calendar?.canEdit && event.isOrganizer && !event.isCancelled);
}

/** Kurzer Datumsteil `YYYY-MM-DD` einer UTC-Zeit des Kerns. */
function datePart(utc: string): string {
  return utc.slice(0, 10);
}

/**
 * Ein Termin als Eintrag für FullCalendar. Ganztägige Termine bekommen nur
 * Daten, damit sie in jeder Zeitzone auf ihren Tagen liegen; zeitgebundene
 * bleiben UTC und werden in der Ortszeit angezeigt.
 */
export function toCalendarEntry(event: EventSummary, color: string): CalendarEntry {
  return {
    id: event.id,
    title: eventTitle(event),
    start: event.isAllDay ? datePart(event.start) : event.start,
    end: event.isAllDay ? datePart(event.end) : event.end,
    allDay: event.isAllDay,
    ...eventColors(color),
    className: eventStateClasses(event).join(" "),
  };
}

/** Titel, wie er im Kalender steht. */
export function eventTitle(event: Pick<EventSummary, "subject" | "isCancelled">): string {
  const title = event.subject?.trim() || "(Ohne Titel)";
  return event.isCancelled ? `Abgesagt: ${title}` : title;
}

/** Klassen für den Zustand eines Termins; ihr Aussehen steht in `calendar-theme.css`. */
export function eventStateClasses(event: EventSummary): string[] {
  const classNames: string[] = [];
  if (event.isCancelled) {
    classNames.push("dl-cancelled");
  } else if (event.responseStatus === "declined") {
    classNames.push("dl-declined");
  } else if (isPendingInvitation(event)) {
    classNames.push("dl-pending");
  }
  if (event.showAs === "free") {
    classNames.push("dl-free");
  }
  if (event.isPending) {
    classNames.push("dl-saving");
  }
  return classNames;
}

/** Eine Einladung, auf die noch keine Antwort gegeben wurde. */
export function isPendingInvitation(event: Pick<EventSummary, "isOrganizer" | "responseStatus">) {
  return (
    !event.isOrganizer &&
    (event.responseStatus === "notResponded" || event.responseStatus === "none")
  );
}

/** Beschriftung einer Antwort auf eine Einladung. */
export function responseLabel(status: ResponseStatus | null): string {
  switch (status) {
    case "accepted":
      return "Zugesagt";
    case "tentativelyAccepted":
      return "Mit Vorbehalt";
    case "declined":
      return "Abgesagt";
    case "organizer":
      return "Organisiert";
    default:
      return "Ausstehend";
  }
}

const LOCALE = "de-DE";

/** Ortsdatum aus `YYYY-MM-DD`, ohne Umweg über UTC. */
function localDate(day: string): Date {
  const [y, m, d] = day.split("-").map(Number);
  return new Date(y, m - 1, d);
}

/**
 * Datum und Uhrzeit eines Termins in zwei Zeilen für den Detailbereich,
 * in der Zeitzone `timeZone` (Standard: die des Systems).
 */
export function describeWhen(
  event: Pick<EventSummary, "start" | "end" | "isAllDay">,
  timeZone?: string,
): { date: string; time: string } {
  const long: Intl.DateTimeFormatOptions = {
    weekday: "long",
    day: "numeric",
    month: "long",
    year: "numeric",
  };
  if (event.isAllDay) {
    const first = localDate(datePart(event.start));
    const last = localDate(datePart(event.end));
    last.setDate(last.getDate() - 1);
    const format = new Intl.DateTimeFormat(LOCALE, long);
    if (last <= first) {
      return { date: format.format(first), time: "Ganztägig" };
    }
    return { date: format.formatRange(first, last), time: "Ganztägig" };
  }
  const start = new Date(event.start);
  const end = new Date(event.end);
  const time = new Intl.DateTimeFormat(LOCALE, { hour: "2-digit", minute: "2-digit", timeZone });
  const day = new Intl.DateTimeFormat("en-CA", { dateStyle: "short", timeZone });
  // Endet ein Termin um Mitternacht, gehört er noch zum Vortag.
  const lastMoment = new Date(Math.max(start.getTime(), end.getTime() - 1));
  if (day.format(start) === day.format(lastMoment)) {
    return {
      date: new Intl.DateTimeFormat(LOCALE, { ...long, timeZone }).format(start),
      time: `${time.format(start)}–${time.format(end)} Uhr`,
    };
  }
  const withDay = new Intl.DateTimeFormat(LOCALE, {
    weekday: "short",
    day: "numeric",
    month: "short",
    hour: "2-digit",
    minute: "2-digit",
    timeZone,
  });
  return {
    date: `${withDay.format(start)} – ${withDay.format(end)}`,
    time: "Mehrtägig",
  };
}

/** Zeitzone des Systems mit Kurzname, etwa „Europe/Berlin (MEZ)“. */
export function timeZoneLabel(at: Date = new Date()): string {
  const zone = Intl.DateTimeFormat().resolvedOptions().timeZone;
  const short = new Intl.DateTimeFormat(LOCALE, { timeZoneName: "short" })
    .formatToParts(at)
    .find((p) => p.type === "timeZoneName")?.value;
  return short ? `${zone} (${short})` : zone;
}

/** Erinnerung in Worten, etwa „15 Minuten vorher“. */
export function describeReminder(minutes: number): string {
  if (minutes === 0) {
    return "Zu Beginn";
  }
  if (minutes % 1440 === 0) {
    const days = minutes / 1440;
    return days === 1 ? "1 Tag vorher" : `${days} Tage vorher`;
  }
  if (minutes % 60 === 0) {
    const hours = minutes / 60;
    return hours === 1 ? "1 Stunde vorher" : `${hours} Stunden vorher`;
  }
  return minutes === 1 ? "1 Minute vorher" : `${minutes} Minuten vorher`;
}
