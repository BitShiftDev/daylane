import type { ChangeArea, PendingChange } from "./pending-changes-api";

/** So heißt etwas ohne Betreff, Titel oder Namen. */
const NAMELESS: Record<ChangeArea, string> = {
  mail: "(kein Betreff)",
  calendar: "(Ohne Titel)",
  contacts: "(Ohne Namen)",
};

/** Was eine Änderung tut, als Satzanfang wie „Änderung von „Jour fixe““. */
export function describeChange(change: PendingChange): string {
  const what = `von „${change.subject || NAMELESS[change.area]}“`;
  switch (change.action) {
    case "create":
      return `Anlegen ${what}`;
    case "update":
      return `Änderung ${what}`;
    case "respond":
      return `Antworten ${what}`;
    case "delete":
      return change.area === "mail" ? `Endgültiges Löschen ${what}` : `Löschen ${what}`;
    case "markRead":
      return `Markieren ${what} als gelesen`;
    case "markUnread":
      return `Markieren ${what} als ungelesen`;
    case "flag":
      return `Kennzeichnen ${what}`;
    case "unflag":
      return `Entfernen der Kennzeichnung ${what}`;
    case "categorize":
      return `Ändern der Kategorien ${what}`;
    case "move":
      if (change.folderRole === "deleteditems") {
        return `Löschen ${what}`;
      }
      if (change.folderRole === "archive") {
        return `Archivieren ${what}`;
      }
      return `Verschieben ${what} nach „${change.folderName ?? "unbekannter Ordner"}“`;
  }
}
