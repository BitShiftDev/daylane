import { clockLabel, dayKey, minuteOfDay, shiftDays } from "./lane-layout";

const WEEKDAY = new Intl.DateTimeFormat("de-DE", { weekday: "long" });
const DATE = new Intl.DateTimeFormat("de-DE", { day: "numeric", month: "long" });

/** „Heute“, „Morgen“, in den nächsten Tagen „Montag“, sonst „4. Januar“. */
export function dayName(day: Date, today: Date): string {
  const key = dayKey(day);
  if (key === dayKey(today)) {
    return "Heute";
  }
  if (key === dayKey(shiftDays(today, 1))) {
    return "Morgen";
  }
  return key > dayKey(today) && key < dayKey(shiftDays(today, 7))
    ? WEEKDAY.format(day)
    : DATE.format(day);
}

/** Zeitpunkt im Satz: „heute um 12:00“, „am Montag um 08:00“. */
export function planLabel(start: Date, today: Date): string {
  const name = dayName(start, today);
  const day = name === "Heute" || name === "Morgen" ? name.toLowerCase() : `am ${name}`;
  return `${day} um ${clockLabel(minuteOfDay(start))}`;
}

/** Länge einer Lücke: „45 Min.“, „1 Std.“, „2 Std. 15 Min.“. */
export function durationLabel(minutes: number): string {
  const hours = Math.floor(minutes / 60);
  const rest = minutes % 60;
  return [hours > 0 ? `${hours} Std.` : "", rest > 0 ? `${rest} Min.` : ""]
    .filter(Boolean)
    .join(" ");
}
