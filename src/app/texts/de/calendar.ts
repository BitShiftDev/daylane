import { plural } from "../format";
import type { TextsLike } from "../texts-like";

/** Eine Serie mit fertig geschriebenen Tagen und Daten; den Satz baut jede Sprache selbst. */
export interface SeriesWords {
  kind: "daily" | "weekly" | "monthly" | "yearly";
  /** Jeder wievielte Tag, jede wievielte Woche usw. */
  interval: number;
  /** Nur wöchentlich: „Montag und Mittwoch“. */
  weekdays: string | null;
  /** Nur monatlich: Tag im Monat. */
  dayOfMonth: number | null;
  /** Nur jährlich: „5. April“. */
  date: string | null;
  /** Zahl der Termine, wenn die Serie danach endet. */
  count: number | null;
  /** Letzter Tag, wenn sie an einem endet: „31. Dezember 2030“. */
  until: string | null;
}

/** Etwa „Alle 2 Wochen am Montag und Mittwoch, 10 Termine“. */
function describeSeries(s: SeriesWords): string {
  const n = s.interval;
  const rhythm = {
    daily: plural(n, { one: "Jeden Tag", other: `Alle ${n} Tage` }),
    weekly: plural(n, { one: "Jede Woche", other: `Alle ${n} Wochen` }),
    monthly: plural(n, { one: "Jeden Monat", other: `Alle ${n} Monate` }),
    yearly: plural(n, { one: "Jedes Jahr", other: `Alle ${n} Jahre` }),
  }[s.kind];
  const on = s.weekdays ?? s.date ?? (s.dayOfMonth === null ? null : `${s.dayOfMonth}.`);
  const text = on === null ? rhythm : `${rhythm} am ${on}`;
  if (s.count !== null) {
    return plural(s.count, { one: `${text}, 1 Termin`, other: `${text}, ${s.count} Termine` });
  }
  return s.until === null ? text : `${text}, bis ${s.until}`;
}

/** Kalender beider Oberflächen: Ansicht, Details, Formular, Serien und Zeiten der Teilnehmenden. */
export const calendar = {
  newEvent: "Neuer Termin",
  today: "Heute",
  previous: "Zurück",
  next: "Weiter",
  /** Kurz auf den Knöpfen; ihre Tooltips stehen unter `shortcuts.labels`. */
  views: { day: "Tag", week: "Woche", month: "Monat" },
  viewSwitch: "Ansicht",
  sideWidth: "Breite der Kalenderspalte",
  previousMonth: "Voriger Monat",
  nextMonth: "Nächster Monat",
  calendars: "Meine Kalender",
  noCalendars: "Noch keine Kalender abgeglichen.",
  outsideSync:
    "Termine werden für drei Monate zurück und zwölf Monate voraus abgeglichen. Außerhalb davon fehlen sie hier.",

  /** Dasselbe, wenn nur lokale Kalender zu sehen sind. */
  outsideLocal:
    "Von Serien stehen hier nur die Termine der letzten und der nächsten fünf Jahre.",

  cancelledTitle: (title: string) => `Abgesagt: ${title}`,
  allDay: "Ganztägig",
  severalDays: "Mehrtägig",
  /** Beginn und Ende am selben Tag. */
  timeRange: (from: string, to: string) => `${from}–${to} Uhr`,

  /** Antwort auf eine Einladung, neben einem Namen und über dem Titel. */
  responses: {
    accepted: "Zugesagt",
    tentative: "Mit Vorbehalt",
    declined: "Abgesagt",
    organizer: "Organisiert",
    none: "Ausstehend",
  },
  optional: (response: string) => `${response} · optional`,

  /** Wofür eine Änderung an einer Serie gilt. */
  scope: {
    occurrence: "Nur dieser Termin",
    /** Dasselbe als Antwort auf „Was bearbeiten?“. */
    occurrenceOnly: "Nur diesen Termin",
    series: "Ganze Serie",
  },

  detail: {
    cancelled: "Abgesagt",
    pending: "Einladung · Antwort ausstehend",
    time: "Zeit",
    location: "Ort",
    series: "Serie",
    partOfSeries: "Teil einer Serie",
    calendar: "Kalender",
    private: "Privat",
    reminder: "Erinnerung",
    /** `when` ist einer der Texte aus `common.reminder`. */
    reminderAt: (when: string) => `Erinnerung ${when}`,
    description: "Beschreibung",
    imagesBlocked: "Externe Bilder wurden blockiert.",
    people: (n: number) => `Teilnehmende (${n})`,
    rooms: (names: string) => `Räume: ${names}`,
    join: "Besprechung beitreten",
    joinLinkComing: "Der Link zum Beitreten kommt gleich.",
    gone: "Diesen Termin gibt es nicht mehr.",

    respond: "Auf die Einladung antworten",
    accept: "Zusagen",
    tentative: "Mit Vorbehalt",
    decline: "Absagen",
    response: "Antwort",
    appliesTo: "Gilt für",
    comment: "Kommentar (optional)",
    /** `null`, wenn der Name fehlt. */
    sendResponse: (organizer: string | null) =>
      `Antwort an ${organizer ?? "den Organisator"} senden`,

    editWhat: "Was bearbeiten?",
    editQuestion: "Diesen Termin oder die ganze Serie bearbeiten?",
    deleteQuestion: "Diesen Termin löschen?",
    deleteSeriesQuestion: "Diesen Termin oder die ganze Serie löschen?",
    deleteNotifies: "Die Teilnehmenden bekommen eine Absage.",
  },

  form: {
    editTitle: "Termin bearbeiten",
    editSeriesTitle: "Serie bearbeiten",
    seriesNote:
      "Die Änderung gilt für alle Termine der Serie. Bei der Zeit lassen sich nur Uhrzeit und Dauer ändern, nicht der Tag.",
    title: "Titel",
    calendar: "Kalender",
    allDay: "Ganztägig",
    start: "Beginn",
    end: "Ende",
    startTime: "Uhrzeit Beginn",
    endTime: "Uhrzeit Ende",
    location: "Ort",
    teams: "Teams-Besprechung",
    teamsStays: "Die Besprechung bleibt online. Abschalten geht nur in Outlook.",
    teamsSeriesOnly: "Das geht nur für die ganze Serie.",
    teamsLinkLater: "Der Link zum Beitreten kommt nach dem Speichern.",
    attendees: "Teilnehmende",
    attendeesHint: "Name oder Adresse, durch Komma getrennt",
    optional: "Optional",
    showAs: "Anzeigen als",
    reminder: "Erinnerung",
    private: "Privat",
    description: "Beschreibung",
    sendsInvitation: "Die Teilnehmenden bekommen eine Einladung.",
    sendsUpdate: "Die Teilnehmenden bekommen die Änderung.",

    timeMissing: "Bitte Datum und Uhrzeit vollständig angeben.",
    endBeforeStart: "Das Ende liegt vor dem Beginn.",
    wholeNumber: (max: number) => `Bitte eine ganze Zahl von 1 bis ${max} angeben.`,
    seriesTooShort: "Die Serie endet vor ihrem ersten Termin.",
    untilMissing: "Bitte den letzten Tag der Serie angeben.",
  },

  showAs: {
    busy: "Beschäftigt",
    tentative: "Mit Vorbehalt",
    free: "Frei",
    oof: "Abwesend",
    workingElsewhere: "An anderem Ort tätig",
  },

  series: {
    repeat: "Wiederholung",
    none: "Keine",
    daily: "Täglich",
    weekly: "Wöchentlich",
    /** Nach dem ersten Termin beschrieben; `null`, solange dessen Tag fehlt. */
    monthly: (day: number | null) => (day === null ? "Monatlich" : `Monatlich am ${day}.`),
    yearly: (date: string | null) => (date === null ? "Jährlich" : `Jährlich am ${date}`),

    /** „Abstand: alle [2] Wochen“; `units` steht hinter dem Zahlenfeld. */
    interval: "Abstand",
    every: "alle",
    units: {
      daily: (_n: number) => "Tage",
      weekly: (_n: number) => "Wochen",
      monthly: (_n: number) => "Monate",
      yearly: (_n: number) => "Jahre",
    },
    weekdays: "Wochentage",
    firstDay: "Tag des ersten Termins",

    end: "Serie endet",
    ends: { never: "Nie", until: "An einem Tag", count: "Nach einer Anzahl" },
    lastDay: "Letzter Tag der Serie",
    count: "Anzahl der Termine",

    describe: describeSeries,
  },

  /** Zeiten der Teilnehmenden unter dem Formular. */
  times: {
    title: "Zeiten der Teilnehmenden",
    loading: "Zeiten werden geladen …",
    you: "Du",
    onlyThisOne: "Geprüft ist nur dieser Termin, nicht die ganze Serie.",
    better: "Passt besser:",
    noneFits: "In den nächsten Tagen gibt es keine Zeit, die allen passt.",

    states: {
      free: "frei",
      tentative: "mit Vorbehalt",
      busy: "beschäftigt",
      oof: "abwesend",
      unknown: "vielleicht belegt",
      hidden: "Zeiten nicht sichtbar",
    },
    /** Was im Weg steht und wann, „10:00–11:30“; `state` ist einer der Texte darüber. */
    during: (state: string, time: string) => `${state} ${time}`,
    allDay: (state: string) => `${state} ganztägig`,
    /** `until` ist ein Tag, bei Bedarf mit Uhrzeit: „Di., 6.4., 12:00“. */
    until: (state: string, until: string) => `${state} bis ${until}`,

    /** Ein Satz über alle. */
    everyone: "Alle haben Zeit.",
    everyoneVisible: "Alle, deren Zeiten sichtbar sind, haben Zeit.",
    hiddenOne: "Der Anbieter zeigt von dieser Person keine Zeiten.",
    hiddenAll: "Der Anbieter zeigt von den Teilnehmenden keine Zeiten.",
    cannot: {
      you: "Du hast keine Zeit.",
      one: (name: string) => `${name} hat keine Zeit.`,
      two: (first: string, second: string) => `${first} und ${second} haben keine Zeit.`,
      many: (n: number) => `${n} Personen haben keine Zeit.`,
    },
    maybeNot: {
      you: "Du kannst vielleicht nicht.",
      one: (name: string) => `${name} kann vielleicht nicht.`,
      two: (first: string, second: string) => `${first} und ${second} können vielleicht nicht.`,
      many: (n: number) => `${n} Personen können vielleicht nicht.`,
    },
  },

  /** Ziehen im klassischen Kalender: Rückfrage und die Meldung neben „Rückgängig“. */
  move: {
    move: { title: "Termin verschieben?", confirm: "Verschieben" },
    extend: { title: "Termin verlängern?", confirm: "Verlängern" },
    shorten: { title: "Termin kürzen?", confirm: "Kürzen" },
    before: "Bisher",
    after: "Neu",
    /** `names` ist eine Aufzählung der `n` Eingeladenen, auch mit `others`. */
    invited: (names: string, n: number) =>
      plural(n, {
        one: `Eingeladen: ${names}. Die Person bekommt die neue Zeit mitgeteilt.`,
        other: `Eingeladen: ${names}. Sie bekommen die neue Zeit mitgeteilt.`,
      }),
    rooms: (names: string) => `Gebucht: ${names}. Dafür geht eine neue Anfrage raus.`,
    others: (n: number) => `${n} weitere`,
    unknownPerson: "Unbekannt",
    onlyThisOne: "Das gilt nur für diesen Termin, nicht für die ganze Serie.",
    /** `when` ist „Mittwoch, 9. Dezember 2026, 14:00–15:00 Uhr“. */
    moved: (title: string, when: string) => `„${title}“: jetzt ${when}`,
    movedOccurrence: (title: string, when: string) =>
      `„${title}“ (nur dieser Termin): jetzt ${when}`,
  },
};

export type CalendarTexts = TextsLike<typeof calendar>;
