import { texts } from "../../texts/texts";
import { Chord, ariaChord, chordLabel } from "./key-chord";

/** Abschnitte der Übersicht; ein Bereich sieht nur die Kürzel von „Allgemein“ und seine eigenen. */
export type ShortcutGroup = "general" | "mail" | "calendar" | "contacts";

export interface ShortcutDefinition {
  group: ShortcutGroup;
  keys: readonly Chord[];
  /** Gedrückt halten wiederholt es, etwa beim Blättern durch die Liste. */
  repeat?: boolean;
  /** Wirkt nur, wenn der Fokus in der Liste steht; die Übersicht sagt das. */
  inList?: boolean;
}

/**
 * Alle Tastenkürzel der App, angelehnt an Outlook im Web („Outlook“-Belegung)
 * und, wo es dort Strg-Varianten gibt, an Outlook unter Windows. Strg+Q
 * („gelesen“ in Outlook) fehlt, weil es unter Linux beendet. Was ein Kürzel
 * tut, sagt `shortcutDescription`.
 *
 * Die Bereiche hängen ihre Aktionen über `registerShortcuts` an; mehrere
 * Bereiche dürfen dieselbe Taste nutzen, weil immer nur einer offen ist.
 */
export const SHORTCUTS = {
  help: { group: "general", keys: ["?"] },
  areaMail: { group: "general", keys: ["Ctrl+1"] },
  areaCalendar: { group: "general", keys: ["Ctrl+2"] },
  areaContacts: { group: "general", keys: ["Ctrl+3"] },
  areaSettings: { group: "general", keys: ["Ctrl+4"] },
  toggleSide: { group: "general", keys: ["Ctrl+B"] },
  find: { group: "general", keys: ["Ctrl+K"] },

  mailNew: { group: "mail", keys: ["N", "Ctrl+N"] },
  mailReply: { group: "mail", keys: ["R", "Ctrl+R"] },
  mailReplyAll: { group: "mail", keys: ["Shift+R", "Ctrl+Shift+R"] },
  mailForward: { group: "mail", keys: ["Shift+F", "Ctrl+F"] },
  mailPrint: { group: "mail", keys: ["Ctrl+P"] },
  mailRead: { group: "mail", keys: ["Q"] },
  mailUnread: { group: "mail", keys: ["U", "Ctrl+U"] },
  mailFlag: { group: "mail", keys: ["Insert"] },
  mailArchive: { group: "mail", keys: ["E"] },
  mailDelete: { group: "mail", keys: ["Delete"] },
  mailMove: { group: "mail", keys: ["V"] },
  mailLabel: { group: "mail", keys: ["L"] },
  mailPlan: { group: "mail", keys: ["1", "2", "3", "4"] },
  mailNext: { group: "mail", keys: ["Ctrl+."], repeat: true },
  mailPrevious: { group: "mail", keys: ["Ctrl+,"], repeat: true },
  mailListNext: { group: "mail", keys: ["ArrowDown"], repeat: true, inList: true },
  mailListPrevious: { group: "mail", keys: ["ArrowUp"], repeat: true, inList: true },
  mailListFirst: { group: "mail", keys: ["Home"], inList: true },
  mailListLast: { group: "mail", keys: ["End"], inList: true },
  mailListOpen: { group: "mail", keys: ["Enter"], inList: true },
  mailListToggle: { group: "mail", keys: ["Space"], inList: true },
  mailExtendNext: { group: "mail", keys: ["Shift+ArrowDown"], repeat: true, inList: true },
  mailExtendPrevious: { group: "mail", keys: ["Shift+ArrowUp"], repeat: true, inList: true },
  mailSelectAll: { group: "mail", keys: ["Ctrl+A"], inList: true },
  mailClearSelection: { group: "mail", keys: ["Escape"] },
  mailUndo: { group: "mail", keys: ["Z"] },
  mailSearch: { group: "mail", keys: ["/", "Ctrl+E"] },
  mailSync: { group: "mail", keys: ["F9"] },

  calendarNew: { group: "calendar", keys: ["N", "Ctrl+N"] },
  calendarToday: { group: "calendar", keys: ["T"] },
  calendarDay: { group: "calendar", keys: ["D", "Ctrl+Alt+1"] },
  calendarWeek: { group: "calendar", keys: ["W", "Ctrl+Alt+3"] },
  calendarMonth: { group: "calendar", keys: ["M", "Ctrl+Alt+4"] },
  calendarPrevious: { group: "calendar", keys: ["ArrowLeft", "PageUp"], repeat: true },
  calendarNext: { group: "calendar", keys: ["ArrowRight", "PageDown"], repeat: true },
  calendarClose: { group: "calendar", keys: ["Escape"] },
  calendarUndo: { group: "calendar", keys: ["Z"] },
  calendarSync: { group: "calendar", keys: ["F9"] },

  contactsNew: { group: "contacts", keys: ["N", "Ctrl+N"] },
  contactsListNext: { group: "contacts", keys: ["ArrowDown"], repeat: true, inList: true },
  contactsListPrevious: { group: "contacts", keys: ["ArrowUp"], repeat: true, inList: true },
  contactsSearch: { group: "contacts", keys: ["/", "Ctrl+E"] },
  personClose: { group: "contacts", keys: ["Escape"] },
  contactsSync: { group: "contacts", keys: ["F9"] },
} as const satisfies Record<string, ShortcutDefinition>;

export type ShortcutId = keyof typeof SHORTCUTS;

/** Was das Kürzel tut, für die Übersicht. */
export function shortcutDescription(id: ShortcutId): string {
  return texts.shortcuts.labels[id];
}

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
