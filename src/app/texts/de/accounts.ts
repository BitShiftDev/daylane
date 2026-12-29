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
  addMicrosoft: "Microsoft-Konto",

  signOut: {
    button: "Abmelden",
    confirm: "Abmelden bestätigen",
    /** Ohne Adresse, wenn es nur ein Konto gibt. */
    removes: (address: string | null, mailOnly: boolean) =>
      `Abmelden entfernt ${address ?? "das Konto"} und alle auf diesem Rechner davon gespeicherten ${mailOnly ? "Mails" : "Mails, Termine und Kontakte"}, auch noch nicht gesendete Mails und Änderungen, dazu die Regeln des Kontos.`,
    removesMailboxes:
      "Seine geteilten Postfächer verschwinden samt ihren Regeln ebenso aus Daylane.",
    providerKeeps: "Beim Anbieter bleibt alles erhalten.",
    losesLocalCalendar:
      "Die Termine im lokalen Kalender gibt es nur hier. Sie gehen dabei endgültig verloren.",
    keepsOthers: "Die anderen Konten und die Einstellungen bleiben auch.",
    keepsSettings: "Die Einstellungen bleiben auch.",
  },
  /** Schalter an einem IMAP-Konto. */
  localCalendar: {
    label: "Lokaler Kalender",
    hint: "Seine Termine liegen nur auf diesem Rechner. Andere Geräte sehen sie nicht, und einladen lässt sich niemand. Ausschalten blendet ihn nur aus.",
  },
  backUpRules: "Regeln vorher als Datei sichern",

  /** Fenster für ein Konto über IMAP: Adresse, dann Passwort und Server. */
  mailSignIn: {
    open: "Anderes Mailkonto",
    title: "Mailkonto hinzufügen",
    address: "Mailadresse",
    addressExample: "name@anbieter.example",
    addressHint:
      "Für Postfächer, die kein Microsoft-Konto sind. Daylane lädt daraus nur Mails, keinen Kalender und keine Kontakte. Einen lokalen Kalender schaltest du danach unter Einstellungen → Konten ein.",
    addressMissing: "Bitte die Mailadresse eintragen.",
    addressInvalid: "Das ist keine vollständige Mailadresse.",
    next: "Weiter",
    searching: "Server wird gesucht …",
    otherAddress: "Andere Adresse",

    microsoftTitle: "Dieses Postfach liegt bei Microsoft",
    microsoftText: (address: string) =>
      `${address} meldest du im Browser bei Microsoft an. Dann sind auch Kalender und Kontakte dabei.`,
    microsoftButton: "Mit Microsoft anmelden",

    hints: {
      enableImap: (provider: string) =>
        `${provider} lässt Mailprogramme erst zu, wenn du das in den Einstellungen deines Postfachs einschaltest.`,
      appPassword: (provider: string) =>
        `${provider} verlangt hier ein App-Passwort statt deines normalen Passworts. Du erstellst es in deinem Konto beim Anbieter.`,
      mailPassword: (provider: string) =>
        `Bei ${provider} gilt für Mailprogramme ein eigenes Passwort. Du legst es in deinem Konto beim Anbieter fest.`,
    },
    hintLink: "Anleitung im Browser öffnen",

    name: "Dein Name",
    nameHint: "Steht bei Empfängern als Absender. Ohne Namen sehen sie nur die Adresse.",
    password: "Passwort",
    passwordMissing: "Bitte das Passwort eintragen.",
    passwordHint:
      "Das Passwort geht nur an deinen Mailanbieter. Daylane bewahrt es im Schlüsselbund deines Systems auf.",
    server: "Server",
    changeServer: "Server ändern",
    unknownServer:
      "Zu dieser Adresse hat Daylane keine Server gefunden. Sie stehen in den Hilfeseiten deines Anbieters unter „IMAP“ und „SMTP“ oder unter „Posteingangsserver“ und „Postausgangsserver“. Konten von Schule oder Arbeit liegen oft bei Microsoft; die meldest du als Microsoft-Konto an.",
    unknownOutgoing:
      "Den Server zum Senden hat Daylane nicht gefunden. Er steht in den Hilfeseiten deines Anbieters unter „SMTP“ oder „Postausgangsserver“.",
    host: "IMAP-Server",
    hostExample: "imap.anbieter.example",
    hostMissing: "Bitte den Server eintragen.",
    port: "Port",
    portInvalid: "Der Port ist eine Zahl von 1 bis 65535, meist 993.",
    user: "Benutzername",
    userMissing: "Bitte den Benutzernamen eintragen.",
    encrypted: "Die Verbindung ist immer mit TLS verschlüsselt.",
    sending: "Server zum Senden",
    outgoingHost: "SMTP-Server",
    outgoingHostExample: "smtp.anbieter.example",
    outgoingHostMissing: "Bitte den Server zum Senden eintragen.",
    portForSending: "zum Senden",
    outgoingPortInvalid: "Der Port ist eine Zahl von 1 bis 65535, zum Senden meist 465 oder 587.",
    encryption: "Verschlüsselung",
    encryptions: { tls: "SSL/TLS", startTls: "STARTTLS" },
    outgoingUser: "Benutzername zum Senden",
    outgoingUserHint: "Nur nötig, wenn er sich vom Benutzernamen oben unterscheidet.",
    submit: "Anmelden",
    connecting: "Wird angemeldet …",

    renewTitle: "Passwort erneuern",
    renewText: (address: string) =>
      `Der Mailserver nimmt das gespeicherte Passwort für ${address} nicht mehr an. Hast du es geändert, trag hier das neue ein.`,
  },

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
