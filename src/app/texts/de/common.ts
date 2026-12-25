import { plural } from "../format";
import type { TextsLike } from "../texts-like";

/** Was mehrere Bereiche gleich sagen. */
export const common = {
  back: "Zurück",
  cancel: "Abbrechen",
  close: "Schließen",
  closeDetails: "Details schließen",
  confirmDelete: "Löschen bestätigen",
  delete: "Löschen",
  discard: "Verwerfen",
  dismiss: "Meldung schließen",
  edit: "Bearbeiten",
  loading: "Wird geladen …",
  retry: "Erneut versuchen",
  save: "Speichern",
  saving: "Wird gespeichert …",
  signInAgain: "Erneut anmelden",
  showMore: "Weitere anzeigen",
  undo: "Rückgängig",

  sync: "Abgleichen",
  syncing: "Wird abgeglichen …",
  /** Eigene Änderung an einem Termin oder Kontakt, die der Anbieter noch nicht hat. */
  syncingChange: "Wird mit Microsoft abgeglichen …",

  allAccounts: "Alle Konten",
  account: (address: string) => `Konto ${address}`,

  /** Name im Satz, samt Anführungszeichen. */
  quoted: (name: string) => `„${name}“`,

  /** So heißt etwas ohne Betreff, Titel oder Namen. */
  noSubject: "(kein Betreff)",
  untitled: "(Ohne Titel)",
  unnamed: "(Ohne Namen)",

  /** Datei bis 1023 Byte; darüber sind es KB, MB und GB (`file-size.ts`). */
  bytes: (n: number) => `${n} Byte`,

  /** Namen der Felder für Datum und Uhrzeit. */
  dateField: "Tag",
  timeField: "Uhrzeit",
  today: "Heute",
  tomorrow: "Morgen",
  /** Zeitpunkt mitten im Satz (`planLabel`); `day` ist „Montag“ oder „4. Januar“. */
  moments: {
    today: (time: string) => `heute um ${time}`,
    tomorrow: (time: string) => `morgen um ${time}`,
    day: (day: string, time: string) => `am ${day} um ${time}`,
  },

  /** Erinnerung an einen Termin, im Formular und in den Einstellungen. */
  reminder: {
    none: "Keine",
    atStart: "Zu Beginn",
    minutes: (n: number) => plural(n, { one: "1 Minute vorher", other: `${n} Minuten vorher` }),
    hours: (n: number) => plural(n, { one: "1 Stunde vorher", other: `${n} Stunden vorher` }),
    days: (n: number) => plural(n, { one: "1 Tag vorher", other: `${n} Tage vorher` }),
    weeks: (n: number) => plural(n, { one: "1 Woche vorher", other: `${n} Wochen vorher` }),
  },

  /** Rückfrage, bevor ein Formular mit Eingaben verschwindet (`unsaved-question.ts`). */
  unsaved: {
    title: "Eingaben verwerfen?",
    /** `what` ist einer der Texte darunter oder zählt mehrere auf. */
    note: (what: string, several: boolean) =>
      `${what} ${several ? "sind" : "ist"} noch nicht gespeichert.`,
    event: "Der Termin",
    contact: "Der Kontakt",
    mail: "Die Mail",
    rule: "Die Regel",
    autoReply: "Die Abwesenheitsnotiz",
    keep: "Weiter bearbeiten",
  },

  /** Fehler, deren Text die Oberfläche statt des Kerns bestimmt (`command-error.ts`). */
  errors: {
    signedOut: "Nicht angemeldet",
    reauthRequired: "Die Anmeldung ist abgelaufen. Bitte melde dich erneut an.",
    network: (reason: string) => `Keine Verbindung zu Microsoft: ${reason}`,
  },
};

export type CommonTexts = TextsLike<typeof common>;
