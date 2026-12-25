import { EmptyView } from "../../shared/empty-state";
import { texts } from "../../texts/texts";

/** Details ohne gewählten Kontakt. */
export function noContactSelected(): EmptyView {
  const t = texts.contacts.empty;
  return { icon: "contacts", title: t.selection, hint: t.selectionHint };
}

/** Lage der Kontaktliste, wenn sie leer ist. */
export interface EmptyContactsState {
  searching: boolean;
  /** Der erste Abgleich läuft noch. */
  firstSync: boolean;
  /** Ein Ordner ist gewählt statt „Alle Kontakte“. */
  inFolder: boolean;
}

/** Was die Kontaktliste zeigt, wenn sie leer ist. */
export function emptyContactsView(state: EmptyContactsState): EmptyView {
  const t = texts.contacts.empty;
  if (state.searching) {
    return { icon: "search", title: t.search, hint: t.searchHint };
  }
  if (state.firstSync) {
    return { icon: "refresh", title: t.firstSync };
  }
  return state.inFolder
    ? { icon: "folder", title: t.folder }
    : { icon: "contacts", title: t.none, hint: t.noneHint };
}
