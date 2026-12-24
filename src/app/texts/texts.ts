import type { LocaleInput } from "@fullcalendar/angular";

import type { Texts } from "./de";

/** Sprachen der Oberfläche; Spiegel von `Language` in `src-tauri/src/language.rs`. */
export type Language = "de" | "en";

/** Antwort des Kommandos `language`. */
export interface LanguageInfo {
  language: Language;
  /** Sprache samt Region für Zahlen und Daten, etwa `en-GB`; siehe `format.ts`. */
  locale: string;
}

/** Alles, was eine Sprache mitbringt; `de/index.ts` und `en/index.ts` füllen es. */
export interface LanguagePack {
  texts: Texts;
  /** Beschriftungen von FullCalendar. */
  calendarLocale: LocaleInput;
}

/**
 * Texte der aktiven Sprache, für Code und Vorlagen gleich:
 *
 *     protected readonly t = texts.signIn;      // in der Vorlage {{ t.title }}
 *
 * `main.ts` legt die Sprache fest, bevor es die App lädt. Auch Konstanten in
 * Modulen dürfen deshalb Texte lesen. Danach ändert sie sich nicht mehr; zum
 * Wechseln lädt die Oberfläche neu (`features/settings/language-switch.ts`).
 */
export let texts: Texts;

let active: LanguageInfo;
let calendar: LocaleInput;

/** Macht eine Sprache aktiv. Nur für den Start (`load-language.ts`) und Tests. */
export function activate(info: LanguageInfo, pack: LanguagePack): void {
  active = info;
  texts = pack.texts;
  calendar = pack.calendarLocale;
}

/** Sprache ohne Region, etwa für `lang` in einem eigenen Dokument. */
export function language(): Language {
  return active.language;
}

/** Sprache samt Region für `Intl`; Zahlen und Daten gehen über `format.ts`. */
export function locale(): string {
  return active.locale;
}

/** Sprache für FullCalendar (`locale` in dessen Optionen), mit der Region für Uhrzeiten und Daten. */
export function calendarLocale(): LocaleInput {
  return { ...calendar, code: active.locale };
}
