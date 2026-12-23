import type { Account } from "../features/account/account-api";
import type { CalendarSummary, EventSummary } from "../features/calendar/calendar-api";
import type { ContactDetail } from "../features/contacts/contacts-api";
import type { FolderSummary, MessageSummary } from "../features/mail/mail-api";
import { at, event, monday } from "./demo-calendar";
import { contact } from "./demo-contacts";
import { ago, folder, message } from "./demo-data";

/** Erfundene Beispieldaten der Konten neben dem der Arbeit. */

export const PRIVATE_ACCOUNT: Account = {
  id: "demo-privat",
  email: "alex@privat.example",
  displayName: "Alex Neumann",
};

export const CLUB_ACCOUNT: Account = {
  id: "demo-verein",
  email: "vorstand@ruderverein.example",
  displayName: "Ruderverein Vorstand",
};

export const PRIVATE_FOLDERS: FolderSummary[] = [
  folder("privat-inbox", "Posteingang", "inbox"),
  folder("privat-drafts", "Entwürfe", "drafts"),
  folder("privat-sent", "Gesendete Elemente", "sentitems"),
  folder("privat-archive", "Archiv", "archive"),
  folder("privat-reisen", "Reisen", null),
  folder("privat-junk", "Junk-E-Mail", "junkemail"),
  folder("privat-deleted", "Gelöschte Elemente", "deleteditems"),
];

export const PRIVATE_MESSAGES: MessageSummary[] = [
  message({
    id: "privat-kino",
    folderId: "privat-inbox",
    conversationId: "conv-kino",
    subject: "Kino am Samstag?",
    fromName: "Nele Sommer",
    fromAddress: "nele@sommer.example",
    receivedAt: ago(1.5),
    isRead: false,
    preview: "Der neue Film läuft um 20 Uhr im Capitol. Soll ich drei Karten nehmen?",
  }),
  message({
    id: "privat-schule",
    folderId: "privat-inbox",
    conversationId: "conv-schule",
    subject: "Elternabend am 14. Januar",
    fromName: "Tomasz Lindner",
    fromAddress: "t.lindner@schule.example",
    receivedAt: ago(8),
    preview: "Liebe Eltern, der Elternabend beginnt um 19 Uhr in Raum 204.",
  }),
  message({
    id: "privat-paket",
    folderId: "privat-inbox",
    conversationId: "conv-paket",
    subject: "Dein Paket kommt morgen",
    fromName: "Paketdienst",
    fromAddress: "noreply@paket.example",
    receivedAt: ago(4),
    isRead: false,
    preview: "Deine Sendung kommt voraussichtlich zwischen 10 und 14 Uhr.",
  }),
  message({
    id: "privat-bahn",
    folderId: "privat-reisen",
    conversationId: "conv-bahn",
    subject: "Buchungsbestätigung Hamburg",
    fromName: "Bahnreisen",
    fromAddress: "buchung@bahn.example",
    receivedAt: ago(24 * 6),
    preview: "Hinfahrt Freitag 16:05 Uhr, Rückfahrt Sonntag 17:32 Uhr.",
  }),
];

export const CLUB_MESSAGES: MessageSummary[] = [
  message({
    id: "verein-halle",
    folderId: "privat-inbox",
    conversationId: "conv-halle",
    subject: "Hallenzeiten ab Januar",
    fromName: "Mira Vogt",
    fromAddress: "mira.vogt@ruderverein.example",
    receivedAt: ago(3),
    isRead: false,
    preview: "Dienstag und Donnerstag ab 18 Uhr sind jetzt fest für uns gebucht.",
  }),
];

export const PRIVATE_CONTACTS: ContactDetail[] = [
  contact({
    id: "privat-ct-nele",
    name: "Nele Sommer",
    givenName: "Nele",
    surname: "Sommer",
    emailAddresses: [{ name: "Nele Sommer", address: "nele@sommer.example" }],
    mobilePhone: "+49 170 5550177",
  }),
  contact({
    id: "privat-ct-oma",
    folderId: "demo-cf-family",
    name: "Oma Ilse",
    givenName: "Ilse",
    homePhones: ["+49 40 5550142"],
  }),
];

export const PRIVATE_CALENDARS: CalendarSummary[] = [
  {
    id: "privat-cal",
    name: "Privat",
    color: "lightRed",
    hexColor: "#b4437a",
    isDefault: true,
    canEdit: true,
    teamsMeetings: false,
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
    ...[-7, 0, 7].map((week) => own(`privat-chor-${week}`, "Chorprobe", week + 1, 19, 21)),
    own("privat-zahnarzt", "Zahnarzt", 2, 8, 9),
    own("privat-kino-abend", "Kino mit Nele", 5, 20, 22),
  ];
}
