import { EmptyView } from "../../shared/empty-state";
import { texts } from "../../texts/texts";
import { FolderRole, FolderSummary } from "./mail-api";
import type { MailListState, MailStore } from "./mail-store";

const t = texts.mail.empty;

/**
 * Lesebereich ohne gewählte Mail; Dayli steht dort nur, wenn sie nicht schon in der Liste
 * steht. Ohne `canWrite` gibt es kein Konto für eine neue Mail.
 */
export function noMailSelected(inList: boolean, canWrite: boolean): EmptyView {
  return {
    icon: "mail",
    pose: inList ? undefined : "schaut",
    title: t.selection,
    hint: canWrite ? t.selectionHint : t.selectionHintReadOnly,
  };
}

/** Die Mails eines Ordners ließen sich nicht lesen. */
export const UNREADABLE_LIST: EmptyView = {
  icon: "mail",
  pose: "traurig",
  title: texts.mail.list.unreadable,
};

/** Der Abruf läuft; ob es Mails gibt, zeigt sich erst danach. */
const LOADING: EmptyView = { icon: "refresh", pose: "denkt", title: t.loading };

/** Lokal gibt es keine Treffer, beim Anbieter läuft die Suche noch. */
const STILL_SEARCHING: EmptyView = { icon: "search", pose: "denkt", title: t.searching };

/** Suche ohne Treffer. */
export const NO_SEARCH_HITS: EmptyView = {
  icon: "search",
  pose: "staunt",
  title: t.search,
  hint: t.searchHint,
};

/** Noch kein Abruf hat Ordner gebracht. */
const NOTHING_YET: EmptyView = { icon: "mail", pose: "schaut", title: t.nothingYet };

/** Ordner ohne eigene Rolle. */
export const EMPTY_FOLDER: EmptyView = { icon: "folder", pose: "schlaeft", title: t.folder };

const EMPTY_LABEL: EmptyView = { icon: "label", pose: "schlaeft", title: t.label };

const EMPTY_BY_ROLE: Record<FolderRole, EmptyView> = {
  inbox: {
    icon: "inbox",
    pose: "freude",
    title: t.inbox,
    hint: t.inboxHint,
  },
  drafts: {
    icon: "draft",
    pose: "schlaeft",
    title: t.drafts,
    hint: t.draftsHint,
  },
  sentitems: { icon: "send", pose: "schlaeft", title: t.sent },
  outbox: { icon: "outbox", pose: "schlaeft", title: t.outbox },
  archive: {
    icon: "archive",
    pose: "schlaeft",
    title: t.archive,
    hint: t.archiveHint,
  },
  junkemail: { icon: "junk", pose: "schlaeft", title: t.junk },
  deleteditems: { icon: "trash", pose: "schlaeft", title: t.deleted },
};

/** Lage der Mailliste, wenn sie leer ist. */
export interface EmptyMailState {
  folder: FolderSummary | null;
  /** `folder` steht für ein Label. */
  inLabel?: boolean;
  /** `null` ohne Suche. */
  search: { done: boolean } | null;
  listState: MailListState;
  /** Noch hat das Konto keine Ordner. */
  withoutFolders?: boolean;
  /** In `folder` lässt sich an Entwürfen nicht weiterschreiben; der Hinweis darauf fällt weg. */
  onlyReadsDrafts?: boolean;
}

/** Was die Mailliste zeigt, wenn sie leer ist. */
export function emptyListView(state: EmptyMailState): EmptyView {
  const { folder, search, listState } = state;
  if (search) {
    return search.done ? NO_SEARCH_HITS : STILL_SEARCHING;
  }
  if (listState === "loading") {
    return LOADING;
  }
  if (state.withoutFolders) {
    return NOTHING_YET;
  }
  const byRole =
    (folder?.role && EMPTY_BY_ROLE[folder.role]) || (state.inLabel ? EMPTY_LABEL : EMPTY_FOLDER);
  const view = state.onlyReadsDrafts ? { ...byRole, hint: undefined } : byRole;
  // Ohne geglückten Abruf ist offen, ob wirklich nichts da ist; Dayli freut sich dann nicht.
  return listState === "known" ? view : { ...view, pose: "schaut" };
}

/** `emptyListView` für das, was der Store gerade zeigt. */
export function emptyListOf(
  store: Pick<
    MailStore,
    "selectedFolder" | "inLabel" | "inDrafts" | "searchStatus" | "listState" | "withoutFolders"
  >,
): EmptyView {
  return emptyListView({
    folder: store.selectedFolder(),
    inLabel: store.inLabel(),
    search: store.searchStatus(),
    listState: store.listState(),
    withoutFolders: store.withoutFolders(),
    onlyReadsDrafts: store.selectedFolder()?.role === "drafts" && !store.inDrafts(),
  });
}
