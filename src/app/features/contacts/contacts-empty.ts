import { EmptyView } from "../../shared/empty-state";

/** Details ohne gewählten Kontakt. */
export const NO_CONTACT_SELECTED: EmptyView = {
  icon: "contacts",
  title: "Kein Kontakt ausgewählt",
  hint: "Wähle links einen Kontakt aus oder lege mit N einen neuen an.",
};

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
  if (state.searching) {
    return {
      icon: "search",
      title: "Keine Treffer",
      hint: "Gesucht wird nach Wortanfängen in Name, Mailadresse, Firma und Telefonnummer.",
    };
  }
  if (state.firstSync) {
    return { icon: "refresh", title: "Kontakte werden abgeglichen …" };
  }
  return state.inFolder
    ? { icon: "folder", title: "Keine Kontakte in diesem Ordner" }
    : {
        icon: "contacts",
        title: "Noch keine Kontakte",
        hint: "Kontakte aus Outlook erscheinen hier nach dem Abgleich. Mit N legst du einen an.",
      };
}
