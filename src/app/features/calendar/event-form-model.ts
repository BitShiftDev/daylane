import { dateFormat, formatList } from "../../texts/format";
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

interface Option<T> {
  value: T;
  label: string;
}

const SHOW_AS: readonly EventFormModel["showAs"][] = ["busy", "tentative", "free", "oof", "workingElsewhere"];

export function showAsOptions(): Option<EventFormModel["showAs"]>[] {
  return SHOW_AS.map((value) => ({ value, label: texts.calendar.showAs[value] }));
}

export function reminderOptions(): Option<string>[] {
  const t = texts.common.reminder;
  return [
    { value: "none", label: t.none },
    { value: "0", label: t.atStart },
    { value: "5", label: t.minutes(5) },
    { value: "15", label: t.minutes(15) },
    { value: "30", label: t.minutes(30) },
    { value: "60", label: t.hours(1) },
    { value: "120", label: t.hours(2) },
    { value: "1440", label: t.days(1) },
    { value: "10080", label: t.weeks(1) },
  ];
}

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

/** Wochentage zur Auswahl, Montag zuerst; `short` sind zwei Buchstaben. */
export function weekdayOptions(): (Option<Weekday> & { short: string })[] {
  const [short, long] = (["short", "long"] as const).map((weekday) => dateFormat({ weekday }));
  return WEEKDAYS.map((value, i) => {
    // Der 1. Januar 2024 war ein Montag.
    const day = new Date(2024, 0, 1 + i);
    return { value, label: long.format(day), short: short.format(day).slice(0, 2) };
  });
}

const REPEAT_ENDS: readonly RepeatEnd[] = ["never", "until", "count"];

export function repeatEndOptions(): Option<RepeatEnd>[] {
  return REPEAT_ENDS.map((value) => ({ value, label: texts.calendar.series.ends[value] }));
}

/** Datum `YYYY-MM-DD` in Worten; `null`, wenn es unvollständig ist. */
function inWords(date: string, options: Intl.DateTimeFormatOptions): string | null {
  const day = new Date(`${date}T00:00:00Z`);
  return Number.isNaN(day.getTime()) ? null : dateFormat({ ...options, timeZone: "UTC" }).format(day);
}

/** Tag im Monat und im Jahr, an dem sich ein Termin ab `startDate` wiederholt. */
function repeatDay(startDate: string): { dayOfMonth: number | null; date: string | null } {
  const date = inWords(startDate, { day: "numeric", month: "long" });
  return { dayOfMonth: date === null ? null : Number(startDate.slice(-2)), date };
}

/** Wahlmöglichkeiten der Wiederholung, beschrieben nach dem ersten Tag. */
export function repeatOptions(startDate: string): Option<EventFormModel["repeat"]>[] {
  const t = texts.calendar.series;
  const { dayOfMonth, date } = repeatDay(startDate);
  return [
    { value: "none", label: t.none },
    { value: "daily", label: t.daily },
    { value: "weekly", label: t.weekly },
    { value: "monthly", label: t.monthly(dayOfMonth) },
    { value: "yearly", label: t.yearly(date) },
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

/** Die Serie in Worten, etwa „Alle 2 Wochen am Montag und Mittwoch, 10 Termine“. */
export function describeSeries(model: EventFormModel): string | null {
  const { repeat, repeatInterval, repeatEnd } = model;
  if (repeat === "none" || !repeatInterval) {
    return null;
  }
  const { dayOfMonth, date } = repeatDay(model.startDate);
  const days = seriesDays(model);
  const names = weekdayOptions().filter((o) => days.includes(o.value)).map((o) => o.label);
  return texts.calendar.series.describe({
    kind: repeat,
    interval: repeatInterval,
    weekdays: repeat === "weekly" && names.length > 0 ? formatList(names) : null,
    dayOfMonth: repeat === "monthly" ? dayOfMonth : null,
    date: repeat === "yearly" ? date : null,
    count: (repeatEnd === "count" && model.repeatCount) || null,
    until:
      repeatEnd === "until"
        ? inWords(model.repeatUntil, { day: "numeric", month: "long", year: "numeric" })
        : null,
  });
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
    return texts.calendar.form.timeMissing;
  }
  if (model.allDay ? times.end <= times.start : times.end < times.start) {
    return texts.calendar.form.endBeforeStart;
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
