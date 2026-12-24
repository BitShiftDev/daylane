import { invoke } from "@tauri-apps/api/core";

import { type Language, type LanguageInfo, type LanguagePack, activate } from "./texts";

/** Jede Sprache ist ein eigenes Stück des Builds; geladen wird nur die gewählte. */
const PACKS: Record<Language, () => Promise<LanguagePack>> = {
  de: () => import("./de").then((m) => m.german),
  en: () => import("./en").then((m) => m.english),
};

/** Region, wenn der Kern keine brauchbare nennt. */
const DEFAULT_LOCALE: Record<Language, string> = { de: "de-DE", en: "en-GB" };

/** Fragt den Kern nach der Sprache. Antwortet er nicht oder Unbekanntes, gilt Deutsch. */
export async function coreLanguage(): Promise<LanguageInfo> {
  try {
    return checked(await invoke<LanguageInfo>("language"));
  } catch (error) {
    console.error("Sprache nicht abrufbar, es bleibt bei Deutsch:", error);
    return { language: "de", locale: DEFAULT_LOCALE.de };
  }
}

/** Lädt die Texte dieser Sprache und macht sie aktiv, bevor die App selbst geladen wird. */
export async function loadLanguage(info: LanguageInfo): Promise<void> {
  activate(info, await PACKS[info.language]());
  document.documentElement.lang = info.language;
}

function checked({ language, locale }: LanguageInfo): LanguageInfo {
  if (!Object.hasOwn(PACKS, language)) {
    throw new Error(`unbekannte Sprache ${language}`);
  }
  return { language, locale: isLocale(locale) ? locale : DEFAULT_LOCALE[language] };
}

/** `Intl` wirft bei ungültigen Angaben; das soll nicht erst mitten in der App passieren. */
function isLocale(locale: string): boolean {
  try {
    return Intl.DateTimeFormat.supportedLocalesOf(locale).length > 0;
  } catch {
    return false;
  }
}
