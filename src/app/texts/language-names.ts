import type { Language } from "./texts";

/** Namen für die Auswahl in den Einstellungen, jeder in seiner eigenen Sprache und deshalb nie übersetzt. */
export const LANGUAGE_NAMES: Record<Language, string> = {
  de: "Deutsch",
  en: "English",
};

/** Gilt in Installationen aus der Zeit vor der Sprachwahl, wie `resolve` in `language.rs`. */
export const LANGUAGE_WITHOUT_CHOICE: Language = "de";
