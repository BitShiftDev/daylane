import { dateFormat } from "../../texts/format";
import { texts } from "../../texts/texts";
import { dayKey, shiftDays } from "./lane-layout";

/** „Heute“, „Morgen“, in den nächsten Tagen „Montag“, sonst „4. Januar“. */
export function dayName(day: Date, today: Date): string {
  if (isToday(day, today)) {
    return texts.common.today;
  }
  if (isTomorrow(day, today)) {
    return texts.common.tomorrow;
  }
  const key = dayKey(day);
  const near = key > dayKey(today) && key < dayKey(shiftDays(today, 7));
  return dateFormat(near ? { weekday: "long" } : { day: "numeric", month: "long" }).format(day);
}

/** Zeitpunkt im Satz: „heute um 12:00“, „am Montag um 08:00“. */
export function planLabel(start: Date, today: Date): string {
  const { moments } = texts.common;
  const time = dateFormat({ timeStyle: "short" }).format(start);
  if (isToday(start, today)) {
    return moments.today(time);
  }
  return isTomorrow(start, today)
    ? moments.tomorrow(time)
    : moments.day(dayName(start, today), time);
}

function isToday(day: Date, today: Date): boolean {
  return dayKey(day) === dayKey(today);
}

function isTomorrow(day: Date, today: Date): boolean {
  return dayKey(day) === dayKey(shiftDays(today, 1));
}

/** Länge einer Lücke: „45 Min.“, „1 Std.“, „2 Std. 15 Min.“. */
export function durationLabel(minutes: number): string {
  const hours = Math.floor(minutes / 60);
  const rest = minutes % 60;
  return [hours > 0 ? `${hours} Std.` : "", rest > 0 ? `${rest} Min.` : ""]
    .filter(Boolean)
    .join(" ");
}
