import type { TextsLike } from "../texts-like";

/**
 * Suchfeld für Mails, Ordner, Personen und Befehle. `also` sind weitere Wörter,
 * unter denen ein Befehl zu finden ist; niemand sieht sie.
 */
export const finder = {
  label: "Mails, Ordner, Personen und Befehle suchen",
  placeholder: "Suchen oder Befehl",
  results: "Treffer",

  commands: "Befehle",
  folders: "Ordner",
  foldersIn: (account: string) => `Ordner in ${account}`,
  labels: "Labels",
  labelsIn: (account: string) => `Labels in ${account}`,
  people: "Personen",
  mails: "Mails",
  unread: (n: number) => `${n} ungelesen`,
  allMailsWith: (query: string) => `Alle Mails mit „${query}“`,

  newMail: { title: "Neue Mail", also: "schreiben verfassen" },
  newEvent: { title: "Neuer Termin", also: "anlegen Kalender" },
  newContact: { title: "Neuer Kontakt", also: "anlegen Person" },
  syncMail: { title: "Mails abrufen", also: "aktualisieren synchronisieren" },
  newLabel: { title: "Neues Label", also: "anlegen erstellen Gmail" },
  changeLabels: { title: "Labels der offenen Mail ändern", also: "geben vergeben entfernen Gmail" },
  day: { title: "Heute im Kalender", also: "Tag Tagesansicht" },
  week: { title: "Woche im Kalender", also: "Wochenansicht" },
  month: { title: "Monat im Kalender", also: "Monatsansicht" },
  settings: { title: "Einstellungen", also: "Konten Optionen" },
  absence: {
    title: "Abwesenheitsnotiz",
    also: "Urlaub automatische Antwort abwesend Einstellungen",
  },
  shortcuts: { title: "Tastenkürzel", also: "Hilfe Übersicht" },
  showAccount: {
    title: (address: string) => `Konto ${address} zeigen`,
    also: "wechseln umschalten",
  },
  showMailbox: {
    title: (address: string) => `Postfach ${address} zeigen`,
    also: "wechseln umschalten geteilt Konto",
  },
  showAllAccounts: { title: "Alle Konten zeigen", also: "zusammen gemeinsam wechseln umschalten" },

  /** Befehle, die nur die Zeitspur hat. */
  lane: {
    home: { title: "Zu „Angekommen“", also: "Mail Posteingang" },
    everyone: { title: "Alle Personen", also: "Kontakte Verzeichnis" },
    otherLayout: {
      title: "Zur klassischen Oberfläche wechseln",
      also: "alte Layout Ansicht umschalten",
    },
  },
  /** Befehle, die nur die klassische Oberfläche hat. */
  classic: {
    home: { title: "Zur Mail", also: "Posteingang Ordner" },
    everyone: { title: "Alle Kontakte", also: "Personen Verzeichnis Adressbuch" },
    otherLayout: {
      title: "Zur Zeitspur wechseln",
      also: "neue Oberfläche Layout Ansicht umschalten",
    },
    mailsWith: (address: string) => `Mails mit ${address}`,
    showMails: "Mails anzeigen",
  },
};

export type FinderTexts = TextsLike<typeof finder>;
