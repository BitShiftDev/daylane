import { dayKey, shiftDays } from "./lane-layout";

const DAY: Intl.DateTimeFormatOptions = { weekday: "long", day: "numeric", month: "long" };
const WEEK: Intl.DateTimeFormatOptions = { day: "numeric", month: "long" };

/** Überschrift eines Tags: „Heute“, „Morgen“, „Gestern“ oder das Datum. */
export function dayTitle(day: Date, today: Date): string {
  const key = dayKey(day);
  for (const [label, offset] of [["Heute", 0], ["Morgen", 1], ["Gestern", -1]] as const) {
    if (key === dayKey(shiftDays(today, offset))) {
      return label;
    }
  }
  return format(DAY, day, today).format(day);
}

/** Überschrift einer Woche, etwa „21.–27. Dezember“. */
export function weekTitle(first: Date, last: Date, today: Date): string {
  const spansYears = first.getFullYear() !== last.getFullYear();
  return format(WEEK, spansYears ? null : first, today).formatRange(first, last);
}

/** Das Jahr steht nur dabei, wenn es nicht das laufende ist. */
function format(
  options: Intl.DateTimeFormatOptions,
  day: Date | null,
  today: Date,
): Intl.DateTimeFormat {
  const thisYear = day?.getFullYear() === today.getFullYear();
  return new Intl.DateTimeFormat("de-DE", thisYear ? options : { ...options, year: "numeric" });
}
