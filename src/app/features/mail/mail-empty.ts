import { EmptyView } from "../../shared/empty-state";
import { texts } from "../../texts/texts";
import { FolderRole, FolderSummary } from "./mail-api";

const t = texts.mail.empty;

/** Lesebereich ohne gewählte Mail. */
export const NO_MAIL_SELECTED: EmptyView = {
  icon: "mail",
  title: t.selection,
  hint: t.selectionHint,
};

/** Suche ohne Treffer. */
export const NO_SEARCH_HITS: EmptyView = {
  icon: "search",
  title: t.search,
  hint: t.searchHint,
};

/** Ordner ohne eigene Rolle. */
export const EMPTY_FOLDER: EmptyView = { icon: "folder", title: t.folder };

const EMPTY_BY_ROLE: Record<FolderRole, EmptyView> = {
  inbox: {
    icon: "inbox",
    title: t.inbox,
    hint: t.inboxHint,
  },
  drafts: {
    icon: "draft",
    title: t.drafts,
    hint: t.draftsHint,
  },
  sentitems: { icon: "send", title: t.sent },
  outbox: { icon: "outbox", title: t.outbox },
  archive: {
    icon: "archive",
    title: t.archive,
    hint: t.archiveHint,
  },
  junkemail: { icon: "junk", title: t.junk },
  deleteditems: { icon: "trash", title: t.deleted },
};

/** Was die Mailliste zeigt, wenn sie leer ist. */
export function emptyListView(folder: FolderSummary | null, searching: boolean): EmptyView {
  if (searching) {
    return NO_SEARCH_HITS;
  }
  return (folder?.role && EMPTY_BY_ROLE[folder.role]) || EMPTY_FOLDER;
}
