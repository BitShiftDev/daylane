import { plural } from "../format";
import type { TextsLike } from "../texts-like";

/** Alle Einstellungsseiten bis auf die Kontenliste (`accounts.ts`), Regeln und Abwesenheitsnotiz. */
export const settings = {
  title: "Einstellungen",
  nav: "Abschnitte der Einstellungen",
  sections: {
    accounts: "Konten",
    general: "Allgemein",
    colors: "Farben",
    mail: "Mail",
    absence: "Abwesenheit",
    rules: "Regeln",
    calendar: "Kalender",
    notifications: "Benachrichtigungen",
    background: "Hintergrund",
  },
  /** Hinter Hinweisen, die nur für eigene Konten gelten. */
  mailboxesElsewhere: "Für geteilte Postfächer stellst du das unter „Konten“ ein.",

  technical: {
    title: "Technische Angaben",
    clientId: "Client-ID",
    notSetUp: "nicht eingerichtet",
    tenant: "Tenant",
    people: "Vorschläge vom Anbieter",
    peopleOn: "Ein (People.Read)",
    peopleOff: "Aus",
    configFile: "Datei für die Anmeldung",
    settingsFile: "Datei für die Einstellungen",
    /** Um `"people": true` herum, samt Leerzeichen. */
    hint: {
      before: "Client-ID, Tenant und die Vorschläge vom Anbieter (",
      after:
        ") stehen in der Datei für die Anmeldung und gelten nach einem Neustart. Die Vorschläge brauchen danach eine neue Anmeldung.",
    },
  },

  general: {
    language: "Sprache",
    displayLanguage: "Anzeigesprache",
    /** Neben den Namen der Sprachen aus `language-names.ts`. */
    systemLanguage: "Wie das System",
    languageHint:
      "Gilt für alle Konten auf diesem Rechner. Beim Wechsel lädt Daylane die Oberfläche neu; eine angefangene Mail liegt danach bei den Entwürfen.",
    languageBlocked:
      "Im Browser wartet gerade eine Anmeldung oder Zustimmung. Schließ sie ab oder brich sie ab, dann lässt sich die Sprache wechseln.",
    look: "Aussehen",
    layout: "Oberfläche",
    layouts: {
      lane: "Zeitspur",
      laneHint: "Der Tag läuft oben, darunter liegt, was offen ist.",
      classic: "Klassisch",
      classicHint: "Ordner, Mailliste und Lesebereich nebeneinander.",
    },
    layoutHint: "Beide zeigen dieselben Mails, Termine und Kontakte. Der Wechsel gilt sofort.",
    theme: "Design",
    themes: { system: "Wie im System", light: "Hell", dark: "Dunkel" },
    mascot: "Dayli anzeigen",
    mascotHint: "Das Maskottchen erscheint in leeren Bereichen, in der Einführung und auf der Anmeldeseite.",
    start: "Start",
    startArea: "Beim Start öffnen",
    lastArea: "Zuletzt genutzter Bereich",
  },

  colors: {
    editFor: "Farben bearbeiten für",
    light: "Hell",
    dark: "Dunkel",
    resetLight: "Helle Farben zurücksetzen",
    resetDark: "Dunkle Farben zurücksetzen",
    hint: "Eigene Farben gelten in der Zeitspur und in der klassischen Oberfläche.",
    nowLight: "Daylane ist gerade hell; diese Farben siehst du jetzt nur im Beispiel.",
    nowDark: "Daylane ist gerade dunkel; diese Farben siehst du jetzt nur im Beispiel.",

    /** Beispiel mit den eigenen Farben. */
    sample: {
      inbox: "Posteingang",
      drafts: "Entwürfe",
      sender: "Anna Berger",
      /** Um den Link herum, samt Leerzeichen. */
      text: { before: "Der Entwurf ist fertig, siehe ", link: "Projektplan", after: "." },
      reply: "Antworten",
      archive: "Archivieren",
    },

    main: "Hauptfarben",
    more: "Weitere Farben",
    groups: {
      surfaces: "Flächen und Nebentext",
      messages: "Meldungen",
      calendar: "Kalender",
    },
    /** Je Farbrolle aus `color-roles.ts`. */
    roles: {
      bg: "Hintergrund",
      ground: "Rahmen",
      text: "Schrift",
      accent: "Akzent",
      "accent-fg": "Schrift auf Akzent",
      "selected-bg": "Auswahl",
      "selected-fg": "Schrift in der Auswahl",
      surface: "Knöpfe und Karten",
      line: "Linien",
      muted: "Nebentext",
      "error-bg": "Fehler",
      "error-fg": "Schrift bei Fehlern",
      "warning-bg": "Warnung",
      "warning-fg": "Schrift bei Warnungen",
      notice: "Punkt für Neues",
      now: "Jetzt",
      "now-fg": "Schrift auf Jetzt",
      slip: "Zettel",
      "slip-line": "Rand der Zettel",
    },
    roleHints: {
      bg: "Unter Listen, Mails und Formularen",
      ground: "Leiste und Ordner in der klassischen Oberfläche",
      accent: "Wichtige Knöpfe, Links und Termine in der Zeitspur",
      "selected-bg": "Gewählte Zeilen und Termine im klassischen Kalender",
      notice: "Am Umschalter, wenn ein anderes Konto Post hat",
      now: "Linie der Uhrzeit und heutiger Tag",
      slip: "Eingeplante Mails und freie Termine in der Zeitspur",
    },
    sky: "Himmel der Zeitspur",

    invalid: "Das ist keine Farbe. Schreib sie als # mit sechs Stellen, etwa #35245c.",
    restore: "Vorgabe wiederherstellen",
    restoreRole: (role: string) => `${role}: Vorgabe wiederherstellen`,
    picker: (role: string) => `${role}, Farbwähler`,

    lowContrast: (minimum: string) => `Schlecht lesbar (gut ist ein Kontrast ab ${minimum} : 1):`,
    contrast: (text: string, surface: string, ratio: string) =>
      `„${text}“ auf „${surface}“: ${ratio} : 1`,
    useDefault: "Vorgabe",
    useDefaultFor: (text: string, surface: string) => `Vorgabe für „${text}“ auf „${surface}“`,
  },

  mail: {
    reading: "Lesen",
    threaded: "Mailliste nach Konversationen gruppieren",
    markRead: "Ungelesene Mails beim Öffnen als gelesen markieren",
    markReadHint: "Sonst bleibt eine Mail ungelesen, bis du sie über „Gelesen“ markierst.",
    sending: "Senden",
    sendDelay: "Bedenkzeit nach „Senden“",
    sendDelayHint: "So lange holt „Rückgängig“ die Mail zurück ins Formular.",
    noSendDelay: "Keine, sofort senden",
    seconds: (n: number) => plural(n, { one: "1 Sekunde", other: `${n} Sekunden` }),
  },

  signatures: {
    title: "Signaturen",
    hint: "Jede Signatur lässt sich für alle Konten verwenden.",
    /** Mit Adresse, wenn es mehrere Konten gibt. */
    empty: (address: string | null) =>
      `Noch keine Signatur. Die erste steht gleich unter neuen Mails, Antworten und Weiterleitungen${address ? ` von ${address}` : ""}.`,
    /** Knopf und zugleich der Name, mit dem eine beginnt. */
    add: "Neue Signatur",
    name: "Name",
    text: "Text der Signatur",
    textHint:
      "Unter der Mail lässt sie sich noch ändern. Umschalt+Enter beginnt eine neue Zeile ohne Abstand.",
    delete: (name: string) => `„${name}“ löschen`,
    deleteQuestion: (name: string) => `Signatur „${name}“ löschen?`,
    /** `accounts` zählt Adressen auf, am Ende vielleicht `signedOut`. */
    deleteDefault: (accounts: string) =>
      `Sie ist Vorgabe für ${accounts}. Dort gilt danach „Keine“.`,
    signedOut: (n: number) =>
      plural(n, { one: "ein abgemeldetes Konto", other: `${n} abgemeldete Konten` }),

    defaults: "Vorgaben für Signaturen",
    defaultsOwner: (address: string) =>
      `Die Vorgaben gelten für ${address}. Ein anderes Konto wählst du oben im Fenster.`,
    newMail: "Neue Mails",
    replies: "Antworten und Weiterleitungen",
    none: "Keine",

    /** So heißt die bisherige einzige; weitere bekommen eine Zahl dahinter. */
    movedName: "Signatur",
  },

  absenceOwner: (address: string) =>
    `Die Notiz gilt für ${address}. Ein anderes Konto wählst du oben im Fenster.`,
  rulesOwner: (address: string) =>
    `Die Regeln gelten für ${address}. Ein anderes Konto wählst du oben im Fenster.`,

  calendar: {
    view: "Ansicht",
    firstDay: "Woche beginnt am",
    dayStart: "Tag und Woche zeigen ab",
    /** Uhrzeit in der Auswahl zu `dayStart`. */
    clock: (time: Date) =>
      `${time.getHours()}:${String(time.getMinutes()).padStart(2, "0")} Uhr`,
    reminders: "Erinnerungen",
    reminder: "Erinnerung für neue Termine",
    allDayReminder: "Erinnerung für neue ganztägige Termine",
  },

  notifications: {
    newMail: "Neue Mails im Posteingang melden",
    newMailHint:
      "Nur solange das Fenster nicht im Vordergrund ist, ab vier Mails in einer Meldung.",
    reminders: "An Termine erinnern",
  },

  background: {
    sync: "Abruf",
    syncInterval: "Neue Mails abrufen",
    syncIntervalHint:
      "Dabei gehen auch wartende Mails und Änderungen hinaus. Weitere Kalender und die Kontakte gleicht Daylane seltener ab.",
    everyMinutes: (n: number) => plural(n, { one: "Jede Minute", other: `Alle ${n} Minuten` }),
    everyHour: "Jede Stunde",
    closing: "Schließen und beenden",
    keepRunning: "Bei geschlossenem Fenster weiterlaufen",
    keepRunningHint:
      "Daylane ruft dann weiter Mails ab und erinnert an Termine. Ein erneuter Start oder ein Klick auf eine Meldung holt das Fenster zurück.",
    quitHint: "Ganz beenden, auch im Hintergrund",
    quit: "Daylane beenden",
  },
};

export type SettingsTexts = TextsLike<typeof settings>;
