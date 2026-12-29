import type { TextsLike } from "../texts-like";

/** Rahmen des Fensters: Bereiche, Leiste links und Kopfzeile der Zeitspur. */
export const workspace = {
  nav: "Bereiche",
  areas: {
    mail: "Mail",
    calendar: "Kalender",
    contacts: "Kontakte",
    /** So heißen die Kontakte in der Zeitspur. */
    people: "Personen",
    settings: "Einstellungen",
  },
  sidebar: "Seitenleiste",
  toggleSidebar: "Seitenleiste ein- oder ausblenden",
  /** Tooltip am Griff zwischen zwei Spalten. */
  resize: "Ziehen ändert die Breite, Doppelklick setzt sie zurück",
  search: "Suchen",
  searchEverything: "Alles durchsuchen",
  shortcuts: "Tastenkürzel",
  calendarLoading: "Kalender wird geladen …",
  /** Knöpfe der Titelleiste. */
  window: {
    minimize: "Minimieren",
    maximize: "Maximieren",
    restore: "Wiederherstellen",
    close: "Schließen",
  },
};

export type WorkspaceTexts = TextsLike<typeof workspace>;
