import { plural } from "../format";
import type { TextsLike } from "../texts-like";

/** Kontakte beider Oberflächen: Liste, Details, Formular und der gemeinsame Verlauf. */
export const contacts = {
  newContact: "Neuer Kontakt",
  all: "Alle Kontakte",
  /** Name des Standardordners, den Graph ohne Namen liefert. */
  defaultFolder: "Kontakte",
  folders: "Kontaktordner",
  listWidth: "Breite der Kontaktliste",
  folderIn: (folder: string, account: string) => `${folder} in ${account}`,
  /** Ordner in der Auswahl der Zeitspur. */
  folderCount: (folder: string, n: number) => `${folder} (${n})`,
  folderCountIn: (folder: string, n: number, account: string) => `${folder} (${n}) in ${account}`,

  search: "Kontakte durchsuchen",
  found: (n: number) => `${n} Treffer`,
  count: (n: number) => plural(n, { one: "1 Kontakt", other: `${n} Kontakte` }),
  details: "Kontaktdetails",

  /** Leere Bereiche (`contacts-empty.ts`). */
  empty: {
    selection: "Kein Kontakt ausgewählt",
    selectionHint: "Wähle links einen Kontakt aus oder lege mit N einen neuen an.",
    search: "Keine Treffer",
    searchHint: "Gesucht wird nach Wortanfängen in Name, Mailadresse, Firma und Telefonnummer.",
    firstSync: "Kontakte werden abgeglichen …",
    folder: "Keine Kontakte in diesem Ordner",
    none: "Noch keine Kontakte",
    noneHint: "Kontakte aus deinem Konto erscheinen hier nach dem Abgleich. Mit N legst du einen an.",
  },

  write: "Mail schreiben",
  writeTo: (address: string) => `Mail an ${address}`,
  /** `trash` ist der Name des Ordners samt Anführungszeichen (`trashName`). */
  deleteQuestion: (name: string, trash: string) =>
    `„${name}“ löschen? Der Kontakt landet beim Anbieter in ${trash}.`,

  /** Beschriftungen in den Details, vor dem Wert oder als Name eines Symbols. */
  fields: {
    email: "Mailadresse",
    phone: "Telefon",
    chat: "Chat",
    work: "Arbeit",
    website: "Webseite",
    address: "Anschrift",
    birthday: "Geburtstag",
    personal: "Persönlich",
    categories: "Kategorien",
    folder: "Ordner",
    notes: "Notizen",

    company: "Firma",
    department: "Abteilung",
    jobTitle: "Position",
    profession: "Beruf",
    office: "Büro",
    manager: "Vorgesetzte/r",
    assistant: "Assistenz",
    nickname: "Spitzname",
    partner: "Partner/in",
  },
  /** Art einer Telefonnummer oder Anschrift. */
  kinds: { mobile: "Mobil", business: "Geschäftlich", home: "Privat", other: "Weitere" },

  form: {
    editTitle: "Kontakt bearbeiten",
    name: "Name",
    givenName: "Vorname",
    middleName: "Zweiter Vorname",
    surname: "Nachname",
    title: "Titel",
    titleExample: "z. B. Dr.",
    displayName: "Anzeigename",
    displayNameAutomatic: "(aus dem Namen)",
    reach: "Mail und Telefon",
    email: "Mail",
    email2: "Mail 2",
    email3: "Mail 3",
    business2: "Geschäftlich 2",
    home2: "Privat 2",
    street: "Straße",
    postalCodeAndCity: "PLZ und Ort",
    state: "Bundesland",
    country: "Land",
    /** Überschrift und Felder ohne sichtbares Label, je Anschrift. */
    addresses: {
      business: {
        title: "Anschrift geschäftlich",
        postalCode: "Postleitzahl geschäftlich",
        city: "Ort geschäftlich",
      },
      home: {
        title: "Anschrift privat",
        postalCode: "Postleitzahl privat",
        city: "Ort privat",
      },
    },
    nameMissing: "Bitte einen Namen, eine Firma oder eine Mailadresse angeben.",
    emailInvalid: (address: string) => `„${address}“ ist keine gültige Mailadresse.`,
  },

  /** Mails und Termine mit einer Person, neben dem Kontakt und auf ihrer Seite in der Zeitspur. */
  history: {
    events: "Nächste Termine",
    noEvents: "Kein gemeinsamer Termin in Sicht.",
    moreEvents: "Weitere Termine anzeigen",
    mails: "Letzte Mails",
    noMails: "Noch keine Mails.",
    moreMails: "Weitere Mails anzeigen",
    mailCount: (n: number) => `${n} Mails`,
    /** Vorschau einer eigenen Mail. */
    own: (preview: string) => `Du: ${preview}`,
    noAddress:
      "Ohne Mailadresse lassen sich Mails und Termine nicht zuordnen. Ergänze sie unter „Bearbeiten“.",
  },
};

export type ContactsTexts = TextsLike<typeof contacts>;
