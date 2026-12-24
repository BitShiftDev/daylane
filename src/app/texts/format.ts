import { locale } from "./texts";

/**
 * Zahlen, Daten, Sortierung und Mehrzahl in der aktiven Sprache. Auf Deutsch
 * gilt `de-DE`, auf Englisch die Region des Systems oder `en-GB` (24 Stunden);
 * was gilt, bestimmt der Kern (`src-tauri/src/language.rs`). Nirgends sonst
 * steht eine Sprache fest im Code.
 */

/** Ersetzt `new Intl.DateTimeFormat("de-DE", …)`, auch in Konstanten eines Moduls. */
export function dateFormat(options: Intl.DateTimeFormatOptions): Intl.DateTimeFormat {
  return new Intl.DateTimeFormat(locale(), options);
}

/** `1.234` auf Deutsch, `1,234` auf Englisch. */
export function formatNumber(value: number, options?: Intl.NumberFormatOptions): string {
  return value.toLocaleString(locale(), options);
}

/** Reihenfolge von Namen: `names.sort(collator({ sensitivity: "base" }).compare)`. */
export function collator(options?: Intl.CollatorOptions): Intl.Collator {
  return new Intl.Collator(locale(), options);
}

/** „A, B und C“ bzw. „A, B and C“. */
export function formatList(items: readonly string[]): string {
  return new Intl.ListFormat(locale()).format(items);
}

/** Formen eines Textes je nach Anzahl; Deutsch und Englisch brauchen nur `one` und `other`. */
export type PluralForms = { other: string } & Partial<Record<Intl.LDMLPluralRule, string>>;

const pluralRules = new Map<string, Intl.PluralRules>();

/** Wählt den Text zur Anzahl: `plural(n, { one: "1 Mail", other: `${n} Mails` })`. */
export function plural(count: number, forms: PluralForms): string {
  const tag = locale();
  let rules = pluralRules.get(tag);
  if (!rules) {
    rules = new Intl.PluralRules(tag);
    pluralRules.set(tag, rules);
  }
  return forms[rules.select(count)] ?? forms.other;
}

/** Anzahl mit Wort, große Zahlen gegliedert: `countOf(n, { one: "Mail", other: "Mails" })`. */
export function countOf(count: number, forms: PluralForms): string {
  return `${formatNumber(count)} ${plural(count, forms)}`;
}
