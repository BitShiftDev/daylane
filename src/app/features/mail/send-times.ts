import { dayKey, shiftDays, startOfDay } from "../lane/lane-layout";
import { planLabel } from "../lane/plan-format";

/** Ein Vorschlag für „Später senden“. */
export interface SendTime {
  label: string;
  at: Date;
}

const EVENING_HOUR = 18;
const MORNING_HOUR = 8;
/** Kürzer vorher lohnt sich „heute Abend“ nicht mehr. */
const EVENING_LEAD_MS = 60 * 60_000;

function atHour(day: Date, hour: number): Date {
  const at = startOfDay(day);
  at.setHours(hour);
  return at;
}

/** Heute Abend, morgen früh und Montag früh, soweit das noch kommt und verschieden ist. */
export function sendTimes(now: Date): SendTime[] {
  const evening = atHour(now, EVENING_HOUR);
  const tomorrow = shiftDays(startOfDay(now), 1);
  const monday = shiftDays(startOfDay(now), (8 - now.getDay()) % 7 || 7);
  const times = [
    ...(evening.getTime() - now.getTime() >= EVENING_LEAD_MS ? [evening] : []),
    atHour(tomorrow, MORNING_HOUR),
    ...(dayKey(monday) === dayKey(tomorrow) ? [] : [atHour(monday, MORNING_HOUR)]),
  ];
  return times.map((at) => {
    const label = planLabel(at, now);
    return { at, label: label[0].toUpperCase() + label.slice(1) };
  });
}
