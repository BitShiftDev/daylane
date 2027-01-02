import { plural } from "../format";
import type { TextsLike } from "../texts-like";

/** Was mit Mails geschah: `one` nennt den Betreff einer Zeile, `many` zählt mehrere. */
function outcome(verb: string) {
  return {
    one: (subject: string) => `„${subject}“ ${verb}`,
    many: (n: number) => `${n} Mails ${verb}`,
  };
}

/** Etwa „Der Ordner mit 12 Mails und 2 Unterordnern“. */
function folderWith(mails: number, subfolders: number): string {
  const counted = plural(mails, { one: "1 Mail", other: `${mails} Mails` });
  const below = plural(subfolders, { one: "1 Unterordner", other: `${subfolders} Unterordnern` });
  if (subfolders === 0) {
    return mails === 0 ? "Der Ordner ohne Mails" : `Der Ordner mit ${counted}`;
  }
  return mails === 0
    ? `Der Ordner ohne Mails und mit ${below}`
    : `Der Ordner mit ${counted} und ${below}`;
}

/** Mailliste, Lesebereich, Ordner, Postausgang und Druck. Das Formular steht in `compose.ts`. */
export const mail = {
  title: "Mail",
  /** Ordner der App selbst; die anderen heißen wie im Postfach. */
  allInboxes: "Alle Posteingänge",
  unknownSender: "Unbekannter Absender",
  newMail: "Neue Mail",
  noLongerThere: "Diese Mail gibt es nicht mehr.",

  actions: {
    reply: "Antworten",
    replyAll: "Allen antworten",
    forward: "Weiterleiten",
    archive: "Archivieren",
    delete: "Löschen",
    deleteForever: "Endgültig löschen",
    flag: "Kennzeichnen",
    unflag: "Kennzeichnung entfernen",
    markRead: "Als gelesen markieren",
    markUnread: "Als ungelesen markieren",
    /** Kurz, auf Knöpfen; so nennt sie auch `settings.mail.markReadHint`. */
    read: "Gelesen",
    unread: "Ungelesen",
    labels: "Labels …",
    move: "Verschieben …",
    moveTo: "Verschieben nach",
    rule: "Regel aus dieser Mail …",
    print: "Drucken",
    printDialog: "Drucken …",
    savePdf: "Als PDF sichern",
    /** Kurz auf dem Knopf; `pdfLabel` ist sein Name für Screenreader. */
    pdf: "PDF",
    pdfLabel: "PDF sichern",
    more: "Mehr",
    moreActions: "Weitere Aktionen",
    /** Name der Leiste für Screenreader. */
    forSelection: (n: number) =>
      plural(n, {
        one: "Aktionen zur gewählten Mail",
        other: `Aktionen zu ${n} gewählten Einträgen`,
      }),
    forMail: "Aktionen zu dieser Mail",
  },

  /** Rückfrage vor dem endgültigen Löschen; `trash` ist der Name des Ordners samt Anführungszeichen (`folder-names.ts`). */
  deleteForever: {
    label: "Endgültig löschen bestätigen",
    message: "Diese Mail endgültig löschen?",
    draft: "Diesen Entwurf endgültig löschen?",
    conversation: (trash: string) =>
      `Die Mails dieser Konversation in ${trash} endgültig löschen?`,
    entries: (n: number) => `Die ${n} gewählten Einträge endgültig löschen?`,
    /** Nur ein Teil der Auswahl liegt schon dort. */
    mixed: (n: number, trash: string) =>
      `Von den ${n} gewählten Einträgen werden die in ${trash} endgültig gelöscht, die übrigen dorthin verschoben.`,
    irreversible: "Das lässt sich in Daylane nicht rückgängig machen.",
  },

  /** Neben „Rückgängig“ (`lane/mail-undo.ts`). */
  outcomes: {
    archived: outcome("archiviert"),
    deleted: outcome("gelöscht"),
    done: outcome("erledigt"),
    markedRead: outcome("als gelesen markiert"),
    markedUnread: outcome("als ungelesen markiert"),
    flagged: outcome("gekennzeichnet"),
    unflagged: outcome("nicht mehr gekennzeichnet"),
    moved: outcome("verschoben"),
    movedTo: (folder: string) => outcome(`nach „${folder}“ verschoben`),
    labeled: (label: string) => outcome(`mit dem Label „${label}“ versehen`),
    unlabeled: (label: string) => outcome(`aus dem Label „${label}“ entfernt`),
    relabeled: {
      one: (subject: string) => `Labels an „${subject}“ geändert`,
      many: (n: number) => `Labels an ${n} Mails geändert`,
    },
  },

  list: {
    search: "Mails durchsuchen",
    clearSearch: "Suche beenden",
    searchTitle: (query: string) => `Suche: „${query}“`,
    groupByConversation: "Nach Konversation gruppieren",
    sync: "Abrufen",
    syncing: "Wird abgerufen …",
    synced: (mails: number, folders: number) =>
      `${mails} Änderungen an Mails, ${folders} an Ordnern`,
    resume: "Weiter an der offenen Mail schreiben",
    unreadable: "Mails konnten nicht gelesen werden.",
    selected: (n: number) =>
      plural(n, { one: "1 Eintrag ausgewählt", other: `${n} Einträge ausgewählt` }),
    clearSelection: "Auswahl aufheben",
    dragged: (n: number) => `${n} Einträge`,
    /** Neben einer Auswahl, in der außer Mails auch Entwürfe von Gmail sind; die Aktionen gelten ihnen nicht. */
    readOnly: "Entwürfe von Gmail bleiben dabei, wie sie sind.",
    /** Zu Mails im Papierkorb von Gmail; endgültig löschen kann Daylane dort nichts. */
    trashEmptiesItself: "Gelöschte Mails entfernt Gmail nach 30 Tagen von selbst.",
    /** Am Ende der Liste, solange der erste Abgleich noch nicht ganz fertig ist. */
    olderMissing: "Ältere Mails werden noch geladen …",

    today: "Heute",
    yesterday: "Gestern",
    older: "Älter",
    /** Vor Abschnitt bzw. Betreff, nur für Screenreader. */
    unreadBefore: "Ungelesen:",
    /** Hinter der Zahl der Mails einer Konversation, nur für Screenreader, samt Leerzeichen. */
    mailsAfter: " Mails",
    draft: "Entwurf",
    attachment: "Mit Anhang",
    flagged: "Markiert",
    categories: "Kategorien:",
    labels: (names: string) => `Labels: ${names}.`,
  },

  /** Stand der Suche über den Treffern. */
  results: {
    title: "Suchtreffer",
    searching: "Lokale Treffer; suche auch beim Anbieter …",
    found: (n: number) => `${n} Treffer in allen Ordnern`,
    partlyLocal: (n: number, account: string, reason: string) =>
      `${n} Treffer; ${account} nur lokal durchsucht: ${reason}`,
    onlyLocal: (reason: string) => `Nur lokal gesucht: ${reason}`,
  },

  /** Zeile eines Entwurfs, der noch nicht beim Anbieter liegt. */
  drafts: {
    to: (recipients: string) => `An: ${recipients}`,
    noRecipients: "Noch ohne Empfänger",
    notUploaded: (reason: string) => `Nicht beim Anbieter gespeichert: ${reason}`,
  },

  /** Leere Bereiche (`mail-empty.ts`). */
  empty: {
    selection: "Keine Mail ausgewählt",
    selectionHint: "Wähle links eine Mail aus oder schreibe mit N eine neue.",
    /** Ohne Konto, aus dem sich senden lässt. */
    selectionHintReadOnly: "Wähle links eine Mail aus.",
    search: "Keine Treffer",
    searchHint: "Versuche es mit anderen oder weniger Wörtern. Esc beendet die Suche.",
    searching: "Noch keine Treffer",
    loading: "Mails werden abgerufen …",
    nothingYet: "Noch keine Mails abgerufen",
    folder: "Keine Mails in diesem Ordner",
    label: "Keine Mails mit diesem Label",
    inbox: "Keine Mails im Posteingang",
    inboxHint: "Neue Mails erscheinen hier von selbst.",
    drafts: "Keine Entwürfe",
    draftsHint: "Angefangene Mails werden hier gespeichert, auch die aus anderen Programmen.",
    sent: "Keine gesendeten Mails",
    outbox: "Der Postausgang ist leer",
    archive: "Das Archiv ist leer",
    archiveHint: "Mit E legst du die gewählte Mail hier ab.",
    junk: "Keine Junk-E-Mails",
    deleted: "Keine gelöschten Mails",
  },

  reading: {
    pane: "Lesebereich",
    count: (n: number) => `${n} Mails in dieser Konversation`,
    inAccount: (account: string) => `In ${account}`,
    from: (sender: string, date: string) => `Mail von ${sender}, ${date}`,
    to: "An",
    cc: "Cc",
    /** Tooltip an einem Namen, der zur Seite der Person führt. */
    person: "Was war, was offen ist und was kommt",
    offline: "Der Text dieser Mail ist offline noch nicht verfügbar.",
    text: "Mailtext",
    showLight: "Mailtext hell anzeigen",
    imagesBlocked:
      "Externe Bilder wurden blockiert, damit der Absender nicht erfährt, dass du die Mail geöffnet hast.",
    loadImages: "Bilder laden",
  },

  attachments: {
    title: "Anhänge",
    cloudLink: "Link in die Cloud",
    offline: "Anhänge sind offline nicht verfügbar.",
    failed: (reason: string) => `Anhänge konnten nicht geladen werden: ${reason}`,
    open: "Öffnen",
    showInFolder: "Im Ordner zeigen",
  },

  print: {
    creatingPdf: "PDF wird erstellt …",
    preparing: "Druck wird vorbereitet …",
    saved: (file: string) => `„${file}“ liegt im Download-Ordner.`,
    /** Kopf auf dem Papier. */
    from: "Von",
    to: "An",
    cc: "Cc",
    date: "Datum",
    attachments: "Anhänge",
    attachmentsUnknown: "vorhanden, Namen nicht geladen",
    /** Dateiname des PDFs bei einer Mail ohne Betreff. */
    fileName: "Mail",
  },

  /** Eigene Labels bei Gmail. */
  labels: {
    title: "Labels",
    open: (label: string) => `Label ${label} öffnen`,
    /** Am Schild einer offenen Mail; `conversation`, wenn es der ganzen Konversation gilt. */
    remove: (label: string, conversation: boolean) =>
      conversation
        ? `Label ${label} von der Konversation entfernen`
        : `Label ${label} entfernen`,
    /** Auswahl, welche Labels die Mails tragen. */
    choose: "Labels",
    search: "Label suchen",
    noMatch: "Kein Label heißt so.",
    none: "Noch keine Labels.",
    apply: "Übernehmen",

    actionsFor: (label: string) => `Aktionen für Label ${label}`,
    newLabel: "Neues Label …",
    newSublabel: "Neues Unterlabel …",
    edit: "Bearbeiten …",
    hide: "Ausblenden",
    show: "Einblenden",
    delete: "Löschen …",
    /** Am Ende der Leiste: zeigt auch ausgeblendete und blendet sie wieder aus. */
    showAll: "Alle Labels",
    showFewer: "Weniger Labels",

    /** Fenster zu Labels (`label-dialog.ts`). */
    dialog: {
      createTitle: "Neues Label",
      editTitle: (label: string) => `Label „${label}“ bearbeiten`,
      deleteTitle: (label: string) => `Label „${label}“ löschen?`,
      inAccount: (account: string) => `Im Konto ${account}`,
      name: "Name",
      parent: "Liegt unter",
      topLevel: "Keinem anderen Label",
      color: "Farbe",
      colors: {
        none: "Ohne Farbe",
        /** Eine Farbe, die es hier nicht zur Auswahl gibt. */
        own: "Bisherige Farbe",
        red: "Rot",
        orange: "Orange",
        yellow: "Gelb",
        green: "Grün",
        mint: "Minze",
        teal: "Petrol",
        blue: "Blau",
        purple: "Lila",
        pink: "Pink",
        gray: "Grau",
        lightRed: "Hellrot",
        lightOrange: "Hellorange",
        lightYellow: "Hellgelb",
        lightGreen: "Hellgrün",
        lightMint: "Helle Minze",
        lightTeal: "Helles Petrol",
        lightBlue: "Hellblau",
        lightPurple: "Helllila",
        lightPink: "Rosa",
        lightGray: "Hellgrau",
      },
      sidebar: "In der Ordnerleiste",
      visibility: {
        show: "Zeigen",
        showIfUnread: "Nur mit ungelesenen Mails zeigen",
        hide: "Ausblenden",
      },
      inLists: "In Listen an den Mails zeigen",
      create: "Anlegen",
      save: "Speichern",
      counting: "Gmail zählt die Mails …",
      /** `mails` ist `null`, wenn Gmail die Zahl nicht nennt. */
      mailsStay: (mails: number | null) =>
        mails === null
          ? "Die Mails mit diesem Label bleiben erhalten."
          : mails === 0
            ? "Keine Mail trägt dieses Label."
            : plural(mails, {
                one: "1 Mail trägt dieses Label. Die Mail bleibt erhalten.",
                other: `${mails} Mails tragen dieses Label. Die Mails bleiben erhalten.`,
              }),
      belowToo: (n: number) =>
        plural(n, {
          one: "1 Unterlabel wird mit gelöscht.",
          other: `${n} Unterlabels werden mit gelöscht.`,
        }),
      irreversible: "Das gilt sofort auch bei Gmail und lässt sich nicht rückgängig machen.",
    },
  },

  folders: {
    title: "Ordner",
    perAccount: "Ordner je Konto",
    showOnly: (address: string) => `Nur ${address} zeigen`,
    /** Hinter der Zahl, nur für Screenreader. */
    unreadAfter: "ungelesen",
    collapse: (folder: string) => `Zuklappen: ${folder}`,
    expand: (folder: string) => `Aufklappen: ${folder}`,
    width: "Breite der Ordnerspalte",
    listWidth: "Breite der Mailliste",
    /**
     * Name des Ordners für Gelöschtes, solange er nicht abgeglichen ist, wie
     * Microsoft ihn in dieser Sprache nennt. Sonst gilt der Name aus der Ordnerliste.
     */
    deletedItems: "Gelöschte Elemente",

    actionsFor: (folder: string) => `Aktionen für ${folder}`,
    newFolder: "Neuer Ordner …",
    newSubfolder: "Unterordner anlegen …",
    renameEntry: "Umbenennen …",
    deleteEntry: "Löschen …",
    restore: "Wiederherstellen",
    deleteForeverEntry: "Endgültig löschen …",
    deleted: (folder: string) => `Ordner „${folder}“ gelöscht`,

    /** Fenster zu Ordnern (`folder-dialog.ts`). */
    dialog: {
      createTitle: "Neuer Ordner",
      createInTitle: (parent: string) => `Neuer Ordner in „${parent}“`,
      renameTitle: (folder: string) => `„${folder}“ umbenennen`,
      deleteTitle: (folder: string) => `„${folder}“ löschen?`,
      deleteForeverTitle: (folder: string) => `„${folder}“ endgültig löschen?`,
      name: "Name",
      create: "Anlegen",
      rename: "Umbenennen",
      checkingRules: "Regeln werden geprüft …",
      /** `trash` wie bei `deleteForever`. */
      movesToTrash: (mails: number, subfolders: number, trash: string) =>
        `${folderWith(mails, subfolders)} kommt in ${trash}. Von dort lässt er sich zurückholen.`,
      goesForever: (mails: number, subfolders: number) =>
        `${folderWith(mails, subfolders)} verschwindet auch beim Anbieter. Das lässt sich in Daylane nicht rückgängig machen.`,
      /** Über der Liste der `n` Regeln, die in den Ordner verschieben. */
      rulesPause: (n: number) =>
        plural(n, {
          one: "Diese Regel verschiebt Mails hierher und hält danach an, bis du einen anderen Ordner wählst oder diesen zurückholst. Die Mails bleiben so lange im Posteingang:",
          other:
            "Diese Regeln verschieben Mails hierher und halten danach an, bis du einen anderen Ordner wählst oder diesen zurückholst. Die Mails bleiben so lange im Posteingang:",
        }),
      rulesPauseForever: (n: number) =>
        plural(n, {
          one: "Diese Regel verschiebt Mails hierher und hält danach an, bis du einen anderen Ordner wählst. Die Mails bleiben so lange im Posteingang:",
          other:
            "Diese Regeln verschieben Mails hierher und halten danach an, bis du einen anderen Ordner wählst. Die Mails bleiben so lange im Posteingang:",
        }),
    },
  },

  outbox: {
    title: (n: number) => `Postausgang (${n})`,
    to: (recipients: string) => `An: ${recipients}`,
    from: (address: string) => `Von: ${address}`,
    rejected: (reason: string) => `Abgelehnt: ${reason}`,
    /** `when` wie aus `planLabel`, etwa „morgen um 08:00“. */
    scheduled: (when: string) => `Wird ${when} gesendet`,
    sending: "Wird gesendet …",
    waiting: "Wartet auf Verbindung",
    /** Das Google-Konto hat sein Sendelimit erreicht; `when` wie bei `scheduled`. */
    limited: (when: string) =>
      `Gmail nimmt gerade keine weiteren Mails an. Daylane sendet ${when} weiter.`,
    unclear:
      "Unklar, ob diese Mail hinausging: Die Verbindung brach ab, bevor der Mailserver antwortete. Sendest du sie erneut, kommt sie vielleicht doppelt an.",
    /** Auch wenn jemand den Entwurf im Browser änderte oder sendete. */
    unclearAtGoogle:
      "Unklar, ob diese Mail schon hinausging. Vielleicht wurde ihr Entwurf in Gmail geändert oder gesendet, oder die Verbindung brach ab. Sieh in Gmail unter „Gesendet“ nach. Sendest du sie erneut, kommt sie vielleicht doppelt an.",
    sendAgain: "Erneut senden",
    fileAsSent: "Als gesendet ablegen",
    copyWaits: "Gesendet. Die Kopie in „Gesendet“ fehlt noch.",
    sentWithoutCopy: (reason: string) => `Gesendet, aber ohne Kopie in „Gesendet“: ${reason}`,
    skipCopy: "Auf Kopie verzichten",
    sendNow: "Jetzt senden",
    edit: "Bearbeiten",
  },

  notices: {
    allow: "Zustimmen",
    /** Eine Mail, deren Formular weg ist; `subject` kann leer sein. */
    stranded: (subject: string) =>
      `Deine Mail „${subject || "Ohne Betreff"}“ ließ sich nicht als Entwurf speichern.`,
    reopen: "Wieder öffnen",
    draftOffline: "Der Entwurf liegt nur beim Anbieter und lässt sich offline nicht öffnen.",
    draftGone: "Diesen Entwurf gibt es nicht mehr.",
    /** Unter „Alle Konten“, bis der erste Abruf eines Kontos fertig ist. */
    notFetched: (account: string) =>
      `Das Postfach ${account} ist noch nicht abgerufen. Seine Mails erscheinen hier von selbst.`,
  },
};

export type MailTexts = TextsLike<typeof mail>;
