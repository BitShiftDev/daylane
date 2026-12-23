import type { Account } from "../features/account/account-api";
import type { FolderSummary, MessageSummary } from "../features/mail/mail-api";
import { ago, folder, message } from "./demo-data";

/** Erfundene Beispieldaten des geteilten Postfachs, das über das Konto der Arbeit läuft. */

export const SHARED_MAILBOX: Account = {
  id: "demo-geteilt",
  email: "info@example.org",
  displayName: null,
};

export const SHARED_FOLDERS: FolderSummary[] = [
  folder("geteilt-inbox", "Posteingang", "inbox"),
  folder("geteilt-drafts", "Entwürfe", "drafts"),
  folder("geteilt-sent", "Gesendete Elemente", "sentitems"),
  folder("geteilt-archive", "Archiv", "archive"),
  folder("geteilt-angebote", "Angebote", null),
  folder("geteilt-deleted", "Gelöschte Elemente", "deleteditems"),
];

export const SHARED_MESSAGES: MessageSummary[] = [
  message({
    id: "geteilt-anfrage",
    folderId: "geteilt-inbox",
    conversationId: "conv-anfrage",
    subject: "Anfrage: Planung für ein Bürogebäude",
    fromName: "Jonas Keller",
    fromAddress: "j.keller@kellerbau.example",
    receivedAt: ago(1),
    isRead: false,
    preview: "Guten Tag, wir suchen ein Büro für die Planung eines Neubaus mit drei Geschossen.",
  }),
  message({
    id: "geteilt-termin",
    folderId: "geteilt-inbox",
    conversationId: "conv-besichtigung",
    subject: "Besichtigung nächste Woche",
    fromName: "Sofia Brandt",
    fromAddress: "sofia.brandt@stadtwerke.example",
    receivedAt: ago(5),
    isRead: false,
    preview: "Passt Ihnen Dienstag um 10 Uhr? Der Hausmeister kann dann alle Räume aufschließen.",
  }),
  message({
    id: "geteilt-rechnung",
    folderId: "geteilt-inbox",
    conversationId: "conv-kopierer",
    subject: "Rechnung für die Wartung des Kopierers",
    fromName: "Bürotechnik Nord",
    fromAddress: "rechnung@buerotechnik.example",
    receivedAt: ago(27),
    preview: "Anbei die Rechnung für die Wartung im Dezember.",
  }),
  message({
    id: "geteilt-angebot",
    folderId: "geteilt-angebote",
    conversationId: "conv-angebot",
    subject: "Unser Angebot für die Turnhalle",
    fromName: "Ben Hoff",
    fromAddress: "ben.hoff@example.org",
    receivedAt: ago(24 * 4),
    preview: "Das Angebot ist raus, die Schule meldet sich bis Mitte Januar.",
  }),
];
