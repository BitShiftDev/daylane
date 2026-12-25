import type { LanguageInfo } from "../texts/texts";

/**
 * Sprache der Demo. Steht vor allem anderen fest, deshalb hier ohne Importe aus
 * der App (siehe `main.ts`).
 */

/** Hier merkt sich die Demo ihre Einstellungen, damit sie ein Neuladen überstehen. */
export const DEMO_SETTINGS_KEY = "daylane.demo.settings";

const PARAM = "lang";
const GERMAN: LanguageInfo = { language: "de", locale: "de-DE" };

/**
 * `?lang=en` zeigt die Demo auf Englisch, `?lang=en-US` mit den Formaten dieser
 * Region. Sonst gilt die Wahl aus den Einstellungen, ohne eine ist sie deutsch.
 */
export function demoLanguage(): LanguageInfo {
  const wanted = requestedLanguage();
  if (wanted) {
    return wanted;
  }
  switch (storedChoice()) {
    case "en":
      return { language: "en", locale: "en-GB" };
    case "system":
      return browserLanguage();
    default:
      return GERMAN;
  }
}

/** Sprache aus der Adresse; `null`, wenn dort keine steht. */
export function requestedLanguage(): LanguageInfo | null {
  const lang = new URLSearchParams(location.search).get(PARAM) ?? "";
  if (lang === "de") {
    return GERMAN;
  }
  return /^en(-[A-Z]{2})?$/.test(lang)
    ? { language: "en", locale: lang === "en" ? "en-GB" : lang }
    : null;
}

/** Nach einer Wahl in den Einstellungen gilt sie und nicht mehr die Adresse. */
export function forgetRequestedLanguage(): void {
  const url = new URL(location.href);
  url.searchParams.delete(PARAM);
  history.replaceState(history.state, "", url);
}

/** Wie `language.rs`: die erste Sprache, für die es Texte gibt, sonst Englisch. */
function browserLanguage(): LanguageInfo {
  const tag = navigator.languages.find((l) => /^(de|en)\b/.test(l)) ?? "en";
  if (tag.startsWith("de")) {
    return GERMAN;
  }
  return { language: "en", locale: /^en-[A-Z]{2}$/.test(tag) ? tag : "en-GB" };
}

function storedChoice(): unknown {
  try {
    const stored = JSON.parse(localStorage.getItem(DEMO_SETTINGS_KEY) ?? "{}") as {
      general?: { language?: unknown };
    };
    return stored.general?.language;
  } catch {
    return null;
  }
}
