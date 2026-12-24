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
