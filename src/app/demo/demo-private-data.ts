import type { Account } from "../features/account/account-api";
import type { CalendarSummary, EventSummary } from "../features/calendar/calendar-api";
import type { ContactDetail } from "../features/contacts/contacts-api";
import type { FolderSummary, MessageSummary } from "../features/mail/mail-api";
import { at, event, monday } from "./demo-calendar";
import { contact } from "./demo-contacts";
import { ago, folder, message } from "./demo-data";
import { say } from "./demo-text";

/** Erfundene Beispieldaten der Konten neben dem der Arbeit. */

export const PRIVATE_ACCOUNT: Account = {
  id: "demo-privat",
  email: say({ de: "alex@privat.example", en: "alex@home.example" }),
  displayName: say({ de: "Alex Neumann", en: "Alex Newman" }),
};

export const CLUB_ACCOUNT: Account = {
  id: "demo-verein",
  email: say({ de: "vorstand@ruderverein.example", en: "committee@rowingclub.example" }),
  displayName: say({ de: "Ruderverein Vorstand", en: "Rowing Club Committee" }),
};

export const GOOGLE_ACCOUNT: Account = {
  id: "demo-google",
  email: say({ de: "alex.neumann@mail.example", en: "alex.newman@mail.example" }),
  displayName: say({ de: "Alex Neumann", en: "Alex Newman" }),
};

export const PRIVATE_FOLDERS: FolderSummary[] = [
  folder("privat-inbox", say({ de: "Posteingang", en: "Inbox" }), "inbox"),
  folder("privat-drafts", say({ de: "Entwürfe", en: "Drafts" }), "drafts"),
  folder("privat-sent", say({ de: "Gesendete Elemente", en: "Sent Items" }), "sentitems"),
  folder("privat-archive", say({ de: "Archiv", en: "Archive" }), "archive"),
  folder("privat-reisen", say({ de: "Reisen", en: "Travel" }), null),
  folder("privat-junk", say({ de: "Junk-E-Mail", en: "Junk Email" }), "junkemail"),
  folder("privat-deleted", say({ de: "Gelöschte Elemente", en: "Deleted Items" }), "deleteditems"),
];

export const PRIVATE_MESSAGES: MessageSummary[] = [
  message({
    id: "privat-kino",
    folderId: "privat-inbox",
    conversationId: "conv-kino",
    subject: say({ de: "Kino am Samstag?", en: "Cinema on Saturday?" }),
    fromName: say({ de: "Nele Sommer", en: "Nell Summers" }),
    fromAddress: say({ de: "nele@sommer.example", en: "nell@summers.example" }),
    receivedAt: ago(1.5),
    isRead: false,
    preview: say({
      de: "Der neue Film läuft um 20 Uhr im Capitol. Soll ich drei Karten nehmen?",
      en: "The new film is on at 8 in the evening. Shall I get three tickets?",
    }),
  }),
  message({
    id: "privat-schule",
    folderId: "privat-inbox",
    conversationId: "conv-schule",
    subject: say({ de: "Elternabend am 14. Januar", en: "Parents’ evening on 14 January" }),
    fromName: say({ de: "Tomasz Lindner", en: "Thomas Lindley" }),
    fromAddress: say({ de: "t.lindner@schule.example", en: "t.lindley@school.example" }),
    receivedAt: ago(8),
    preview: say({
      de: "Liebe Eltern, der Elternabend beginnt um 19 Uhr in Raum 204.",
      en: "Dear parents, the parents’ evening starts at 7 in room 204.",
    }),
  }),
  message({
    id: "privat-paket",
    folderId: "privat-inbox",
    conversationId: "conv-paket",
    subject: say({ de: "Dein Paket kommt morgen", en: "Your parcel arrives tomorrow" }),
    fromName: say({ de: "Paketdienst", en: "Parcel service" }),
    fromAddress: say({ de: "noreply@paket.example", en: "noreply@parcel.example" }),
    receivedAt: ago(4),
    isRead: false,
    preview: say({
      de: "Deine Sendung kommt voraussichtlich zwischen 10 und 14 Uhr.",
      en: "Your delivery is expected between 10 in the morning and 2 in the afternoon.",
    }),
  }),
  message({
    id: "privat-bahn",
    folderId: "privat-reisen",
    conversationId: "conv-bahn",
    subject: say({ de: "Buchungsbestätigung Hamburg", en: "Booking confirmation: weekend by the sea" }),
    fromName: say({ de: "Bahnreisen", en: "Rail travel" }),
    fromAddress: say({ de: "buchung@bahn.example", en: "bookings@rail.example" }),
    receivedAt: ago(24 * 6),
    preview: say({
      de: "Hinfahrt Freitag 16:05 Uhr, Rückfahrt Sonntag 17:32 Uhr.",
      en: "Outbound on Friday afternoon, return on Sunday evening.",
    }),
  }),
  // Auf dem Handy angefangen, siehe DEMO_REMOTE_DRAFTS.
  message({
    id: "privat-entwurf",
    folderId: "privat-drafts",
    conversationId: "conv-schule",
    subject: say({ de: "Re: Elternabend am 14. Januar", en: "Re: Parents’ evening on 14 January" }),
    fromName: PRIVATE_ACCOUNT.displayName,
    fromAddress: PRIVATE_ACCOUNT.email,
    receivedAt: ago(2),
    hasAttachments: true,
    preview: say({
      de: "Hallo Herr Lindner, zum Elternabend bringe ich den ausgefüllten Bogen mit.",
      en: "Hello Mr Lindley, I’ll bring the completed form to the parents’ evening.",
    }),
  }),
];

export const CLUB_MESSAGES: MessageSummary[] = [
  message({
    id: "verein-halle",
    folderId: "privat-inbox",
    conversationId: "conv-halle",
    subject: say({ de: "Hallenzeiten ab Januar", en: "Gym slots from January" }),
    fromName: say({ de: "Mira Vogt", en: "Mira Vance" }),
    fromAddress: say({ de: "mira.vogt@ruderverein.example", en: "mira.vance@rowingclub.example" }),
    receivedAt: ago(3),
    isRead: false,
    preview: say({
      de: "Dienstag und Donnerstag ab 18 Uhr sind jetzt fest für uns gebucht.",
      en: "Tuesday and Thursday evenings are now booked for us for good.",
    }),
  }),
];

export const PRIVATE_CONTACTS: ContactDetail[] = [
  contact({
    id: "privat-ct-nele",
    name: say({ de: "Nele Sommer", en: "Nell Summers" }),
    givenName: say({ de: "Nele", en: "Nell" }),
    surname: say({ de: "Sommer", en: "Summers" }),
    emailAddresses: [{ name: say({ de: "Nele Sommer", en: "Nell Summers" }), address: say({ de: "nele@sommer.example", en: "nell@summers.example" }) }],
    mobilePhone: say({ de: "+49 170 5550177", en: "07700 900177" }),
  }),
  contact({
    id: "privat-ct-oma",
    folderId: "demo-cf-family",
    name: say({ de: "Oma Ilse", en: "Granny Elsie" }),
    givenName: say({ de: "Ilse", en: "Elsie" }),
    homePhones: [say({ de: "+49 40 5550142", en: "01632 960142" })],
  }),
];

export const PRIVATE_CALENDARS: CalendarSummary[] = [
  {
    id: "privat-cal",
    name: say({ de: "Privat", en: "Personal" }),
    color: "lightRed",
    hexColor: "#b4437a",
    isDefault: true,
    canEdit: true,
    teamsMeetings: false,
    isLocal: false,
  },
];

export function privateEvents(now = new Date()): EventSummary[] {
  const base = monday(now);
  const own = (id: string, subject: string, day: number, from: number, to: number) =>
    event({
      id,
      calendarId: "privat-cal",
      subject,
      start: at(base, day, from),
      end: at(base, day, to),
    });
  return [
    ...[-7, 0, 7].map((week) => own(`privat-chor-${week}`, say({
      de: "Chorprobe",
      en: "Choir practice",
    }), week + 1, 19, 21)),
    own("privat-zahnarzt", say({ de: "Zahnarzt", en: "Dentist" }), 2, 8, 9),
    own("privat-kino-abend", say({ de: "Kino mit Nele", en: "Cinema with Nell" }), 5, 20, 22),
  ];
}
