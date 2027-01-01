import { texts } from "../../texts/texts";
import type { ChangeArea, PendingChange } from "./pending-changes-api";

/** So heißt etwas ohne Betreff, Titel oder Namen. */
const NAMELESS = {
  mail: "noSubject",
  calendar: "untitled",
  contacts: "unnamed",
} as const satisfies Record<ChangeArea, string>;

/** Welche Änderung der Anbieter abgelehnt hat und warum, etwa „Änderung von „Jour fixe“ abgelehnt: …“. */
export function describeRejection(change: PendingChange): string {
  const { rejected, unknownError, unknownFolder } = texts.changes;
  const name = change.subject || texts.common[NAMELESS[change.area]];
  const reason = change.lastError ?? unknownError;
  switch (change.action) {
    case "delete":
      return change.area === "mail"
        ? rejected.deletePermanently(name, reason)
        : rejected.delete(name, reason);
    case "move":
      if (change.folderRole === "deleteditems") {
        return rejected.delete(name, reason);
      }
      if (change.folderRole === "archive") {
        return rejected.archive(name, reason);
      }
      return rejected.move(name, change.folderName ?? unknownFolder, reason);
    case "label":
      // Wer sie in ein Label verschob, hat sie dabei archiviert.
      return change.folderRole === "archive" && change.addedLabels.length === 1
        ? rejected.move(name, change.addedLabels[0], reason)
        : rejected.label(name, change.addedLabels, change.removedLabels, reason);
    default:
      return rejected[change.action](name, reason);
  }
}
