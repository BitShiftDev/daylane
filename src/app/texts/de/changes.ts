import { formatList, plural } from "../format";
import type { TextsLike } from "../texts-like";
import { common } from "./common";

const quoted = (names: readonly string[]) => formatList(names.map(common.quoted));

/** Eigene Änderungen, die auf die Verbindung warten oder die der Anbieter abgelehnt hat. */
export const changes = {
  deferred: (n: number) =>
    plural(n, {
      one: "Eine Änderung wartet auf Verbindung.",
      other: `${n} Änderungen warten auf Verbindung.`,
    }),
  /** Statt des Grunds, wenn der Anbieter keinen nennt. */
  unknownError: "unbekannter Fehler",
  /** Statt des Zielordners, wenn es ihn nicht mehr gibt. */
  unknownFolder: "unbekannter Ordner",

  /** Abgelehnte Änderung; `name` ist Betreff, Titel oder Name. */
  rejected: {
    create: (name: string, reason: string) => `Anlegen von „${name}“ abgelehnt: ${reason}`,
    update: (name: string, reason: string) => `Änderung von „${name}“ abgelehnt: ${reason}`,
    respond: (name: string, reason: string) => `Antworten von „${name}“ abgelehnt: ${reason}`,
    delete: (name: string, reason: string) => `Löschen von „${name}“ abgelehnt: ${reason}`,
    deletePermanently: (name: string, reason: string) =>
      `Endgültiges Löschen von „${name}“ abgelehnt: ${reason}`,
    markRead: (name: string, reason: string) =>
      `Markieren von „${name}“ als gelesen abgelehnt: ${reason}`,
    markUnread: (name: string, reason: string) =>
      `Markieren von „${name}“ als ungelesen abgelehnt: ${reason}`,
    flag: (name: string, reason: string) => `Kennzeichnen von „${name}“ abgelehnt: ${reason}`,
    unflag: (name: string, reason: string) =>
      `Entfernen der Kennzeichnung von „${name}“ abgelehnt: ${reason}`,
    categorize: (name: string, reason: string) =>
      `Ändern der Kategorien von „${name}“ abgelehnt: ${reason}`,
    archive: (name: string, reason: string) => `Archivieren von „${name}“ abgelehnt: ${reason}`,
    move: (name: string, folder: string, reason: string) =>
      `Verschieben von „${name}“ nach „${folder}“ abgelehnt: ${reason}`,
    /** Die Listen nennen die Labels; eine kann leer sein, beide nur, wenn es keines mehr gibt. */
    label: (name: string, added: readonly string[], removed: readonly string[], reason: string) => {
      const changes = [
        ...(added.length > 0 ? [`${quoted(added)} dazu`] : []),
        ...(removed.length > 0 ? [`${quoted(removed)} weg`] : []),
      ];
      const what = changes.length > 0 ? ` (${changes.join(", ")})` : "";
      return `Ändern der Labels von „${name}“${what} abgelehnt: ${reason}`;
    },
  },
};

export type ChangesTexts = TextsLike<typeof changes>;
