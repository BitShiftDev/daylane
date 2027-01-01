import type { TextsLike } from "../texts-like";

/** Tastenkürzel: Namen der Tasten, die Übersicht und was jedes Kürzel tut. */
export const shortcuts = {
  title: "Tastenkürzel",
  hint: "Kürzel ohne Strg wirken nicht, solange man in einem Feld oder im Editor schreibt.",
  inList: "(in der Liste)",
  or: "oder",

  groups: {
    general: "Allgemein",
    mail: "Mail",
    calendar: "Kalender",
    contacts: "Kontakte",
  },
  /** Unter dem Abschnitt „Mail“, für Kürzel mit der Maus. */
  mailNote:
    "Strg+Klick nimmt eine Mail zur Auswahl dazu oder heraus, Umschalt+Klick wählt alle bis zur angeklickten.",

  /** Tasten, wie sie auf der Tastatur stehen; Schlüssel sind Werte von `KeyboardEvent.key`. */
  keys: {
    Ctrl: "Strg",
    Alt: "Alt",
    Shift: "Umschalt",
    PageUp: "Bild ↑",
    PageDown: "Bild ↓",
    Delete: "Entf",
    Insert: "Einfg",
    Escape: "Esc",
    Enter: "Enter",
    Home: "Pos1",
    End: "Ende",
    " ": "Leertaste",
  },

  /** Je Eintrag aus `shortcut-catalog.ts`. */
  labels: {
    help: "Diese Übersicht",
    areaMail: "Zur Mail",
    areaCalendar: "Zum Kalender",
    areaContacts: "Zu den Kontakten",
    areaSettings: "Zu den Einstellungen",
    toggleSide: "Seitenleiste ein- oder ausblenden (nur klassische Oberfläche)",
    find: "Suche nach Mails, Ordnern, Personen und Befehlen",

    mailNew: "Neue Mail",
    mailReply: "Antworten",
    mailReplyAll: "Allen antworten",
    mailForward: "Weiterleiten",
    mailPrint: "Drucken",
    mailRead: "Als gelesen markieren",
    mailUnread: "Als ungelesen markieren",
    mailFlag: "Kennzeichnen oder Kennzeichnung entfernen",
    mailArchive: "Archivieren",
    mailDelete: "Löschen",
    mailLabel: "Labels geben und nehmen (nur bei Gmail)",
    mailMove: "Verschieben (Ordner wählen)",
    mailPlan: "Offene Mail auf einen der Vorschläge legen (nur Zeitspur)",
    mailNext: "Nächste Mail öffnen",
    mailPrevious: "Vorige Mail öffnen",
    mailListNext: "Nächste Zeile",
    mailListPrevious: "Vorige Zeile",
    mailListFirst: "Erste Zeile",
    mailListLast: "Letzte Zeile",
    mailListOpen: "Zeile öffnen",
    mailListToggle: "Zeile zur Auswahl dazunehmen oder herausnehmen",
    mailExtendNext: "Auswahl nach unten erweitern",
    mailExtendPrevious: "Auswahl nach oben erweitern",
    mailSelectAll: "Alle Mails auswählen",
    mailClearSelection: "Auswahl aufheben, in der Zeitspur auch zurück zur Liste",
    mailUndo: "Letzte Aktion rückgängig machen",
    mailSearch: "Mails durchsuchen",
    mailSync: "Abrufen",

    calendarNew: "Neuer Termin",
    calendarToday: "Heute",
    calendarDay: "Tagesansicht",
    calendarWeek: "Wochenansicht",
    calendarMonth: "Monatsansicht",
    calendarPrevious: "Zurück",
    calendarNext: "Weiter",
    calendarClose: "Termindetails schließen",
    calendarUndo: "Verschieben rückgängig machen (nur klassische Oberfläche)",
    calendarSync: "Abgleichen",

    contactsNew: "Neuer Kontakt",
    contactsListNext: "Nächster Kontakt",
    contactsListPrevious: "Voriger Kontakt",
    contactsSearch: "Kontakte durchsuchen",
    personClose: "Seite der Person schließen (nur Zeitspur)",
    contactsSync: "Abgleichen",
  },
};

export type ShortcutsTexts = TextsLike<typeof shortcuts>;
