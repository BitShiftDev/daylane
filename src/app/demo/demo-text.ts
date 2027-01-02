import { type Language, language } from "../texts/texts";

/**
 * Beispieldaten und Meldungen der Demo, je Sprache nebeneinander, damit beide
 * gleich aufgebaut bleiben. Meldungen, die sonst der Kern schickt, stehen wie in
 * `src-tauri/src/texts/`.
 */
export function say<T = string>(texts: Record<Language, T>): T {
  return texts[language()];
}

/** An diesem Wort in Titel, Name oder Adresse erkennt die Demo, was sie ablehnen soll. */
export function isRejected(text: string | null | undefined): boolean {
  return /abgelehnt|rejected/.test(text ?? "");
}

/** An diesem Wort in der Adresse erkennt die Demo, wo offen bleiben soll, ob eine Mail hinausging. */
export function isUnclear(address: string | null | undefined): boolean {
  return /unklar|unclear/.test(address ?? "");
}

/** An diesem Wort in der Adresse erkennt die Demo, wann das Konto sein Sendelimit erreicht haben soll. */
export function isOverLimit(address: string | null | undefined): boolean {
  return /limit/.test(address ?? "");
}
