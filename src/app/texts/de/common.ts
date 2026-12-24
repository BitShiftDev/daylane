import { plural } from "../format";
import type { TextsLike } from "../texts-like";

/** Was mehrere Bereiche gleich sagen. */
export const common = {
  cancel: "Abbrechen",
  close: "Schließen",
  discard: "Verwerfen",
  dismiss: "Meldung schließen",
  retry: "Erneut versuchen",
  signInAgain: "Erneut anmelden",
  undo: "Rückgängig",

  allAccounts: "Alle Konten",
  account: (address: string) => `Konto ${address}`,

  /** So heißt etwas ohne Betreff, Titel oder Namen. */
  noSubject: "(kein Betreff)",
  untitled: "(Ohne Titel)",
  unnamed: "(Ohne Namen)",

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
    /** `what` ist einer der beiden Texte darunter. */
    note: (what: string) => `${what} ist noch nicht gespeichert.`,
    event: "Der Termin",
    contact: "Der Kontakt",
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
