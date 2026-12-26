import { plural } from "../format";
import type { TextsLike } from "../texts-like";

/** Zeitspur: „Angekommen“, Einplanen, Ordner, Kalender, Personen und der Einstieg. */
export const lane = {
  arrived: {
    title: "Angekommen",
    openedActions: "Aktionen zur geöffneten Mail",
    selectionActions: "Aktionen zur Auswahl",
    selected: (n: number) => plural(n, { one: "1 Mail ausgewählt", other: `${n} Mails ausgewählt` }),

    people: "Von Menschen",
    automatic: "Automatisch",
    noPeople: "Hier wartet niemand auf dich.",
    noAutomatic: "Keine automatischen Mails.",
    allDone: (n: number) => `Alle ${n} erledigt`,

    /** Knöpfe an einer Zeile; vor dem Doppelpunkt, was sie tun. */
    flagged: "Gekennzeichnet",
    pick: (subject: string) => `Auswählen: ${subject}`,
    done: (subject: string) => `Erledigt: ${subject}`,
    senderToPeople: "Absender zu „Von Menschen“",
    senderToAutomatic: "Absender zu „Automatisch“",
    toPeople: (sender: string) => `Zu „Von Menschen“: ${sender}`,
    toAutomatic: (sender: string) => `Zu „Automatisch“: ${sender}`,

    /** Leere Liste. */
    empty: "Alles erledigt",
    emptyHint:
      "Neue Mails erscheinen hier von selbst. Ältere liegen weiter im Posteingang unter „Ordner“.",
    allPlanned: "Alles hat seinen Platz",
    allPlannedHint: (n: number) =>
      plural(n, {
        one: "1 Mail liegt auf deiner Zeitspur. Neues erscheint hier von selbst.",
        other: `${n} Mails liegen auf deiner Zeitspur. Neues erscheint hier von selbst.`,
      }),
    loading: "Mails werden abgerufen …",

    /** Frage nach dem Ordner für Erledigtes; ohne `account`, solange nur eines zu sehen ist. */
    doneFolder: "Ordner für Erledigtes",
    chooseDoneFolder: "Ordner für Erledigtes wählen",
    noArchive: (account: string | null) =>
      `${account ?? "Dein Postfach"} hat keinen Archivordner. Wohin sollen erledigte Mails?`,
    alwaysHere: "Immer hierhin",

    replySent: "Antwort gesendet, Mail erledigt",
  },

  /** Knöpfe zur offenen Mail und zur Auswahl; die übrigen stehen unter `mail.actions`. */
  actions: {
    done: "Erledigt",
    doneHint: "Erledigt: ins Archiv",
    moveHint: "Verschieben",
    makeRule: "Regel daraus machen …",
  },

  reader: {
    label: "Geöffnete Mail",
    goneFromInbox: "Diese Mail liegt nicht mehr im Posteingang.",
    goneFromFolder: "Diese Mail liegt nicht mehr in diesem Ordner.",
  },

  /** „Wann kümmerst du dich darum?“; `when` wie aus `planLabel`, etwa „morgen um 08:00“. */
  plan: {
    question: "Wann kümmerst du dich darum?",
    planned: "Hat einen Platz",
    plannedAt: (when: string) => `Liegt ${when}.`,
    back: "Zurück zu „Angekommen“",
    moveTo: "Verlegen auf",
    /** Unter einem Vorschlag: „nach „Kundentermin“, 45 Min. frei“. */
    slot: (context: string, length: string) => `${context}, ${length} frei`,
    /** Ganze Stunden des Zeitraums, in dem Vorschläge liegen. */
    noSlots: (from: number, to: number) =>
      `In den nächsten Tagen ist zwischen ${from} und ${to} Uhr nichts frei.`,
    failed: "Der Kalender ließ sich nicht lesen.",
    loading: "Kalender wird gelesen …",
    otherTime: "Andere Zeit",
    submit: "Einplanen",
    /** Länge einer Lücke; eines von beidem kann 0 sein. */
    duration: (hours: number, minutes: number) =>
      minutes === 0
        ? `${hours} Std.`
        : hours === 0
          ? `${minutes} Min.`
          : `${hours} Std. ${minutes} Min.`,

    /** Neben „Rückgängig“. */
    put: (subject: string, when: string) => `„${subject}“ liegt ${when}`,
    putBack: (subject: string) => `„${subject}“ liegt wieder bei „Angekommen“`,
  },

  /** Woran eine freie Lücke anschließt. */
  slots: {
    now: "gleich jetzt",
    beforeFirst: "vor dem ersten Termin",
    wholeDay: "der Tag ist noch frei",
    after: (title: string) => `nach „${title}“`,
    afterElsewhere: (account: string) => `nach einem Termin in ${account}`,
    afterMail: (sender: string) => `nach der Mail von ${sender}`,
  },
  /**
   * Satz hinter „Freie Zeiten einfügen“, geht so in die Mail. `day` ist
   * „Dienstag, 22. Dezember“, `time` „10:30“; mindestens eine Zeit ist dabei.
   */
  freeTimes: (times: readonly { day: string; time: string }[]) =>
    `Mir passt es ${times.map(({ day, time }) => `am ${day}, um ${time} Uhr`).join(" oder ")}.`,

  /** Eingeplante Mails auf der Spur. */
  slips: {
    title: "Eingeplante Mails",
    label: (sender: string, subject: string, time: string) =>
      `Mail von ${sender}: ${subject}, eingeplant für ${time} Uhr`,
    dueLabel: (sender: string, subject: string, time: string) =>
      `Mail von ${sender}: ${subject}, eingeplant für ${time} Uhr, fällig`,
  },

  calendar: {
    range: "Zeitraum",
    aside: "Datum und Kalender",
    openDay: "Diesen Tag öffnen",
    /** Tag vor einer Spur der Woche, hinter dem Wochentag. */
    dayOfMonth: (day: number) => `${day}.`,
    /** Beginnt wie der sichtbare Text („Mi 23.“), damit Sprachsteuerung den Knopf findet. */
    openWeekday: (weekday: string, _day: number, date: string) => `${weekday} ${date}, öffnen`,
    todayLabel: (date: string) => `${date}, heute`,
    monthHint: "Ein Klick auf einen Tag öffnet seine Zeitspur.",
    createHint:
      "Zieh auf der Spur mit der Maus einen freien Zeitraum auf, um dort einen Termin anzulegen.",
    timeZone: (zone: string) => `Zeiten in ${zone}.`,

    /** Tag im Monat; `planned` ist einer der Texte aus `planned`. */
    openMonthDay: (date: string, planned: string) => `${date}, ${planned}, öffnen`,
    planned: (events: number, mails: number) => {
      const counted = [
        plural(events, { one: "1 Termin", other: `${events} Termine` }),
        plural(mails, { one: "1 eingeplante Mail", other: `${mails} eingeplante Mails` }),
      ];
      return counted.filter((_, i) => [events, mails][i] > 0).join(", ") || "nichts geplant";
    },
    more: (n: number) => `+${n} weitere`,
    moreOn: (n: number, date: string) => `${n} weitere am ${date}`,
  },

  people: {
    title: "Personen",
    filter: "Filtern",
    filterLabel: "Personen filtern",
  },

  /** Seite einer Person. */
  person: {
    open: "Offen",
    nothingOpen: "Hier wartet nichts auf dich.",
    upcoming: "Kommt",
    past: "Bisher",
    nothingPast: "Noch keine Mails und Termine.",
    contact: "Kontaktdaten",
    createContact: "Als Kontakt anlegen",
    /** Platz einer offenen Mail; `when` wie aus `planLabel`. */
    planned: (when: string) => `Liegt ${when}`,
    unplanned: "Noch ohne Platz",
  },

  intro: {
    title: "So funktioniert Daylane",
    day: "Oben läuft dein Tag.",
    dayText: "Termine und eingeplante Mails liegen auf derselben Spur.",
    dayTextMailOnly: "Mails, die du einplanst, liegen auf dieser Spur.",
    open: "Darunter wartet, was noch offen ist.",
    /** Hinter der Taste E, samt Leerzeichen. */
    openText:
      " erledigt eine Mail. Beim Lesen stehen freie Lücken bereit, in die du sie legen kannst.",
    rest: "Alles andere findet die Suche.",
    /** Hinter Strg K. */
    restText: "öffnet Ordner, Personen, Mails und Befehle.",
    understood: "Verstanden",
  },
};

export type LaneTexts = TextsLike<typeof lane>;
