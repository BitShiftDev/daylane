import type { TextsLike } from "../texts-like";

/** Anmeldeseite, eigene App-Registrierung und die Leiste zu einer laufenden oder gescheiterten Anmeldung. */
export const signIn = {
  statusUnreadable: "Status konnte nicht gelesen werden.",
  footnote: "Daylane ist Open Source unter der GPL-3.0.",
  /** Unter der Sprachwahl, solange im Browser eine Anmeldung wartet. */
  languageBlocked:
    "Die Sprache lässt sich wieder wechseln, sobald die Anmeldung fertig oder abgebrochen ist.",

  hero: {
    claim: "Mail, Kalender und Kontakte.",
    claimAccent: "Auf einer Spur.",
    sub: "Ein schneller Desktop-Client für Microsoft-Konten und Postfächer anderer Anbieter – lokal zwischengespeichert und auch offline nutzbar.",
    mail: "Mail",
    mailText: "Unterhaltungen, Entwürfe und Suche",
    calendar: "Kalender",
    calendarText: "Termine, Serien und Erinnerungen",
    people: "Personen",
    peopleText: "Was offen ist, was kommt, was war",
    contacts: "Kontakte",
    contactsText: "Adressbuch und Geburtstage",
  },

  setAside: {
    title: "Daylane beginnt mit leeren Daten",
    text: "Die bisherige lokale Datenbank ließ sich nicht öffnen: Sie passt nicht zum Schlüssel im Schlüsselbund oder ist beschädigt. Mails, Termine und Kontakte lädt Daylane nach dem Anmelden neu. Nicht gesendete Mails, deine Mail-Regeln und Termine aus lokalen Kalendern stehen nur in der alten Datei. Sie ist nicht gelöscht, sondern liegt hier:",
  },

  setup: {
    eyebrow: "Einrichtung",
    title: "Client-ID fehlt",
    lead: "Für Microsoft-Konten braucht Daylane die Client-ID einer App-Registrierung in Microsoft Entra. So richtest du sie ein:",
    copyId: "Client-ID aus der App-Registrierung in Microsoft Entra kopieren.",
    enterId: "In diese Datei eintragen:",
    restart: "Daylane neu starten.",
    /** Um die Namen der beiden Umgebungsvariablen herum, samt Leerzeichen. */
    variables: { before: "Alternativ über die Umgebungsvariablen ", between: " und ", after: "." },
    reason: (problem: string) => `Grund: ${problem}`,
  },

  eyebrow: "Willkommen",
  title: "Anmelden",
  lead: "Melde dich mit deinem Microsoft-Konto an, um Mail, Kalender und Kontakte zu laden.",
  button: "Mit Microsoft anmelden",
  inBrowser: "Die Anmeldung läuft in deinem Browser, direkt bei Microsoft.",
  passwordSafe:
    "Dein Microsoft-Passwort sieht Daylane nie. Zugangsschlüssel liegen im Schlüsselbund deines Systems.",

  /** Unter der Karte, für Postfächer bei anderen Anbietern. */
  other: {
    title: "Kein Microsoft-Konto?",
    text: "Postfächer bei anderen Anbietern meldest du mit Adresse und Passwort an.",
  },

  waiting: {
    title: "Warte auf Microsoft …",
    text: "Im Browser hat sich die Anmeldeseite von Microsoft geöffnet. Nach der Anmeldung geht es hier automatisch weiter.",
    adminHint:
      "Verlangt sie dort die Genehmigung eines Administrators, geh zurück zur App oder brich hier ab; Daylane zeigt dann, was deine IT tun muss.",
    stepOpened: "Anmeldeseite im Browser geöffnet",
    stepSignIn: "Bei Microsoft anmelden und Zugriff erlauben",
    stepReturn: "Zurück zu Daylane – das geht von selbst",
  },

  ownRegistration: {
    summary: "Mit eigener App-Registrierung anmelden",
    hint: "Nur nötig, wenn deine IT Daylane selbst registriert hat. Beide Angaben bekommst du von ihr.",
    clientId: "Client-ID",
    clientIdMissing: "Bitte die Client-ID eintragen.",
    clientIdInvalid: "Eine Client-ID sieht aus wie 00000000-0000-0000-0000-000000000000.",
    /** Um den Tenant herum, samt Leerzeichen. */
    fixedTenant: { before: "Diese Installation lässt nur Konten aus ", after: " zu." },
    tenant: "Tenant",
    tenantExample: "firma.example",
    tenantHint: "Tenant-ID oder Domain deiner Organisation.",
    tenantMissing: "Bitte Tenant-ID oder Domain eintragen.",
    tenantInvalid: "Das ist keine Tenant-ID und keine Domain.",
    submit: "Anmelden",
  },

  notice: {
    signingIn:
      "Warte auf Microsoft … Melde dich im Browser an, danach geht es hier von selbst weiter.",
    allowing: "Warte auf Microsoft … Stimme im Browser zu, danach geht es hier von selbst weiter.",
    adminConsentTitle: "Deine Organisation muss Daylane erst freigeben",
    adminConsentQuestion: "Verlangt Microsoft die Genehmigung eines Administrators?",
    otherAccount: (reason: string) => `${reason}. Geändert hat sich nichts.`,
    again: "Noch einmal",
    addAccount: "Als weiteres Konto hinzufügen",
    tryAgain: "Noch einmal versuchen",
    signInAgain: "Noch einmal anmelden",
  },

  adminConsent: {
    sendLink: "Schick deiner IT diesen Link:",
    copyLink: "Link kopieren",
    copied: "Kopiert",
    linkCopied: "Link kopiert",
    approve:
      "Dort meldet sich jemand an, der Anwendungen für alle freigeben darf, etwa ein Cloudanwendungsadministrator, und stimmt zu. Dass der Browser danach eine Seite nicht findet, ist normal.",
    retry: "Versuch es hier noch einmal.",
    note: "Daylane sieht damit weiter nur, was dein Konto auch in Outlook öffnen darf. Manche Organisationen verlangen statt der Freigabe eine eigene App-Registrierung; deren Client-ID trägst du beim Anmelden ein.",
  },
};

export type SignInTexts = TextsLike<typeof signIn>;
