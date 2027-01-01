import type {
  FolderSummary,
  InlineImage,
  LabelSummary,
  MessageDetail,
  MessageSummary,
  Recipient,
  RemoteAttachment,
} from "../features/mail/mail-api";
import { ago, folder, message } from "./demo-data";
import { GOOGLE_ACCOUNT } from "./demo-private-data";
import { say } from "./demo-text";

/** Erfundene Beispieldaten des Google-Kontos. */

const DAY = 24;

/** Die sechs Plätze, unter denen Daylane jede Mail von Gmail zeigt. */
export const GMAIL_FOLDERS: readonly FolderSummary[] = [
  folder("INBOX", say({ de: "Posteingang", en: "Inbox" }), "inbox"),
  folder("DRAFT", say({ de: "Entwürfe", en: "Drafts" }), "drafts"),
  folder("SENT", say({ de: "Gesendete Elemente", en: "Sent Items" }), "sentitems"),
  folder("#archive", say({ de: "Archiv", en: "Archive" }), "archive"),
  folder("SPAM", say({ de: "Junk-E-Mail", en: "Junk Email" }), "junkemail"),
  folder("TRASH", say({ de: "Gelöschte Elemente", en: "Deleted Items" }), "deleteditems"),
];

function label(
  id: string,
  name: string,
  colors: readonly [text: string, background: string] | null,
  overrides: Partial<LabelSummary> = {},
): LabelSummary {
  return {
    id,
    name,
    textColor: colors?.[0] ?? null,
    backgroundColor: colors?.[1] ?? null,
    sidebar: "show",
    inLists: true,
    unreadCount: 0,
    olderMissing: true,
    ...overrides,
  };
}

const CLUB = "Label_1";
const CHOIR = "Label_2";
const DATES = "Label_3";
const MOVING = "Label_4";
const LIBRARY_LABEL = "Label_5";
const BILLS = "Label_6";
const TRAVEL = "Label_7";

/** Eigene Labels, mit Farben aus der Auswahl von Gmail. Die Zahlen rechnet `DemoGmailBackend`. */
export const GMAIL_LABELS: readonly LabelSummary[] = [
  label(CLUB, say({ de: "Verein", en: "Club" }), ["#ffffff", "#a479e2"]),
  label(CHOIR, say({ de: "Verein/Chor", en: "Club/Choir" }), ["#ffffff", "#0b804b"]),
  label(DATES, say({ de: "Termine", en: "Dates" }), null),
  label(MOVING, say({ de: "Umzug", en: "Move" }), ["#594c05", "#fbe983"]),
  // Steht nur an der offenen Mail; in der Ordnerleiste fehlt es.
  label(LIBRARY_LABEL, say({ de: "Bücherei", en: "Library" }), null, {
    sidebar: "hide",
    inLists: false,
  }),
  // So blass lässt sich die Schrift bei Gmail einstellen; Daylane nimmt eine lesbare. In der
  // Ordnerleiste steht es nur, weil die Mail vom Fahrradladen ungelesen ist.
  label(BILLS, say({ de: "Rechnungen", en: "Bills" }), ["#ffffff", "#fad165"], {
    sidebar: "showIfUnread",
  }),
  // Seine Mails liegen im Archiv und kommen erst beim Öffnen.
  label(TRAVEL, say({ de: "Reisen", en: "Travel" }), ["#ffffff", "#285bac"]),
];

const MIRA = {
  fromName: say({ de: "Mira Falk", en: "Mira Falcon" }),
  fromAddress: say({ de: "mira@falk.example", en: "mira@falcon.example" }),
};
const LENA = {
  fromName: say({ de: "Lena Vogt", en: "Lena Vaughan" }),
  fromAddress: say({ de: "lena@vogt.example", en: "lena@vaughan.example" }),
};
const LIBRARY = {
  fromName: say({ de: "Stadtbücherei", en: "City Library" }),
  fromAddress: say({ de: "noreply@buecherei.example", en: "noreply@library.example" }),
};
const GARDEN = {
  fromName: say({ de: "Gartenpost", en: "Garden Post" }),
  fromAddress: say({ de: "newsletter@gartenpost.example", en: "newsletter@gardenpost.example" }),
};
const RAIL = {
  fromName: say({ de: "Bahnreisen", en: "Rail Travel" }),
  fromAddress: say({ de: "noreply@bahnreisen.example", en: "noreply@railtravel.example" }),
};
const HOTEL = {
  fromName: say({ de: "Pension Hafenblick", en: "Harbour View Guesthouse" }),
  fromAddress: say({ de: "post@hafenblick.example", en: "hello@harbourview.example" }),
};
const SHOP = {
  fromName: say({ de: "Fahrradladen", en: "Bike Shop" }),
  fromAddress: say({ de: "noreply@fahrradladen.example", en: "noreply@bikeshop.example" }),
};
const SELF = {
  fromName: GOOGLE_ACCOUNT.displayName,
  fromAddress: GOOGLE_ACCOUNT.email,
};

function gmail(
  id: string,
  folderId: string,
  hours: number,
  sender: { fromName: string | null; fromAddress: string },
  subject: string,
  preview: string,
  overrides: Partial<MessageSummary> = {},
): MessageSummary {
  return message({
    accountId: GOOGLE_ACCOUNT.id,
    id: `gmail-${id}`,
    folderId,
    conversationId: `gmail-conv-${id}`,
    ...sender,
    subject,
    preview,
    receivedAt: ago(hours),
    ...overrides,
  });
}

/** Mails, wie sie beim Abgleich ankommen, die neuesten zuerst. */
export const GMAIL_MESSAGES: readonly MessageSummary[] = [
  gmail(
    "chor", "INBOX", 1.2, MIRA,
    say({ de: "Noten für das Frühjahrskonzert", en: "Sheet music for the spring concert" }),
    say({
      de: "Hallo zusammen, im Anhang sind die Noten für die ersten drei Stücke. Probe ist wie immer am Donnerstag.",
      en: "Hello everyone, attached is the music for the first three pieces. We rehearse on Thursday as usual.",
    }),
    { isRead: false, hasAttachments: true, labels: [CLUB, CHOIR, DATES] },
  ),
  gmail(
    "umzug", "INBOX", 3, LENA,
    say({ de: "AW: Umzug am Samstag", en: "RE: Moving on Saturday" }),
    say({
      de: "Super, dann bis neun! Kaffee gibt es, bring nur feste Schuhe mit.",
      en: "Great, see you at nine! There will be coffee, just bring sturdy shoes.",
    }),
    { isRead: false },
  ),
  gmail(
    "umzug-antwort", "SENT", 5, SELF,
    say({ de: "AW: Umzug am Samstag", en: "RE: Moving on Saturday" }),
    say({ de: "Ich helfe gern. Reicht neun Uhr?", en: "Happy to help. Is nine early enough?" }),
    // Die Antwort darauf trägt das Label bei Gmail nicht; die Unterhaltung behält es.
    { conversationId: "gmail-conv-umzug", labels: [MOVING] },
  ),
  gmail(
    "ausleihe", "INBOX", 9, LIBRARY,
    say({ de: "Deine Ausleihe endet in drei Tagen", en: "Your loan ends in three days" }),
    say({
      de: "Zwei Bücher sind bald fällig. Verlängern kannst du sie online.",
      en: "Two books are due soon. You can renew them online.",
    }),
    { labels: [LIBRARY_LABEL] },
  ),
  gmail(
    "garten", "INBOX", 1.5 * DAY, GARDEN,
    say({ de: "Was jetzt schon keimt", en: "What sprouts already" }),
    say({
      de: "Chili und Paprika dürfen auf die Fensterbank. Diese Sorten haben sich bewährt.",
      en: "Chillies and peppers can go on the windowsill. These varieties have proved themselves.",
    }),
    { isRead: false },
  ),
  // An sich selbst: Archiviert liegt sie in „Gesendet“.
  gmail(
    "einkauf", "INBOX", 2.2 * DAY, SELF,
    say({ de: "Einkaufsliste für Samstag", en: "Shopping list for Saturday" }),
    say({
      de: "Umzugskartons, Klebeband, zwei Kästen Wasser und Brötchen für alle.",
      en: "Moving boxes, tape, two crates of water and rolls for everyone.",
    }),
  ),
  gmail(
    "fahrrad", "INBOX", 3 * DAY, SHOP,
    say({ de: "Dein Fahrrad ist fertig", en: "Your bike is ready" }),
    say({
      de: "Die Bremsen sind neu eingestellt. Du kannst es ab heute abholen.",
      en: "The brakes have been adjusted. You can pick it up from today.",
    }),
    { isRead: false, labels: [BILLS] },
  ),
  gmail(
    "protokoll", "INBOX", 12 * DAY, MIRA,
    say({ de: "Protokoll der letzten Probe", en: "Notes from the last rehearsal" }),
    say({
      de: "Wir haben uns auf das Programm geeinigt. Die Liste steht unten.",
      en: "We agreed on the programme. The list is below.",
    }),
    { labels: [CHOIR] },
  ),
  gmail(
    "feiertage", "INBOX", 19 * DAY, LIBRARY,
    say({ de: "Geschlossen an den Feiertagen", en: "Closed over the holidays" }),
    say({
      de: "Zwischen den Jahren bleibt die Bücherei zu. Rückgaben gehen über den Automaten.",
      en: "The library stays closed between the years. Returns go through the machine.",
    }),
  ),
  gmail(
    "wohnung", "SENT", 25 * DAY, SELF,
    say({ de: "Glückwunsch zur Wohnung", en: "Congratulations on the flat" }),
    say({ de: "Wie schön, dass es geklappt hat!", en: "So glad it worked out!" }),
  ),
  gmail(
    "rad-angebot", "INBOX", 48 * DAY, SHOP,
    say({ de: "Wintercheck für dein Rad", en: "Winter check for your bike" }),
    say({
      de: "Licht, Bremsen, Kette: Bis Ende des Monats prüfen wir alles zum halben Preis.",
      en: "Lights, brakes, chain: until the end of the month we check everything at half price.",
    }),
  ),
  gmail(
    "stimmbildung", "INBOX", 70 * DAY, MIRA,
    say({ de: "Stimmbildung im November", en: "Voice training in November" }),
    say({
      de: "Es sind noch zwei Plätze frei. Meldet euch bis Freitag bei mir.",
      en: "There are two places left. Let me know by Friday.",
    }),
  ),
  gmail(
    "entwurf", "DRAFT", 2 * DAY, SELF,
    say({ de: "Geschenk für Mira", en: "A present for Mira" }),
    say({
      de: "Hast du schon eine Idee? Ich dachte an Karten für die Oper",
      en: "Do you have an idea yet? I was thinking of opera tickets",
    }),
  ),
  gmail(
    "fahrkarten", "#archive", 6 * DAY, RAIL,
    say({ de: "Deine Fahrkarten nach Lübeck", en: "Your tickets to York" }),
    say({
      de: "Hinfahrt am Freitag um 14:12 Uhr, Wagen 7.",
      en: "Outward journey on Friday at 14:12, coach 7.",
    }),
    { hasAttachments: true, labels: [TRAVEL] },
  ),
  gmail(
    "zimmer", "#archive", 8 * DAY, HOTEL,
    say({ de: "Dein Zimmer ist reserviert", en: "Your room is booked" }),
    say({
      de: "Zwei Nächte mit Frühstück. Den Schlüssel gibt es ab 15 Uhr.",
      en: "Two nights with breakfast. Keys are available from 3 pm.",
    }),
    { labels: [TRAVEL] },
  ),
  gmail(
    "ausflug", "#archive", 10 * DAY, LENA,
    say({ de: "Was wir uns ansehen könnten", en: "What we could go and see" }),
    say({
      de: "Ich habe eine Liste gemacht: die Altstadt, den Hafen und das kleine Museum.",
      en: "I’ve made a list: the old town, the harbour and the little museum.",
    }),
    { labels: [TRAVEL, DATES] },
  ),
  gmail(
    "sitzplatz", "#archive", 41 * DAY, RAIL,
    say({ de: "Dein Sitzplatz hat sich geändert", en: "Your seat has changed" }),
    say({
      de: "Der Zug fährt mit anderen Wagen. Du sitzt jetzt in Wagen 4.",
      en: "The train has different coaches. You are now in coach 4.",
    }),
    { labels: [TRAVEL] },
  ),
  gmail(
    "berge", "#archive", 96 * DAY, LENA,
    say({ de: "Fotos aus den Bergen", en: "Photos from the mountains" }),
    say({
      de: "Das Wetter hat bis zum letzten Tag gehalten. Die schönsten habe ich ausgesucht.",
      en: "The weather held until the very last day. I’ve picked the best ones.",
    }),
    { labels: [TRAVEL] },
  ),
  gmail(
    "huette", "#archive", 120 * DAY, HOTEL,
    say({ de: "Danke für deinen Besuch", en: "Thank you for your visit" }),
    say({
      de: "Schön, dass du da warst. Über ein paar Zeilen ins Gästebuch freuen wir uns.",
      en: "It was lovely to have you. A few lines in our guest book would make us happy.",
    }),
    { labels: [TRAVEL] },
  ),
  gmail(
    "mietvertrag", "#archive", 33 * DAY, LENA,
    say({ de: "Endlich unterschrieben", en: "Signed at last" }),
    say({
      de: "Der Mietvertrag ist da. Ab Januar wohnen wir zwei Straßen weiter.",
      en: "We have the lease. From January we’ll live two streets away.",
    }),
  ),
  gmail(
    "gewinn", "SPAM", 1 * DAY,
    {
      fromName: say({ de: "Glückszentrale", en: "Lucky Centre" }),
      fromAddress: say({ de: "gewinn@glueck.example", en: "prize@lucky.example" }),
    },
    say({ de: "Du hast gewonnen!!!", en: "You are a winner!!!" }),
    say({ de: "Klicke schnell, bevor dein Preis verfällt.", en: "Click fast before your prize expires." }),
    { isRead: false },
  ),
  gmail(
    "katalog", "TRASH", 4 * DAY, GARDEN,
    say({ de: "Der neue Katalog ist da", en: "The new catalogue is here" }),
    say({ de: "Blättern lohnt sich, auch ohne Garten.", en: "Worth a browse, even without a garden." }),
  ),
  gmail(
    "absage", "TRASH", 7 * DAY, SELF,
    say({ de: "Dienstag klappt leider nicht", en: "Tuesday won’t work after all" }),
    say({
      de: "Können wir die Probe im kleinen Kreis auf Mittwoch legen?",
      en: "Could we move the small rehearsal to Wednesday?",
    }),
  ),
];

/** Diese Mail liest jemand nach einer Weile „bei Gmail“. */
export const READ_AT_GMAIL = "gmail-umzug";

const person = ({ fromName, fromAddress }: { fromName: string | null; fromAddress: string }) =>
  ({ name: fromName, address: fromAddress }) satisfies Recipient;

/** Texte je Mail-ID; fehlt einer, zeigt die Demo die Vorschau als Text. */
export const GMAIL_DETAILS: Record<string, MessageDetail> = {
  "gmail-chor": {
    toRecipients: [person(SELF)],
    ccRecipients: [person(LENA)],
    body: {
      contentType: "html",
      content: say({
        de: `<p>Hallo zusammen,</p>
<p>im Anhang sind die Noten für die ersten drei Stücke. Probe ist wie immer am
<b>Donnerstag um 19 Uhr</b>, diesmal im kleinen Saal.</p>
<ul><li>Abendlied</li><li>Der Mond ist aufgegangen</li><li>Kein schöner Land</li></ul>
<p>Bis dann<br>Mira</p>`,
        en: `<p>Hello everyone,</p>
<p>attached is the music for the first three pieces. We rehearse as usual on
<b>Thursday at 7 pm</b>, this time in the small hall.</p>
<ul><li>Evening Song</li><li>Greensleeves</li><li>Scarborough Fair</li></ul>
<p>See you then<br>Mira</p>`,
      }),
    },
  },
  "gmail-umzug": {
    toRecipients: [person(SELF)],
    ccRecipients: [],
    body: {
      contentType: "text",
      content: say({
        de: "Super, dann bis neun!\n\nKaffee gibt es, bring nur feste Schuhe mit. Der Transporter steht ab halb neun vor der Tür.\n\nLena",
        en: "Great, see you at nine!\n\nThere will be coffee, just bring sturdy shoes. The van will be outside from half past eight.\n\nLena",
      }),
    },
  },
  "gmail-umzug-antwort": {
    toRecipients: [person(LENA)],
    ccRecipients: [],
    body: {
      contentType: "text",
      content: say({ de: "Ich helfe gern. Reicht neun Uhr?", en: "Happy to help. Is nine early enough?" }),
    },
  },
  "gmail-garten": {
    toRecipients: [person(SELF)],
    ccRecipients: [],
    body: {
      contentType: "html",
      content: `<h2>${say({ de: "Was jetzt schon keimt", en: "What sprouts already" })}</h2>
<p><img src="cid:keimlinge@gartenpost.example" alt="${say({
        de: "Drei Keimlinge in Töpfen",
        en: "Three seedlings in pots",
      })}" width="320" height="140"></p>
<p>${say({
        de: "Chili und Paprika dürfen auf die Fensterbank. Diese Sorten haben sich bewährt: Rote Laterne, Gelbe Glocke und Kleiner Teufel.",
        en: "Chillies and peppers can go on the windowsill. These varieties have proved themselves: Red Lantern, Yellow Bell and Little Devil.",
      })}</p>`,
    },
  },
  "gmail-wohnung": {
    toRecipients: [person(LENA)],
    ccRecipients: [],
    body: {
      contentType: "text",
      content: say({
        de: "Wie schön, dass es geklappt hat! Sag Bescheid, wenn ihr beim Umzug Hilfe braucht.",
        en: "So glad it worked out! Let me know if you need help with the move.",
      }),
    },
  },
  "gmail-entwurf": {
    toRecipients: [person(LENA)],
    ccRecipients: [],
    body: {
      contentType: "text",
      content: say({
        de: "Hast du schon eine Idee? Ich dachte an Karten für die Oper",
        en: "Do you have an idea yet? I was thinking of opera tickets",
      }),
    },
  },
};

const SEEDLINGS = `<svg xmlns="http://www.w3.org/2000/svg" width="320" height="140" viewBox="0 0 320 140">
<rect width="320" height="140" rx="10" fill="#e6f0dc"/>
${[60, 160, 260]
  .map(
    (x) => `<path d="M${x} 92V52" stroke="#4d8a3a" stroke-width="5"/>
<path d="M${x} 62q-26-4-28-26 26 0 28 26zM${x} 54q26-4 28-26-26 0-28 26z" fill="#6bab52"/>
<path d="M${x - 26} 90h52l-8 34h-36z" fill="#b5653a"/>`,
  )
  .join("")}
</svg>`;

/** Bilder je Mail-ID, die der Text mit `cid:` einbindet. */
export const GMAIL_INLINE_IMAGES: Record<string, InlineImage[]> = {
  "gmail-garten": [
    {
      contentId: "keimlinge@gartenpost.example",
      url: `data:image/svg+xml;base64,${btoa(SEEDLINGS)}`,
    },
  ],
};

/** Anhänge je Mail-ID; die ID ist wie beim Kern die `partId`. */
export const GMAIL_ATTACHMENTS: Record<string, RemoteAttachment[]> = {
  "gmail-chor": [
    {
      id: "1",
      name: say({ de: "Noten Frühjahrskonzert.pdf", en: "Spring concert music.pdf" }),
      contentType: "application/pdf",
      size: 1_340_000,
      isInline: false,
      kind: "file",
    },
  ],
  "gmail-fahrkarten": [
    {
      id: "1",
      name: say({ de: "Fahrkarten Lübeck.pdf", en: "Tickets York.pdf" }),
      contentType: "application/pdf",
      size: 96_000,
      isInline: false,
      kind: "file",
    },
  ],
};
