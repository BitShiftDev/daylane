import { countOf, plural } from "../format";
import type { TextsLike } from "../texts-like";

const mails = (n: number) => countOf(n, { one: "Mail", other: "Mails" });
const rulesOf = (n: number) => countOf(n, { one: "Regel", other: "Regeln" });

/** Bedingung oder Ausnahme im Editor; `number` ist „2“ oder „2.1“. */
function item(noun: string) {
  return {
    name: noun,
    add: `${noun} hinzufügen`,
    numbered: (number: string) => `${noun} ${number}`,
    remove: (number: string) => `${noun} ${number} entfernen`,
  };
}

/** Lauf über vorhandene Mails; `count` zählt mit Wort, auch „Keine Mail“. */
function job(count: (n: number) => string, verb: string, rest: string) {
  return {
    /** Für Screenreader am Anfang. */
    started: (total: number) =>
      plural(total, { one: `${count(total)} wird ${verb}.`, other: `${count(total)} werden ${verb}.` }),
    /** `done` ist schon als Zahl geschrieben. */
    running: (done: string, total: number) => `${done} von ${count(total)} ${verb} …`,
    done: (changed: number) => `${count(changed)} ${verb}.`,
    cancelled: (changed: number) => `Abgebrochen. ${count(changed)} ${verb}, ${rest}.`,
    failed: (changed: number) =>
      `Das hat nicht ganz geklappt. ${count(changed)} ${verb}, ${rest}.`,
  };
}
const someMails = (n: number) => (n === 0 ? "Keine Mail" : mails(n));
const someTexts = (n: number) =>
  n === 0 ? "Kein Mailtext" : countOf(n, { one: "Mailtext", other: "Mailtexte" });
const UNCHANGED = "der Rest blieb unverändert";

/** Mails, die eine Vorschau nicht beurteilen kann, weil ihr Text fehlt. */
const missingText = (n: number) =>
  plural(n, {
    one: "Bei 1 Mail ist der Text noch nicht geladen, sie zählt hier nicht mit.",
    other: `Bei ${mails(n)} ist der Text noch nicht geladen, sie zählen hier nicht mit.`,
  });

/** Mail-Regeln. Die Sätze zu Bedingungen und Aktionen stehen in `rule-sentences.ts`. */
export const rules = {
  newRule: "Neue Regel",
  mails,
  unknownSender: "Unbekannt",
  allActive: "Alle aktiven Regeln",
  /** Hinter dem Namen einer ausgeschalteten Regel, samt Leerzeichen. */
  pausedAfter: " (pausiert)",
  /** Vor den Aktionen; `then` aus `ruleSentences.then`. */
  then: (then: string) => `Dann ${then}`,
  /** `because` aus `ruleSentences.because`. */
  reason: (because: string) => `Grund: ${because}`,
  missingText,

  /** Regeln in den Einstellungen. */
  list: {
    running:
      "Regeln gelten für neue Mails im Posteingang, von oben nach unten, solange Daylane läuft. Verschiebt eine Regel eine Mail, lassen die folgenden sie dort.",
    empty:
      "Regeln sortieren neue Mails im Posteingang von selbst, solange Daylane läuft. Was inzwischen ankam, holen sie beim nächsten Start nach.",
    loading: "Regeln werden geladen …",
    /** In einem Konto, dessen Mails sich nur ansehen lassen. */
    unavailable: "Für dieses Konto gibt es noch keine Regeln, denn Daylane kann seine Mails bisher nur anzeigen.",
    earlier: (rule: string) => `„${rule}“ früher anwenden`,
    later: (rule: string) => `„${rule}“ später anwenden`,
    moved: (rule: string, place: number, total: number) =>
      `„${rule}“ ist jetzt an Platz ${place} von ${total}.`,
    apply: (rule: string) => `„${rule}“ anwenden`,
    delete: (rule: string) => `„${rule}“ löschen`,
    deleteQuestion: (rule: string) =>
      `Die Regel „${rule}“ löschen? Schon sortierte Mails bleiben, wo sie sind, und stehen weiter im Verlauf.`,
    halted: (problem: string) => `Angehalten: ${problem}`,

    existing: "Aufräumen und Verlauf",
    tidyHint:
      "Regeln auf Mails anwenden, die schon da sind. Du siehst vorher, was sich ändert.",
    openTidy: "Aufräumen …",
    historyHint: "Was die Regeln getan haben und warum, mit „Rückgängig“.",
    openHistory: "Anzeigen",

    more: "Vorschläge und Sicherung",
    suggest: "Regeln vorschlagen",
    suggestHint:
      "Räumst du Mails eines Absenders mehrmals gleich weg, bietet Daylane dafür eine Regel an. Was du wegräumst, merkt es sich nur auf diesem Gerät und höchstens 90 Tage. Ausschalten löscht es.",
    files: "Sichern und laden",
    filesHint:
      "Abmelden löscht deine Regeln, eine Datei bewahrt sie auf. Sie ist nicht verschlüsselt und enthält Adressen und Ordnernamen aus deinen Regeln.",
    openImport: "Aus Datei laden …",
    loaded: (n: number) => `${rulesOf(n)} geladen.`,
  },

  /** Geteiltes Postfach, in dem noch keine Regeln gelten. */
  resting: {
    label: "Regeln ruhen",
    text: "In diesem geteilten Postfach ruhen die Regeln, denn alle sehen, was sie ändern. Eingeschaltet gelten sie für Mails, die ab dann ankommen.",
    turnOn: "Regeln anwenden",
  },

  editor: {
    edit: "Regel bearbeiten",
    /** Die vier Teile lesen sich mit den Feldern dahinter wie ein Satz. */
    when: "Wenn",
    except: "Außer",
    timing: "Wann",
    then: "Dann",

    condition: item("Bedingung"),
    exception: item("Ausnahme"),
    group: item("Gruppe"),
    groupHint: "Mehrere Bedingungen, die zusammen beurteilt werden",
    /** Zwischen den Teilen einer Gruppe und zwischen mehreren Texten. */
    and: "und",
    or: "oder",

    mode: "Wie viele Bedingungen zutreffen müssen",
    modes: { all: "alle Bedingungen zutreffen", any: "mindestens eine Bedingung zutrifft" },
    subMode: "Wie viel davon zutreffen muss",
    subModes: {
      all: "alles davon trifft zu",
      any: "mindestens eins davon trifft zu",
      none: "nichts davon trifft zu",
    },
    field: "Was geprüft wird",
    comparison: "Vergleich",
    text: "Text",
    placeholders: {
      subject: "Text im Betreff",
      body: "Text in der Mail",
      domain: "firma.de",
      person: "Name oder Adresse",
    },
    senderHint: "Daylane erkennt das an der Adresse, etwa „noreply“ oder „newsletter“.",
    /** `link` ist das Wort auf dem Knopf, „und“ oder „oder“. */
    addValue: (link: string) => `${link}: weiteren Eintrag hinzufügen`,
    removeValue: (value: string) => `„${value}“ entfernen`,

    fromThisMail: "Aus dieser Mail:",
    offers: {
      address: (address: string) => `Nur ${address}`,
      domain: (domain: string) => `Alle von ${domain}`,
      subject: (subject: string) => `Betreff enthält „${subject}“`,
      attachment: "Mit Anhang",
    },

    timingLabel: "Wann die Regel greift",
    now: "sofort beim Eintreffen",
    later: "erst einige Tage später",
    /** „nach [7] Tagen“: vor und hinter dem Zahlenfeld. */
    after: "nach",
    days: (n: number) => plural(n, { one: "Tag", other: "Tagen" }),
    daysLabel: "Tage nach dem Eintreffen",
    onlyRead: "Nur, wenn ich sie bis dahin gelesen habe",
    laterHint:
      "Gilt für Mails, die ab jetzt ankommen. Gekennzeichnete und eingeplante bleiben liegen.",

    place: "Wohin mit der Mail",
    /** `trash` ist der Name des Ordners samt Anführungszeichen (`trashName`). */
    places: (_trash: string) => ({
      move: "in einen Ordner verschieben",
      archive: "archivieren",
      trash: "in den Papierkorb",
      stay: "im Posteingang lassen",
    }),
    target: "Zielordner",
    chooseFolder: "Ordner wählen …",
    categories: "Kategorien vergeben",
    category: "Kategorie",
    categoryName: "Name der Kategorie",
    usedCategories: "Schon benutzte Kategorien",
    stop: "Danach keine weiteren Regeln anwenden",
    name: "Name",
    namePlaceholder: "Name der Regel",

    /** Was zum Speichern noch fehlt. */
    problems: {
      noCondition: "Bitte mindestens eine Bedingung angeben.",
      noText: "Bei einer Bedingung fehlt noch der Text.",
      onlyNone:
        "„Nichts davon“ reicht allein nicht: Es braucht auch eine Bedingung, die zutreffen muss.",
      days: (max: number) => `Bitte zwischen 1 und ${max} Tagen warten.`,
      noFolder: "Bitte einen Zielordner wählen.",
      noAction: "Bitte wählen, was mit den Mails geschehen soll.",
    },
  },

  /** Fenster „Neue Regel“ über den Mails, nach dem Speichern. */
  saved: {
    title: "Regel gespeichert",
    /** `resting`: Im geteilten Postfach gelten noch keine Regeln. */
    text: (resting: boolean) =>
      `Sie gilt ${resting ? "dann" : "ab jetzt"} für neue Mails im Posteingang. Ändern oder pausieren kannst du sie in den Einstellungen unter „Regeln“.`,
    finish: "Fertig",
    applyToExisting: "Auf vorhandene Mails anwenden …",
  },

  preview: {
    title: "Vorschau",
    incomplete:
      "Sobald eine Bedingung vollständig ist, stehen hier die Mails, auf die sie zutrifft.",
    searching: "Der Posteingang wird durchsucht …",
    empty: "Der Posteingang ist leer, es gibt nichts zu vergleichen.",
    none: (checked: number) =>
      `Trifft auf keine der ${plural(checked, { one: `${checked} Mail`, other: `${checked} Mails` })} im Posteingang zu.`,
    some: (matched: number, checked: number) =>
      `Trifft auf ${matched} von ${plural(checked, { one: `${checked} Mail`, other: `${checked} Mails` })} im Posteingang zu. Sie bleiben liegen, bis du „Vorhandene Mails aufräumen“ wählst.`,
    missingText: (n: number) =>
      `${missingText(n)} Beim Aufräumen kannst du ${plural(n, { one: "ihn", other: "die Texte" })} laden.`,
    /** Eine frühere Regel gilt für diese Mail zuerst. */
    preempted: (rule: string) => `Hier käme „${rule}“ zuvor.`,
    newest: (n: number) => `Gezeigt sind die ${n} neuesten.`,
  },

  tidy: {
    title: "Vorhandene Mails aufräumen",
    rule: "Regel",
    folder: "Ordner",
    searching: "Der Ordner wird durchsucht …",
    empty: "Der Ordner ist leer.",
    none: (checked: number) => `Geprüft: ${mails(checked)}. Hier gibt es nichts aufzuräumen.`,
    /** `matched` ist schon als Zahl geschrieben, `n` dieselbe Zahl. */
    some: (matched: string, n: number, checked: number) =>
      `${matched} von ${mails(checked)} ${plural(n, { one: "würde", other: "würden" })} sich ändern.`,
    stale:
      "Der Ordner ließ sich gerade nicht abgleichen. Geprüft sind die Mails, die Daylane schon kennt.",
    loadTexts: "Texte laden und prüfen",
    planned: (n: number) =>
      plural(n, {
        one: `${mails(n)} bleibt liegen, weil du sie eingeplant hast.`,
        other: `${mails(n)} bleiben liegen, weil du sie eingeplant hast.`,
      }),
    byRule: "Treffer je Regel",
    ofRule: (rule: string, n: number) => `${rule}: ${mails(n)}`,
    hits: "Mails, die sich ändern würden",
    submit: "Aufräumen",
    submitCount: (n: number) => `${mails(n)} aufräumen`,
    busy: "Es läuft schon ein Durchgang. Danach geht es hier weiter.",
  },

  /** Fortschritt und Ergebnis eines Laufs. */
  jobs: {
    progress: "Fortschritt",
    waiting:
      "Der Anbieter ist gerade nicht erreichbar oder bremst. Es geht von selbst weiter, solange Daylane läuft.",
    sort: job(someMails, "aufgeräumt", UNCHANGED),
    undo: job(someMails, "zurückgesetzt", UNCHANGED),
    load: job(someTexts, "geladen", "der Rest fehlt noch"),
  },

  history: {
    title: "Verlauf",
    which: "Welche Regel",
    all: "Alle Regeln",
    hint: "Einträge bleiben 90 Tage oder bis es die Mail nicht mehr gibt. Rückgängig machen lässt sich alles, was seitdem niemand verändert hat.",
    loading: "Der Verlauf wird geladen …",
    empty: "Noch hat keine Regel eine Mail sortiert.",
    emptyForRule: "Diese Regel hat noch keine Mail sortiert.",
    older: "Ältere anzeigen",

    /** Eine Zeile: „„Tickets“: nach „Projekte“ verschoben“; `done` aus `ruleSentences.done`. */
    step: (rule: string, done: string) => `„${rule}“: ${done}`,
    openMail: "Mail öffnen",
    reverted: "Zurückgesetzt",
    revertedMail: (subject: string) => `„${subject}“ zurückgesetzt.`,
    changed: "Seitdem verändert",
    changedHint: "Deshalb lässt sich das hier nicht mehr zurücknehmen.",

    /** Ein Durchgang: fett die Zahl, dahinter der Ordner. */
    runMails: "Mails dieses Durchgangs zeigen",
    tidied: (n: number) => `${mails(n)} aufgeräumt`,
    inFolder: (folder: string) => `in „${folder}“`,
    rule: (rule: string) => `Regel „${rule}“`,
    revertedCount: (n: number) => `${mails(n)} zurückgesetzt`,
    undoAll: "Alle rückgängig",
    undoCount: (n: number) => `${mails(n)} rückgängig`,
    newest: (n: number) => `Gezeigt sind die ${n} neuesten Mails.`,
  },

  /** In der offenen Mail; der Satz selbst ist `ruleSentences.sorted`. */
  note: {
    label: "Von einer Regel sortiert",
    back: (folder: string) => `Zurückgesetzt. Die Mail liegt wieder in „${folder}“.`,
    asBefore: "Zurückgesetzt. Die Mail ist wieder wie vor der Regel.",
  },

  /** Vorschlag über den Mails; `count`: so oft hintereinander, `folder` `null`: nicht bekannt. */
  suggestion: {
    label: "Vorschlag für eine Regel",
    move: (sender: string, count: number, folder: string | null) =>
      `Mails von ${sender} hast du zuletzt ${count}-mal ${folder ? `nach „${folder}“ ` : ""}verschoben. Soll Daylane das übernehmen?`,
    archive: (sender: string, count: number) =>
      `Mails von ${sender} hast du zuletzt ${count}-mal ungelesen archiviert. Soll Daylane das übernehmen?`,
    trash: (sender: string, count: number) =>
      `Mails von ${sender} hast du zuletzt ${count}-mal ungelesen gelöscht. Soll Daylane das übernehmen?`,
    show: "Regel ansehen …",
    decline: "Nein, danke",
    turnOff: "Nichts mehr vorschlagen",
    turnOffHint: "Wieder einschalten: Einstellungen, Regeln",
  },

  backup: {
    save: "Als Datei sichern",
    saved: (file: string) => `Gesichert als „${file}“ im Download-Ordner.`,
  },

  import: {
    title: "Regeln aus einer Datei laden",
    file: "Gesicherte Datei",
    choose: "Datei wählen …",
    noFile: "Eine Datei, die Daylane gesichert hat",
    tooLarge: "Die Datei ist zu groß für eine Sicherung von Regeln.",
    empty: "In der Datei sind keine Regeln.",
    summary: (n: number) =>
      `Die Datei enthält ${rulesOf(n)}. Geladene Regeln kommen ans Ende der Liste.`,
    list: "Regeln in der Datei",
    problem: (problem: string) => `Lässt sich nicht laden: ${problem}`,
    known: "Gibt es hier schon.",
    missingFolder: (path: string) => `Den Ordner „${path}“ gibt es hier nicht.`,
    /** Der Ordner fehlte schon, als die Datei entstand; sein Name ist nicht bekannt. */
    folderUnknown: "Der Zielordner fehlte schon beim Sichern.",
    otherFolder: "Anderen Ordner wählen …",
    unassigned: "Wähle für jede angehakte Regel einen Ordner oder nimm den Haken weg.",
    submit: "Laden",
    submitCount: (n: number) => `${rulesOf(n)} laden`,
  },
};

export type RulesTexts = TextsLike<typeof rules>;
