/**
 * Ortszeiten und UTC für das Termin-Formular.
 *
 * Ein Termin geht als Ortszeit samt Zeitzone an den Anbieter (nur so bleibt
 * eine Serie bei der Zeitumstellung auf ihrer Uhrzeit) und als UTC in die
 * lokale Kopie. Beides rechnet die Oberfläche mit `Intl` aus; der Rust-Kern
 * kennt keine Zeitzonen.
 *
 * Formate: Datum `YYYY-MM-DD`, Uhrzeit `HH:MM`, Ortszeit `YYYY-MM-DDTHH:MM:SS`
 * ohne Zone, UTC `YYYY-MM-DDTHH:MM:SSZ` wie im Kern.
 */

/** IANA-Name der Zeitzone des Systems, etwa `Europe/Berlin`. */
export function systemTimeZone(): string {
  return Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC";
}

const formatters = new Map<string, Intl.DateTimeFormat>();

function formatter(timeZone: string): Intl.DateTimeFormat {
  let f = formatters.get(timeZone);
  if (!f) {
    f = new Intl.DateTimeFormat("en-US", {
      timeZone,
      hourCycle: "h23",
      year: "numeric",
      month: "2-digit",
      day: "2-digit",
      hour: "2-digit",
      minute: "2-digit",
      second: "2-digit",
    });
    formatters.set(timeZone, f);
  }
  return f;
}

/** Bestandteile der Ortszeit von `instant` in `timeZone`. */
function wallParts(instant: number, timeZone: string) {
  const parts: Record<string, number> = {};
  for (const p of formatter(timeZone).formatToParts(new Date(instant))) {
    if (p.type !== "literal") {
      parts[p.type] = Number(p.value);
    }
  }
  return parts as { year: number; month: number; day: number; hour: number; minute: number; second: number };
}

/** Abstand der Ortszeit zu UTC in Millisekunden zum Zeitpunkt `instant`. */
function offsetAt(instant: number, timeZone: string): number {
  const p = wallParts(instant, timeZone);
  const asUtc = Date.UTC(p.year, p.month - 1, p.day, p.hour, p.minute, p.second);
  return asUtc - Math.floor(instant / 1000) * 1000;
}

const pad = (n: number, width = 2) => String(n).padStart(width, "0");

/** Ortszeit `YYYY-MM-DDTHH:MM:SS` von `instant` in `timeZone`. */
export function toWall(instant: Date, timeZone: string = systemTimeZone()): string {
  const p = wallParts(instant.getTime(), timeZone);
  return `${pad(p.year, 4)}-${pad(p.month)}-${pad(p.day)}T${pad(p.hour)}:${pad(p.minute)}:${pad(p.second)}`;
}

/** Liest `YYYY-MM-DD` und `HH:MM` (oder `HH:MM:SS`) als Zahlen; `null`, wenn ungültig. */
function parseWall(date: string, time: string) {
  const d = /^(\d{4})-(\d{2})-(\d{2})$/.exec(date);
  const t = /^(\d{2}):(\d{2})(?::(\d{2}))?$/.exec(time);
  if (!d || !t) {
    return null;
  }
  const [year, month, day] = [Number(d[1]), Number(d[2]), Number(d[3])];
  const [hour, minute, second] = [Number(t[1]), Number(t[2]), Number(t[3] ?? 0)];
  const check = new Date(Date.UTC(year, month - 1, day));
  if (
    check.getUTCFullYear() !== year ||
    check.getUTCMonth() !== month - 1 ||
    check.getUTCDate() !== day ||
    hour > 23 ||
    minute > 59 ||
    second > 59
  ) {
    return null;
  }
  return { year, month, day, hour, minute, second };
}

/**
 * Zeitpunkt der Ortszeit `date` `time` in `timeZone`; `null` bei ungültiger Eingabe.
 *
 * - Gibt es die Uhrzeit zweimal (Umstellung auf Winterzeit), gilt die erste.
 * - Gibt es sie gar nicht (Umstellung auf Sommerzeit), rückt sie um die
 *   Lücke nach hinten: 2:30 Uhr wird 3:30 Uhr, wie in Outlook.
 */
export function wallToUtc(date: string, time: string, timeZone: string = systemTimeZone()): Date | null {
  const w = parseWall(date, time);
  if (!w) {
    return null;
  }
  const naive = Date.UTC(w.year, w.month - 1, w.day, w.hour, w.minute, w.second);
  const day = 86_400_000;
  const before = offsetAt(naive - day, timeZone);
  const after = offsetAt(naive + day, timeZone);
  const wanted = `${date}T${pad(w.hour)}:${pad(w.minute)}:${pad(w.second)}`;
  const candidates = [...new Set([naive - before, naive - after])].sort((a, b) => a - b);
  const exact = candidates.find((c) => toWall(new Date(c), timeZone) === wanted);
  if (exact !== undefined) {
    return new Date(exact);
  }
  // Lücke: mit dem Abstand vor der Umstellung rechnen, das schiebt nach hinten.
  return new Date(naive - before);
}

/** UTC im Format des Kerns, ohne Millisekunden. */
export function toCoreUtc(instant: Date): string {
  return instant.toISOString().replace(/\.\d{3}Z$/, "Z");
}

/** Datum `YYYY-MM-DD` plus `days` Tage, ohne Zeitzonen. */
export function addDays(date: string, days: number): string {
  const [y, m, d] = date.split("-").map(Number);
  const next = new Date(Date.UTC(y, m - 1, d + days));
  return `${pad(next.getUTCFullYear(), 4)}-${pad(next.getUTCMonth() + 1)}-${pad(next.getUTCDate())}`;
}

/** Datum und Uhrzeit (`HH:MM`) von `instant` in `timeZone`. */
export function splitWall(instant: Date, timeZone: string = systemTimeZone()): { date: string; time: string } {
  const wall = toWall(instant, timeZone);
  return { date: wall.slice(0, 10), time: wall.slice(11, 16) };
}
