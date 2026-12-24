import { dateFormat } from "../../texts/format";

const TIME = dateFormat({ timeStyle: "short" });
const WEEKDAY = dateFormat({ weekday: "short" });
const DATE = dateFormat({ dateStyle: "medium" });
const FULL = dateFormat({
  dateStyle: "full",
  timeStyle: "short",
});

function startOfDay(date: Date): number {
  return new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime();
}

/**
 * Kurze Zeitangabe für die Mailliste: heute die Uhrzeit, in den letzten
 * sechs Tagen der Wochentag, sonst das Datum.
 */
export function receivedLabel(iso: string | null, now: Date): string {
  if (!iso) {
    return "";
  }
  const date = new Date(iso);
  const days = Math.round((startOfDay(now) - startOfDay(date)) / 86_400_000);
  if (days === 0) {
    return TIME.format(date);
  }
  if (days > 0 && days < 7) {
    return WEEKDAY.format(date);
  }
  return DATE.format(date);
}

/** Nur die Uhrzeit, wenn der Tag schon daneben steht. */
export function timeLabel(iso: string | null): string {
  return iso ? TIME.format(new Date(iso)) : "";
}

/** Abschnitte der Mailliste. */
export type DayGroup = "today" | "yesterday" | "older";

/** Abschnitt einer Mail; ohne Datum „Älter“, bei vorgehender Uhr des Absenders „Heute“. */
export function dayGroup(iso: string | null, now: Date): DayGroup {
  if (!iso) {
    return "older";
  }
  const days = Math.round((startOfDay(now) - startOfDay(new Date(iso))) / 86_400_000);
  return days <= 0 ? "today" : days === 1 ? "yesterday" : "older";
}

/** Vollständige Zeitangabe, z. B. für die Lesansicht. */
export function receivedFull(iso: string | null): string {
  return iso ? FULL.format(new Date(iso)) : "";
}
