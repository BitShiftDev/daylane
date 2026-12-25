import { locale } from "./texts";

/**
 * Zahlen, Daten, Sortierung und Mehrzahl in der aktiven Sprache. Auf Deutsch
 * gilt `de-DE`, auf Englisch die Region des Systems oder `en-GB` (24 Stunden);
 * was gilt, bestimmt der Kern (`src-tauri/src/language.rs`). Nirgends sonst
 * steht eine Sprache fest im Code.
 */

const dateFormats = new Map<string, Intl.DateTimeFormat>();

/**
 * Ersetzt `new Intl.DateTimeFormat("de-DE", …)`, auch in Konstanten eines
 * Moduls. Merkt sich jedes Format, ein Kalender braucht dieselben hundertfach.
 */
export function dateFormat(options: Intl.DateTimeFormatOptions): Intl.DateTimeFormat {
  const tag = locale();
  const key = `${tag} ${JSON.stringify(options)}`;
  let format = dateFormats.get(key);
  if (!format) {
    format = new Intl.DateTimeFormat(tag, options);
    dateFormats.set(key, format);
  }
  return format;
}

/** Uhrzeiten stehen in dieser Region mit AM und PM statt mit 24 Stunden. */
export function hasDayPeriod(): boolean {
  return dateFormat({ hour: "numeric" }).resolvedOptions().hour12 === true;
}

/** Uhrzeit als Teil eines größeren Formats, auch für FullCalendar: `09:05` oder `9:05 AM`. */
export function clockOptions(): { hour: "2-digit" | "numeric"; minute: "2-digit" } {
  return { hour: hasDayPeriod() ? "numeric" : "2-digit", minute: "2-digit" };
}

/**
 * Uhrzeit von Terminen in schmalen Tagen von FullCalendar: mit AM und PM kurz
 * als `9:15a` und `11a`, damit Beginn und Ende in eine Zeile passen.
 */
export function narrowClockOptions() {
  return { ...clockOptions(), meridiem: "narrow" as const, omitZeroMinute: hasDayPeriod() };
}

/** Stunden an der Achse von FullCalendar: `09:00`, mit AM und PM nur `9 AM`, damit es in die Spalte passt. */
export function axisOptions(): Intl.DateTimeFormatOptions & { hour: "2-digit" | "numeric" } {
  return hasDayPeriod() ? { hour: "numeric" } : clockOptions();
}

/** Uhrzeit eines Zeitpunkts, ohne `timeZone` in der Zeitzone des Systems: `09:05` oder `9:05 AM`. */
export function formatTime(at: Date, timeZone?: string): string {
  return dateFormat({ ...clockOptions(), timeZone }).format(at);
}

const pad = (n: number) => String(n).padStart(2, "0");

/** Uhrzeit aus Minuten seit Mitternacht: `09:15` oder `9:15 AM`; 1440 ist `24:00` oder `12:00 AM`. */
export function formatClock(minute: number): string {
  const time = formatTime(new Date(2023, 0, 1, 0, minute));
  // Nur das Ende eines Tags ist 24 Uhr; das Trennzeichen bleibt das der Region.
  return minute === 24 * 60 && !hasDayPeriod() ? time.replace("00", "24") : time;
}

/** Wie `formatClock`, aber ohne AM und PM, wenn eine Achse daneben sie schon nennt. */
export function formatClockOnAxis(minute: number): string {
  const hour = Math.floor(minute / 60);
  return hasDayPeriod() ? `${hour % 12 || 12}:${pad(minute % 60)}` : formatClock(minute);
}

/** Volle Stunde an einer Achse: `9` oder `9 AM`. */
export function formatHour(hour: number): string {
  return hasDayPeriod()
    ? dateFormat({ hour: "numeric" }).format(new Date(2023, 0, 1, hour))
    : String(hour);
}

/** `1.234` auf Deutsch, `1,234` auf Englisch. */
export function formatNumber(value: number, options?: Intl.NumberFormatOptions): string {
  return value.toLocaleString(locale(), options);
}

/** Reihenfolge von Namen: `names.sort(collator({ sensitivity: "base" }).compare)`. */
export function collator(options?: Intl.CollatorOptions): Intl.Collator {
  return new Intl.Collator(locale(), options);
}

const listFormats = new Map<string, Intl.ListFormat>();

/** „A, B und C“ bzw. „A, B and C“; mit `disjunction` „oder“ und „or“. */
export function formatList(
  items: readonly string[],
  type: Intl.ListFormatType = "conjunction",
): string {
  const tag = locale();
  const key = `${tag} ${type}`;
  let list = listFormats.get(key);
  if (!list) {
    list = new Intl.ListFormat(tag, { type });
    listFormats.set(key, list);
  }
  return list.format(items);
}

/** Aufzählung am Anfang eines Satzes, ab dem zweiten Eintrag klein: „Der Termin und die Regel“. */
export function formatOpeningList(items: readonly string[]): string {
  return formatList(items.map((item, i) => (i === 0 ? item : item[0].toLowerCase() + item.slice(1))));
}

/** Formen eines Textes je nach Anzahl; Deutsch und Englisch brauchen nur `one` und `other`. */
export type PluralForms = { other: string } & Partial<Record<Intl.LDMLPluralRule, string>>;

const pluralRules = new Map<string, Intl.PluralRules>();

/**
 * Wählt den Text zur Anzahl: `plural(n, { one: "1 Mail", other: `${n} Mails` })`.
 * Mit `ordinal` zur Ordnungszahl, etwa für „1st“, „2nd“ und „3rd“.
 */
export function plural(
  count: number,
  forms: PluralForms,
  type: Intl.PluralRuleType = "cardinal",
): string {
  const tag = locale();
  const key = `${tag} ${type}`;
  let rules = pluralRules.get(key);
  if (!rules) {
    rules = new Intl.PluralRules(tag, { type });
    pluralRules.set(key, rules);
  }
  return forms[rules.select(count)] ?? forms.other;
}

/** Anzahl mit Wort, große Zahlen gegliedert: `countOf(n, { one: "Mail", other: "Mails" })`. */
export function countOf(count: number, forms: PluralForms): string {
  return `${formatNumber(count)} ${plural(count, forms)}`;
}
