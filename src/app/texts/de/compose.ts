import type { TextsLike } from "../texts-like";

/** Eine Mail schreiben: Formular, Editor, „Später senden“ und was danach kommt. */
export const compose = {
  /** Vorsilben, wie Outlook sie in dieser Sprache setzt, samt Leerzeichen. */
  replyPrefix: "AW: ",
  forwardPrefix: "WG: ",

  titles: {
    new: "Neue Mail",
    draft: "Entwurf",
    reply: "Antworten",
    replyAll: "Allen antworten",
    forward: "Weiterleiten",
  },
  closeAsDraft: "Schließen und als Entwurf behalten",

  from: "Von",
  sharedMailbox: (address: string) => `${address} (geteiltes Postfach)`,
  to: "An",
  cc: "Cc",
  bcc: "Bcc",
  subject: "Betreff",
  body: "Text der Mail",
  invalidRecipients: (list: string) => `Keine gültige Mailadresse: ${list}`,
  recipientMissing: "Bitte mindestens einen Empfänger angeben.",

  /** Vorschläge beim Tippen eines Empfängers und woher sie kommen. */
  suggestions: "Adressvorschläge",
  sources: {
    contact: "Kontakt",
    recent: "aus deinen Mails",
    directory: "vom Anbieter",
  },

  attachments: "Anhänge",
  attach: "Datei anhängen",
  attaching: "wird angehängt …",
  removeAttachment: (name: string) => `Anhang ${name} entfernen`,
  dropHint: "Dateien hier ablegen, um sie anzuhängen, Bilder im Text, um sie einzufügen",
  tooLarge: (limit: string, files: string) =>
    `Zu groß zum Anhängen (höchstens ${limit}): ${files}`,
  /** Beide Angaben in MB. */
  tooLargeForGmail: (size: number, limit: number) =>
    `Die Mail ist mit ${size} MB zu groß, Gmail nimmt höchstens ${limit} MB an. Anhänge wachsen beim Senden um gut ein Drittel.`,
  attachFailed: (file: string, reason: string) =>
    `„${file}“ konnte nicht angehängt werden: ${reason}`,
  insertFailed: (file: string, reason: string) =>
    `„${file}“ konnte nicht eingefügt werden: ${reason}`,
  imageWithoutId: "Das Bild hat keine Kennung bekommen.",
  /** Dateiname eines eingefügten Bildschirmfotos, ohne Endung. */
  pastedImage: "Bild",

  /** Was der Anbieter unter den eigenen Text setzt; ohne `sender` ist er unbekannt. */
  willForward: (sender: string | null) =>
    `Die Mail von ${sender ?? "dem Absender"} wird samt Anhängen unter deinem Text angehängt.`,
  willQuote: (sender: string | null) =>
    `Die Mail von ${sender ?? "dem Absender"} wird unter deinem Text zitiert.`,
  remoteAttachments: "Die Anhänge, die schon am Entwurf hängen, werden mitgesendet.",

  send: "Senden",
  sendAndDone: "Senden und erledigen",
  onlySend: "Nur senden",
  sendLater: "Später senden",
  insertFreeTimes: "Freie Zeiten einfügen",
  saved: "Entwurf gespeichert",
  notSaved: "Entwurf nicht gespeichert",
  saveFailed: "Der Entwurf ließ sich nicht speichern.",
  closeFailed: (reason: string) =>
    `Der Entwurf ließ sich nicht speichern: ${reason} Die Mail bleibt offen, damit dein Text nicht verloren geht.`,

  later: {
    title: "Wann soll die Mail hinausgehen?",
    choose: "Zu dieser Zeit senden",
    hint: "Dafür muss Daylane dann laufen. Sonst geht die Mail beim nächsten Start hinaus.",
    missing: "Bitte Tag und Uhrzeit angeben.",
    past: "Dieser Zeitpunkt ist schon vorbei.",
  },

  /** Neben „Rückgängig“; `subject` kann leer sein. */
  sendsSoon: (subject: string) =>
    `${subject ? `„${subject}“` : "Die Mail"} wird gleich gesendet`,
  /** `when` wie aus `planLabel`, etwa „morgen um 08:00“. */
  sendsAt: (subject: string, when: string) =>
    `${subject ? `„${subject}“` : "Die Mail"} wird ${when} gesendet`,
  discarded: (subject: string) => (subject ? `„${subject}“ verworfen` : "Mail verworfen"),

  /** Menü rechts in der Werkzeugleiste. */
  signature: {
    label: "Signatur",
    chosen: "gewählt",
    manage: "Signaturen verwalten …",
  },

  /** Werkzeugleiste des Editors, auch für Signatur, Abwesenheitsnotiz und Termine. */
  editor: {
    toolbar: (field: string) => `Formatierung: ${field}`,
    bold: "Fett (Strg+B)",
    italic: "Kursiv (Strg+I)",
    underline: "Unterstrichen (Strg+U)",
    bulletList: "Aufzählung",
    orderedList: "Nummerierung",
    blockquote: "Zitat",
    image: "Bild einfügen",
    undo: "Rückgängig",
    undoHint: "Rückgängig (Strg+Z)",
    redo: "Wiederholen",
    redoHint: "Wiederholen (Strg+Umschalt+Z)",
  },
};

export type ComposeTexts = TextsLike<typeof compose>;
