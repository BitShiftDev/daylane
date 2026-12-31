import type { FolderSummary, MessageSummary } from "../features/mail/mail-api";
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
    { isRead: false, hasAttachments: true },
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
    { conversationId: "gmail-conv-umzug" },
  ),
  gmail(
    "ausleihe", "INBOX", 9, LIBRARY,
    say({ de: "Deine Ausleihe endet in drei Tagen", en: "Your loan ends in three days" }),
    say({
      de: "Zwei Bücher sind bald fällig. Verlängern kannst du sie online.",
      en: "Two books are due soon. You can renew them online.",
    }),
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
  gmail(
    "fahrrad", "INBOX", 3 * DAY, SHOP,
    say({ de: "Dein Fahrrad ist fertig", en: "Your bike is ready" }),
    say({
      de: "Die Bremsen sind neu eingestellt. Du kannst es ab heute abholen.",
      en: "The brakes have been adjusted. You can pick it up from today.",
    }),
  ),
  gmail(
    "protokoll", "INBOX", 12 * DAY, MIRA,
    say({ de: "Protokoll der letzten Probe", en: "Notes from the last rehearsal" }),
    say({
      de: "Wir haben uns auf das Programm geeinigt. Die Liste steht unten.",
      en: "We agreed on the programme. The list is below.",
    }),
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
    "fahrkarten", "#archive", 6 * DAY,
    {
      fromName: say({ de: "Bahnreisen", en: "Rail Travel" }),
      fromAddress: say({ de: "noreply@bahnreisen.example", en: "noreply@railtravel.example" }),
    },
    say({ de: "Deine Fahrkarten nach Lübeck", en: "Your tickets to York" }),
    say({
      de: "Hinfahrt am Freitag um 14:12 Uhr, Wagen 7.",
      en: "Outward journey on Friday at 14:12, coach 7.",
    }),
    { hasAttachments: true },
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
];
