import { texts } from "../../texts/texts";
import type { MessageBody, Recipient } from "../mail/mail-api";
import { formatRecipients, parseRecipients } from "../mail/recipients";
import { WEEKDAYS } from "./calendar-api";
import type { AttendeeInput, EventInput, Recurrence, ShowAs, Weekday } from "./calendar-api";
import type { EventEditor } from "./calendar-store";
import { addDays, splitWall, toCoreUtc, toWall, wallToUtc } from "./calendar-time";

/** Ende einer Serie: nie, an einem Tag oder nach einer Zahl von Terminen. */
export type RepeatEnd = "never" | "until" | "count";

/** Größter Abstand und meiste Termine einer Serie, wie im Kern. */
export const MAX_INTERVAL = 99;
export const MAX_COUNT = 999;

/** Werte des Termin-Formulars. */
export interface EventFormModel {
  subject: string;
  calendarId: string;
  allDay: boolean;
  /** `YYYY-MM-DD` */
  startDate: string;
  /** `HH:MM`; bei ganztägigen Terminen ohne Bedeutung. */
  startTime: string;
  /** Letzter Tag, bei ganztägigen Terminen einschließlich. */
  endDate: string;
  endTime: string;
  location: string;
  /** Empfängerzeilen wie im Mailformular. */
  required: string;
  optional: string;
  showAs: Exclude<ShowAs, "unknown">;
  isPrivate: boolean;
  /** Minuten vor Beginn oder `none`. */
  reminder: string;
  repeat: "none" | Recurrence["kind"];
  /** Jeder wievielte Tag, jede wievielte Woche usw.; `null` bei leerem Feld. */
  repeatInterval: number | null;
  /** Wochentage zusätzlich zu dem des ersten Termins, der immer dazugehört. */
  repeatDays: Weekday[];
  repeatEnd: RepeatEnd;
  /** Letzter Tag der Serie `YYYY-MM-DD`, wenn sie an einem Tag endet. */
  repeatUntil: string;
  /** Zahl der Termine, wenn die Serie danach endet; `null` bei leerem Feld. */
  repeatCount: number | null;
  /** Als Teams-Besprechung. */
  online: boolean;
  /** HTML aus dem Editor. */
  body: string;
}

export const SHOW_AS_OPTIONS: { value: EventFormModel["showAs"]; label: string }[] = [
  { value: "busy", label: "Beschäftigt" },
  { value: "tentative", label: "Mit Vorbehalt" },
  { value: "free", label: "Frei" },
  { value: "oof", label: "Abwesend" },
  { value: "workingElsewhere", label: "An anderem Ort tätig" },
];

const REMINDER = texts.common.reminder;

export const REMINDER_OPTIONS: { value: string; label: string }[] = [
  { value: "none", label: REMINDER.none },
  { value: "0", label: REMINDER.atStart },
  { value: "5", label: REMINDER.minutes(5) },
  { value: "15", label: REMINDER.minutes(15) },
  { value: "30", label: REMINDER.minutes(30) },
  { value: "60", label: REMINDER.hours(1) },
  { value: "120", label: REMINDER.hours(2) },
  { value: "1440", label: REMINDER.days(1) },
  { value: "10080", label: REMINDER.weeks(1) },
];

/** Erinnerungen neuer Termine in Minuten vorher; `null` ohne Erinnerung. */
export interface ReminderDefaults {
  reminder: number | null;
  allDayReminder: number | null;
}

/** Vorgaben wie in Outlook: 15 Minuten vorher, ganztägig am Vortag; einstellbar. */
export const DEFAULT_REMINDERS: ReminderDefaults = { reminder: 15, allDayReminder: 1440 };

/** Erinnerung als Wert der Auswahl im Formular. */
export function reminderValue(minutes: number | null | undefined): string {
  return minutes === null || minutes === undefined ? "none" : String(minutes);
}

/** Wochentage zur Auswahl, Montag zuerst. */
export const WEEKDAY_OPTIONS: { value: Weekday; short: string; label: string }[] = [
  { value: "monday", short: "Mo", label: "Montag" },
  { value: "tuesday", short: "Di", label: "Dienstag" },
  { value: "wednesday", short: "Mi", label: "Mittwoch" },
  { value: "thursday", short: "Do", label: "Donnerstag" },
  { value: "friday", short: "Fr", label: "Freitag" },
  { value: "saturday", short: "Sa", label: "Samstag" },
  { value: "sunday", short: "So", label: "Sonntag" },
];

export const REPEAT_END_OPTIONS: { value: RepeatEnd; label: string }[] = [
  { value: "never", label: "Nie" },
  { value: "until", label: "An einem Tag" },
  { value: "count", label: "Nach einer Anzahl" },
];

const MONTHS = [
  "Januar", "Februar", "März", "April", "Mai", "Juni",
  "Juli", "August", "September", "Oktober", "November", "Dezember",
];

/** Wahlmöglichkeiten der Wiederholung, beschrieben nach dem ersten Tag. */
export function repeatOptions(startDate: string): { value: EventFormModel["repeat"]; label: string }[] {
  const [y, m, d] = startDate.split("-").map(Number);
  const valid = Boolean(y && m && d);
  return [
    { value: "none", label: "Keine" },
    { value: "daily", label: "Täglich" },
    { value: "weekly", label: "Wöchentlich" },
    { value: "monthly", label: valid ? `Monatlich am ${d}.` : "Monatlich" },
    { value: "yearly", label: valid ? `Jährlich am ${d}. ${MONTHS[m - 1]}` : "Jährlich" },
  ];
}

/** Wochentag eines Datums `YYYY-MM-DD`; `null`, wenn es unvollständig ist. */
export function weekdayOf(date: string): Weekday | null {
  const day = new Date(`${date}T00:00:00Z`).getUTCDay();
  return Number.isNaN(day) ? null : WEEKDAYS[(day + 6) % 7];
}

/** Wochentage der Serie, samt dem des ersten Termins, Montag zuerst. */
export function seriesDays(model: Pick<EventFormModel, "startDate" | "repeatDays">): Weekday[] {
  const first = weekdayOf(model.startDate);
  return WEEKDAYS.filter((day) => day === first || model.repeatDays.includes(day));
}

/** Einheiten des Abstands: „jeden Tag“, „alle 2 Tage“. */
export const REPEAT_UNITS: Record<Recurrence["kind"], { every: string; plural: string }> = {
  daily: { every: "Jeden Tag", plural: "Tage" },
  weekly: { every: "Jede Woche", plural: "Wochen" },
  monthly: { every: "Jeden Monat", plural: "Monate" },
  yearly: { every: "Jedes Jahr", plural: "Jahre" },
};

/** Die Serie in Worten, etwa „Alle 2 Wochen am Montag und Mittwoch, 10 Termine“. */
export function describeSeries(model: EventFormModel): string | null {
  if (model.repeat === "none" || !model.repeatInterval) {
    return null;
  }
  const unit = REPEAT_UNITS[model.repeat];
  let text = model.repeatInterval === 1 ? unit.every : `Alle ${model.repeatInterval} ${unit.plural}`;
  const [, month, day] = model.startDate.split("-").map(Number);
  if (model.repeat === "weekly") {
    const names = seriesDays(model).map((d) => WEEKDAY_OPTIONS.find((o) => o.value === d)!.label);
    if (names.length > 0) {
      const last = names.pop()!;
      text += ` am ${names.length > 0 ? `${names.join(", ")} und ` : ""}${last}`;
    }
  } else if (day && model.repeat === "monthly") {
    text += ` am ${day}.`;
  } else if (day && month && model.repeat === "yearly") {
    text += ` am ${day}. ${MONTHS[month - 1]}`;
  }
  if (model.repeatEnd === "count" && model.repeatCount) {
    text += `, ${model.repeatCount} ${model.repeatCount === 1 ? "Termin" : "Termine"}`;
  } else if (model.repeatEnd === "until" && model.repeatUntil) {
    const [y, m, d] = model.repeatUntil.split("-").map(Number);
    text += `, bis ${d}. ${MONTHS[m - 1]} ${y}`;
  }
  return text;
}

/** Text einer Beschreibung als HTML für den Editor. */
export function bodyToHtml(body: MessageBody | null): string {
  if (!body || !body.content.trim()) {
    return "";
  }
  if (body.contentType === "html") {
    return body.content;
  }
  const escape = (s: string) =>
    s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
  return body.content
    .split(/\r?\n\r?\n/)
    .map((paragraph) => `<p>${escape(paragraph).replaceAll(/\r?\n/g, "<br>")}</p>`)
    .join("");
}

/** Nächste volle Stunde nach `now`, als Vorschlag für einen neuen Termin. */
export function nextFullHour(now: Date = new Date()): Date {
  const next = new Date(now);
  next.setMinutes(0, 0, 0);
  next.setHours(next.getHours() + 1);
  return next;
}

/** Vorgaben der Wiederholung: keine; die übrigen Werte gelten, sobald jemand eine wählt. */
const NO_REPEAT = {
  repeat: "none",
  repeatInterval: 1,
  repeatDays: [],
  repeatEnd: "never",
  repeatUntil: "",
  repeatCount: 10,
} satisfies Partial<EventFormModel>;

/** Werte, mit denen das Formular beginnt. */
export function initialModel(
  editor: EventEditor,
  defaultCalendarId: string,
  timeZone: string,
  reminders: ReminderDefaults = DEFAULT_REMINDERS,
): EventFormModel {
  if (editor.mode === "create") {
    const start = splitWall(editor.start, timeZone);
    const end = splitWall(editor.end, timeZone);
    return {
      subject: "",
      calendarId: defaultCalendarId,
      allDay: editor.allDay,
      startDate: start.date,
      startTime: editor.allDay ? "09:00" : start.time,
      // FullCalendar meldet das Ende ganztägiger Auswahl ausschließlich.
      endDate: editor.allDay ? addDays(end.date, -1) : end.date,
      endTime: editor.allDay ? "09:30" : end.time,
      location: "",
      required: "",
      optional: "",
      showAs: editor.allDay ? "free" : "busy",
      isPrivate: false,
      reminder: reminderValue(editor.allDay ? reminders.allDayReminder : reminders.reminder),
      ...NO_REPEAT,
      online: false,
      body: "",
    };
  }

  const { event, detail } = editor;
  let startDate: string;
  let startTime = "09:00";
  let endDate: string;
  let endTime = "09:30";
  if (event.isAllDay) {
    startDate = event.start.slice(0, 10);
    endDate = addDays(event.end.slice(0, 10), -1);
  } else {
    ({ date: startDate, time: startTime } = splitWall(new Date(event.start), timeZone));
    ({ date: endDate, time: endTime } = splitWall(new Date(event.end), timeZone));
  }
  const organizer = detail?.organizer?.address?.toLowerCase();
  const people = (detail?.attendees ?? []).filter(
    (a) => a.kind !== "resource" && a.address && a.address.toLowerCase() !== organizer,
  );
  const line = (optional: boolean): string =>
    formatRecipients(
      people
        .filter((a) => (a.kind === "optional") === optional)
        .map((a): Recipient => ({ name: a.name, address: a.address })),
    );
  const reminder = detail?.reminderMinutes;
  return {
    subject: event.subject ?? "",
    calendarId: event.calendarId,
    allDay: event.isAllDay,
    startDate,
    startTime,
    endDate,
    endTime,
    location: event.location ?? "",
    required: line(false),
    optional: line(true),
    showAs: event.showAs && event.showAs !== "unknown" ? event.showAs : "busy",
    isPrivate: event.isPrivate,
    reminder: reminderValue(reminder),
    ...NO_REPEAT,
    online: event.isOnlineMeeting,
    body: detail?.ownHtml ?? bodyToHtml(detail?.body ?? null),
  };
}

/** Beginn und Ende des Formulars als Zeitpunkte; `null`, wenn unvollständig. */
export function formTimes(
  model: EventFormModel,
  timeZone: string,
): { start: Date; end: Date } | null {
  if (model.allDay) {
    const start = wallToUtc(model.startDate, "00:00", "UTC");
    const end = wallToUtc(model.endDate, "00:00", "UTC");
    return start && end ? { start, end: new Date(end.getTime() + 86_400_000) } : null;
  }
  const start = wallToUtc(model.startDate, model.startTime, timeZone);
  const end = wallToUtc(model.endDate, model.endTime, timeZone);
  return start && end ? { start, end } : null;
}

/** Fehlertext, wenn das Ende vor dem Beginn liegt. */
export function timeError(model: EventFormModel, timeZone: string): string | undefined {
  const times = formTimes(model, timeZone);
  if (!times) {
    return "Bitte Datum und Uhrzeit vollständig angeben.";
  }
  if (model.allDay ? times.end <= times.start : times.end < times.start) {
    return "Das Ende liegt vor dem Beginn.";
  }
  return undefined;
}

function attendees(model: EventFormModel): AttendeeInput[] {
  const seen = new Set<string>();
  const list: AttendeeInput[] = [];
  for (const [line, optional] of [
    [model.required, false],
    [model.optional, true],
  ] as const) {
    for (const r of parseRecipients(line).recipients) {
      const key = r.address!.toLowerCase();
      if (!seen.has(key)) {
        seen.add(key);
        list.push({ name: r.name, address: r.address!, optional });
      }
    }
  }
  return list;
}

/**
 * Eingabe für den Kern. `initialBody` ist die Beschreibung beim Öffnen; ist
 * sie unverändert, geht beim Ändern keine Beschreibung mit, damit Formatierung,
 * die der Editor nicht kennt, beim Anbieter erhalten bleibt.
 */
export function toEventInput(
  model: EventFormModel,
  timeZone: string,
  mode: "create" | "edit",
  initialBody = "",
): EventInput | null {
  const times = formTimes(model, timeZone);
  if (!times) {
    return null;
  }
  const allDayEnd = addDays(model.endDate, 1);
  const start = model.allDay ? `${model.startDate}T00:00:00` : toWall(times.start, timeZone);
  const end = model.allDay ? `${allDayEnd}T00:00:00` : toWall(times.end, timeZone);
  const reminder = model.reminder === "none" ? null : Number(model.reminder);
  const recurrence: Recurrence | null =
    mode === "create" && model.repeat !== "none"
      ? {
          kind: model.repeat,
          interval: model.repeatInterval ?? 1,
          weekdays: model.repeat === "weekly" ? seriesDays(model) : [],
          until: model.repeatEnd === "until" ? model.repeatUntil || null : null,
          count: model.repeatEnd === "count" ? model.repeatCount : null,
        }
      : null;
  let bodyHtml: string | null = model.body;
  if (mode === "edit" && model.body === initialBody) {
    bodyHtml = null;
  }
  return {
    calendarId: mode === "create" ? model.calendarId || null : null,
    subject: model.subject.trim(),
    isAllDay: model.allDay,
    start,
    end,
    startUtc: model.allDay ? `${model.startDate}T00:00:00Z` : toCoreUtc(times.start),
    endUtc: model.allDay ? `${allDayEnd}T00:00:00Z` : toCoreUtc(times.end),
    timeZone,
    location: model.location.trim(),
    bodyHtml,
    attendees: attendees(model),
    showAs: model.showAs,
    isPrivate: model.isPrivate,
    reminderMinutes: Number.isFinite(reminder) ? reminder : null,
    recurrence,
    isOnlineMeeting: model.online,
  };
}
