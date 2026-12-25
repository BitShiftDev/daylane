import { EmptyView } from "../../shared/empty-state";
import { texts } from "../../texts/texts";

/** Details ohne gewählten Kontakt; Dayli steht dort nur, wenn sie nicht schon in der Liste steht. */
export function noContactSelected(inList: boolean): EmptyView {
  const t = texts.contacts.empty;
  return {
    icon: "contacts",
    pose: inList ? undefined : "schaut",
    title: t.selection,
    hint: t.selectionHint,
  };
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
    return { icon: "search", pose: "staunt", title: t.search, hint: t.searchHint };
  }
  if (state.firstSync) {
    return { icon: "refresh", pose: "denkt", title: t.firstSync };
  }
  return state.inFolder
    ? { icon: "folder", pose: "schlaeft", title: t.folder }
    : { icon: "contacts", pose: "schaut", title: t.none, hint: t.noneHint };
}
