import type { TextsLike } from "../texts-like";

/** Umschalter und die Liste der Konten und geteilten Postfächer in den Einstellungen. */
export const accounts = {
  sharedMailbox: "Geteiltes Postfach",

  /** Warum sich ein Konto nicht abgleichen lässt, in zwei, drei Worten. */
  problems: {
    reauthRequired: "Anmeldung abgelaufen",
    consentRequired: "Zustimmung fehlt",
    noAccess: "Kein Zugriff mehr",
  },

  switcher: {
    label: "Konto wechseln",
    showing: (address: string) => `Konto wechseln, gezeigt wird ${address}`,
    showingAll: "Konto wechseln, gezeigt werden alle Konten",
    /** `label` ist einer der beiden Texte darüber. */
    withNews: (label: string) => `${label}. In einem anderen Konto gibt es Neues`,
    /** Hinter der Zahl, nur für Screenreader, samt Leerzeichen. */
    unreadAfter: " ungelesen",
    shown: "wird gezeigt",
    manage: "Konten verwalten",
  },

  ownRegistration: "Eigene App-Registrierung",
  addTitle: "Weiteres Konto",
  addHint:
    "Privat, Schule oder Arbeit, auch aus verschiedenen Organisationen. Jedes Konto behält seine eigenen Mails, Termine, Kontakte und Regeln.",
  add: "Konto hinzufügen",

  signOut: {
    button: "Abmelden",
    confirm: "Abmelden bestätigen",
    /** Ohne Adresse, wenn es nur ein Konto gibt. */
    removes: (address: string | null) =>
      `Abmelden entfernt ${address ?? "das Konto"} und alle auf diesem Rechner davon gespeicherten Mails, Termine und Kontakte, auch noch nicht gesendete Mails und Änderungen, dazu die Regeln des Kontos.`,
    removesMailboxes:
      "Seine geteilten Postfächer verschwinden samt ihren Regeln ebenso aus Daylane.",
    providerKeeps: "Beim Anbieter bleibt alles erhalten.",
    keepsOthers: "Die anderen Konten und die Einstellungen bleiben auch.",
    keepsSettings: "Die Einstellungen bleiben auch.",
  },
  backUpRules: "Regeln vorher als Datei sichern",

  mailboxes: {
    list: "Geteilte Postfächer",
    hint: "Andere sehen, was in einem geteilten Postfach passiert. Deshalb ändert und meldet Daylane dort nur, was du einschaltest.",
    notify: "Neue Mails melden",
    markRead: "Beim Öffnen als gelesen markieren",
    rules: "Regeln anwenden",
    joint: "Unter „Alle Konten“ mit anzeigen",
    remove: "Entfernen",
    confirmRemove: "Entfernen bestätigen",
    removes: (address: string) =>
      `Entfernen löscht, was auf diesem Rechner von ${address} gespeichert ist, auch noch nicht gesendete Mails und Änderungen und die Regeln dafür. Das Postfach selbst bleibt, wie es ist, und dein Konto bleibt angemeldet.`,
  },

  addMailbox: {
    title: "Geteiltes Postfach hinzufügen",
    address: "Adresse des Postfachs",
    addressExample: "info@firma.example",
    checking: "Wird geprüft …",
    submit: "Hinzufügen",
    hint: "Den Zugriff auf das Postfach vergibt deine IT. Beim ersten Mal öffnet sich Microsoft und fragt, ob Daylane geteilte Postfächer lesen und darin senden darf. Daylane lädt nur die Mails des Postfachs, nicht seinen Kalender und seine Kontakte, und ändert darin nichts von selbst.",
    addressMissing: "Bitte die Adresse des Postfachs eintragen.",
    addressInvalid: "Das ist keine vollständige Mailadresse.",
    added: (address: string) => `${address} ist hinzugefügt und steht jetzt im Umschalter.`,
  },
};

export type AccountsTexts = TextsLike<typeof accounts>;
