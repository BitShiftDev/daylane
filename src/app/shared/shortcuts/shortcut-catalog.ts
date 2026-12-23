import { Chord, ariaChord, chordLabel } from "./key-chord";

/** Abschnitte der Übersicht; ein Bereich sieht nur die Kürzel von „Allgemein“ und seine eigenen. */
export type ShortcutGroup = "general" | "mail" | "calendar" | "contacts";

export interface ShortcutDefinition {
  group: ShortcutGroup;
  /** Was das Kürzel tut, für die Übersicht. */
  label: string;
  keys: readonly Chord[];
  /** Gedrückt halten wiederholt es, etwa beim Blättern durch die Liste. */
  repeat?: boolean;
  /** Wirkt nur, wenn der Fokus in der Liste steht; die Übersicht sagt das. */
  inList?: boolean;
}

/**
 * Alle Tastenkürzel der App, angelehnt an Outlook im Web („Outlook“-Belegung)
 * und, wo es dort Strg-Varianten gibt, an Outlook unter Windows. Strg+Q
 * („gelesen“ in Outlook) fehlt, weil es unter Linux beendet.
 *
 * Die Bereiche hängen ihre Aktionen über `registerShortcuts` an; mehrere
 * Bereiche dürfen dieselbe Taste nutzen, weil immer nur einer offen ist.
 */
export const SHORTCUTS = {
  help: { group: "general", label: "Diese Übersicht", keys: ["?"] },
  areaMail: { group: "general", label: "Zur Mail", keys: ["Ctrl+1"] },
  areaCalendar: { group: "general", label: "Zum Kalender", keys: ["Ctrl+2"] },
  areaContacts: { group: "general", label: "Zu den Kontakten", keys: ["Ctrl+3"] },
  areaSettings: { group: "general", label: "Zu den Einstellungen", keys: ["Ctrl+4"] },
  toggleSide: {
    group: "general",
    label: "Seitenleiste ein- oder ausblenden (nur klassische Oberfläche)",
    keys: ["Ctrl+B"],
  },
  find: {
    group: "general",
    label: "Suche nach Mails, Ordnern, Personen und Befehlen",
    keys: ["Ctrl+K"],
  },

  mailNew: { group: "mail", label: "Neue Mail", keys: ["N", "Ctrl+N"] },
  mailReply: { group: "mail", label: "Antworten", keys: ["R", "Ctrl+R"] },
  mailReplyAll: { group: "mail", label: "Allen antworten", keys: ["Shift+R", "Ctrl+Shift+R"] },
  mailForward: { group: "mail", label: "Weiterleiten", keys: ["Shift+F", "Ctrl+F"] },
  mailPrint: { group: "mail", label: "Drucken", keys: ["Ctrl+P"] },
  mailRead: { group: "mail", label: "Als gelesen markieren", keys: ["Q"] },
  mailUnread: { group: "mail", label: "Als ungelesen markieren", keys: ["U", "Ctrl+U"] },
  mailFlag: { group: "mail", label: "Kennzeichnen oder Kennzeichnung entfernen", keys: ["Insert"] },
  mailArchive: { group: "mail", label: "Archivieren", keys: ["E"] },
  mailDelete: { group: "mail", label: "Löschen", keys: ["Delete"] },
  mailMove: { group: "mail", label: "Verschieben (Ordner wählen)", keys: ["V"] },
  mailPlan: {
    group: "mail",
    label: "Offene Mail auf einen der Vorschläge legen (nur Zeitspur)",
    keys: ["1", "2", "3", "4"],
  },
  mailNext: { group: "mail", label: "Nächste Mail öffnen", keys: ["Ctrl+."], repeat: true },
  mailPrevious: { group: "mail", label: "Vorige Mail öffnen", keys: ["Ctrl+,"], repeat: true },
  mailListNext: { group: "mail", label: "Nächste Zeile", keys: ["ArrowDown"], repeat: true, inList: true },
  mailListPrevious: { group: "mail", label: "Vorige Zeile", keys: ["ArrowUp"], repeat: true, inList: true },
  mailListFirst: { group: "mail", label: "Erste Zeile", keys: ["Home"], inList: true },
  mailListLast: { group: "mail", label: "Letzte Zeile", keys: ["End"], inList: true },
  mailListOpen: { group: "mail", label: "Zeile öffnen", keys: ["Enter"], inList: true },
  mailListToggle: {
    group: "mail",
    label: "Zeile zur Auswahl dazunehmen oder herausnehmen",
    keys: ["Space"],
    inList: true,
  },
  mailExtendNext: {
    group: "mail",
    label: "Auswahl nach unten erweitern",
    keys: ["Shift+ArrowDown"],
    repeat: true,
    inList: true,
  },
  mailExtendPrevious: {
    group: "mail",
    label: "Auswahl nach oben erweitern",
    keys: ["Shift+ArrowUp"],
    repeat: true,
    inList: true,
  },
  mailSelectAll: { group: "mail", label: "Alle Mails auswählen", keys: ["Ctrl+A"], inList: true },
  mailClearSelection: { group: "mail", label: "Auswahl aufheben, in der Zeitspur auch zurück zur Liste", keys: ["Escape"] },
  mailUndo: { group: "mail", label: "Letzte Aktion rückgängig machen", keys: ["Z"] },
  mailSearch: { group: "mail", label: "Mails durchsuchen", keys: ["/", "Ctrl+E"] },
  mailSync: { group: "mail", label: "Abrufen", keys: ["F9"] },

  calendarNew: { group: "calendar", label: "Neuer Termin", keys: ["N", "Ctrl+N"] },
  calendarToday: { group: "calendar", label: "Heute", keys: ["T"] },
  calendarDay: { group: "calendar", label: "Tagesansicht", keys: ["D", "Ctrl+Alt+1"] },
  calendarWeek: { group: "calendar", label: "Wochenansicht", keys: ["W", "Ctrl+Alt+3"] },
  calendarMonth: { group: "calendar", label: "Monatsansicht", keys: ["M", "Ctrl+Alt+4"] },
  calendarPrevious: { group: "calendar", label: "Zurück", keys: ["ArrowLeft", "PageUp"], repeat: true },
  calendarNext: { group: "calendar", label: "Weiter", keys: ["ArrowRight", "PageDown"], repeat: true },
  calendarClose: { group: "calendar", label: "Termindetails schließen", keys: ["Escape"] },
  calendarUndo: {
    group: "calendar",
    label: "Verschieben rückgängig machen (nur klassische Oberfläche)",
    keys: ["Z"],
  },
  calendarSync: { group: "calendar", label: "Abgleichen", keys: ["F9"] },

  contactsNew: { group: "contacts", label: "Neuer Kontakt", keys: ["N", "Ctrl+N"] },
  contactsListNext: {
    group: "contacts",
    label: "Nächster Kontakt",
    keys: ["ArrowDown"],
    repeat: true,
    inList: true,
  },
  contactsListPrevious: {
    group: "contacts",
    label: "Voriger Kontakt",
    keys: ["ArrowUp"],
    repeat: true,
    inList: true,
  },
  contactsSearch: { group: "contacts", label: "Kontakte durchsuchen", keys: ["/", "Ctrl+E"] },
  personClose: { group: "contacts", label: "Seite der Person schließen (nur Zeitspur)", keys: ["Escape"] },
  contactsSync: { group: "contacts", label: "Abgleichen", keys: ["F9"] },
} as const satisfies Record<string, ShortcutDefinition>;

export type ShortcutId = keyof typeof SHORTCUTS;

export const GROUP_LABELS: Record<ShortcutGroup, string> = {
  general: "Allgemein",
  mail: "Mail",
  calendar: "Kalender",
  contacts: "Kontakte",
};

/** Hinweise unter einem Abschnitt der Übersicht, für Kürzel mit der Maus. */
export const GROUP_NOTES: Partial<Record<ShortcutGroup, string>> = {
  mail: "Strg+Klick nimmt eine Mail zur Auswahl dazu oder heraus, Umschalt+Klick wählt alle bis zur angeklickten.",
};

/** Wert für `aria-keyshortcuts` eines Knopfs, der dasselbe tut wie das Kürzel. */
export function ariaShortcuts(id: ShortcutId): string {
  return SHORTCUTS[id].keys.map(ariaChord).join(" ");
}

/** Kurzer Hinweis für `title`, etwa „Archivieren (E)“. */
export function withShortcut(label: string, id: ShortcutId): string {
  return `${label} (${shortcutLabel(id)})`;
}

/** Erste Taste eines Kürzels, etwa „Umschalt+R“. */
export function shortcutLabel(id: ShortcutId): string {
  return chordLabel(SHORTCUTS[id].keys[0]).join("+");
}
