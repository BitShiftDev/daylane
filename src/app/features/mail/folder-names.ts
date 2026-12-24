import { formatList } from "../../texts/format";
import { texts } from "../../texts/texts";
import type { FolderSummary } from "./mail-api";

/**
 * Der Ordner für Gelöschtes, wie er im Postfach heißt, für einen Satz und samt
 * Anführungszeichen: „Gelöschte Elemente“. So passt die Meldung zur Ordnerliste,
 * auch wenn Postfach und Oberfläche verschiedene Sprachen haben.
 *
 * `folders` sind die Ordner aller Konten, um die es geht. Heißt er dort
 * verschieden, stehen alle Namen da („Gelöschte Elemente“ und „Deleted Items“).
 * Ist er in keinem abgeglichen, gilt der Name, den Microsoft ihm in der Sprache
 * der Oberfläche gibt.
 */
export function trashName(folders: readonly Pick<FolderSummary, "name" | "role">[]): string {
  const names = new Set(folders.filter((f) => f.role === "deleteditems").map((f) => f.name));
  if (names.size === 0) {
    names.add(texts.mail.folders.deletedItems);
  }
  return formatList([...names].map(texts.common.quoted));
}
