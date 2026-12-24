import { afterEach, beforeEach } from "vitest";

import { german } from "../texts/de";
import { english } from "../texts/en";
import { activate } from "../texts/texts";

/**
 * Lässt die Tests im umgebenden `describe` auf Englisch laufen. Alle Tests
 * teilen sich die geladenen Module: Texte und Formate, die ein Modul in einer
 * Konstanten festhält, bleiben hier deutsch. Prüfen lassen sich Texte, die
 * eine Klasse oder Funktion beim Aufruf liest.
 */
export function inEnglish(locale = "en-GB"): void {
  beforeEach(() => activate({ language: "en", locale }, english));
  afterEach(() => activate({ language: "de", locale: "de-DE" }, german));
}

/** Deutsche Buchstaben und Wörter, die in keinem englischen Satz vorkommen. */
export const GERMAN =
  /[äöüßÄÖÜ„]|\b(und|der|das|nicht|ist|mit|von|dein\w*|Anmeld\w*|Abmeld\w*|Konto|Konten|Termine?|Ordner|Mails|Personen|Suchen|Kalender|Einstellungen|Abbrechen|Entfernen|Verwerfen)\b/;

const READ_ALOUD = ["aria-label", "title", "placeholder", "label"];

/** Deutsche Reste in `root`: sichtbarer Text und was Screenreader und Tooltips sagen. */
export function germanIn(root: Element): string[] {
  const elements = [root, ...root.querySelectorAll("*")];
  return elements
    .flatMap((element) => [
      ...[...element.childNodes].filter((n) => n.nodeType === Node.TEXT_NODE).map((n) => n.textContent!),
      ...READ_ALOUD.map((name) => element.getAttribute(name) ?? ""),
    ])
    .map((text) => text.trim())
    .filter((text) => GERMAN.test(text));
}
