import { dateFormat } from "../../texts/format";
import { texts } from "../../texts/texts";
import { dayKey, shiftDays } from "./lane-layout";

const DAY: Intl.DateTimeFormatOptions = { weekday: "long", day: "numeric", month: "long" };
const WEEK: Intl.DateTimeFormatOptions = { day: "numeric", month: "long" };

/** Überschrift eines Tags: „Heute“, „Morgen“, „Gestern“ oder das Datum. */
export function dayTitle(day: Date, today: Date): string {
  const key = dayKey(day);
  const { today: now, tomorrow } = texts.common;
  const near = [[now, 0], [tomorrow, 1], [texts.mail.list.yesterday, -1]] as const;
  for (const [label, offset] of near) {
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

/** Überschrift eines Monats, etwa „Dezember 2026“. */
export function monthTitle(day: Date): string {
  return dateFormat({ month: "long", year: "numeric" }).format(day);
}

/** Das Jahr steht nur dabei, wenn es nicht das laufende ist. */
function format(
  options: Intl.DateTimeFormatOptions,
  day: Date | null,
  today: Date,
): Intl.DateTimeFormat {
  const thisYear = day?.getFullYear() === today.getFullYear();
  return dateFormat(thisYear ? options : { ...options, year: "numeric" });
}
