import { EmptyView } from "../../shared/empty-state";
import { FolderRole, FolderSummary } from "./mail-api";

/** Lesebereich ohne gewählte Mail. Ohne Dayli, sie stünde sonst zweimal neben einer leeren Liste. */
export const NO_MAIL_SELECTED: EmptyView = {
  icon: "mail",
  title: "Keine Mail ausgewählt",
  hint: "Wähle links eine Mail aus oder schreibe mit N eine neue.",
};

/** Suche ohne Treffer. */
export const NO_SEARCH_HITS: EmptyView = {
  icon: "search",
  pose: "staunt",
  title: "Keine Treffer",
  hint: "Versuche es mit anderen oder weniger Wörtern. Esc beendet die Suche.",
};

/** Ordner ohne eigene Rolle. */
export const EMPTY_FOLDER: EmptyView = {
  icon: "folder",
  pose: "schlaeft",
  title: "Keine Mails in diesem Ordner",
};

const EMPTY_BY_ROLE: Record<FolderRole, EmptyView> = {
  inbox: {
    icon: "inbox",
    pose: "freude",
    title: "Keine Mails im Posteingang",
    hint: "Neue Mails erscheinen hier von selbst.",
  },
  drafts: {
    icon: "draft",
    pose: "schaut",
    title: "Keine Entwürfe",
    hint: "Angefangene Mails werden hier gespeichert, auch die aus Outlook.",
  },
  sentitems: { icon: "send", pose: "schlaeft", title: "Keine gesendeten Mails" },
  outbox: { icon: "outbox", pose: "schlaeft", title: "Der Postausgang ist leer" },
  archive: {
    icon: "archive",
    pose: "schaut",
    title: "Das Archiv ist leer",
    hint: "Mit E legst du die gewählte Mail hier ab.",
  },
  junkemail: { icon: "junk", pose: "freude", title: "Keine Junk-E-Mails" },
  deleteditems: { icon: "trash", pose: "schlaeft", title: "Keine gelöschten Mails" },
};

/** Was die Mailliste zeigt, wenn sie leer ist. */
export function emptyListView(folder: FolderSummary | null, searching: boolean): EmptyView {
  if (searching) {
    return NO_SEARCH_HITS;
  }
  return (folder?.role && EMPTY_BY_ROLE[folder.role]) || EMPTY_FOLDER;
}
