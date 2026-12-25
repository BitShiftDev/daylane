import type { Account } from "../features/account/account-api";
import type { FolderSummary, MessageSummary } from "../features/mail/mail-api";
import { ago, folder, message } from "./demo-data";
import { BEN, from } from "./demo-people";
import { say } from "./demo-text";

/** Erfundene Beispieldaten des geteilten Postfachs, das über das Konto der Arbeit läuft. */

export const SHARED_MAILBOX: Account = {
  id: "demo-geteilt",
  email: "info@example.org",
  displayName: null,
};

export const SHARED_FOLDERS: FolderSummary[] = [
  folder("geteilt-inbox", say({ de: "Posteingang", en: "Inbox" }), "inbox"),
  folder("geteilt-drafts", say({ de: "Entwürfe", en: "Drafts" }), "drafts"),
  folder("geteilt-sent", say({ de: "Gesendete Elemente", en: "Sent Items" }), "sentitems"),
  folder("geteilt-archive", say({ de: "Archiv", en: "Archive" }), "archive"),
  folder("geteilt-angebote", say({ de: "Angebote", en: "Quotes" }), null),
  folder("geteilt-deleted", say({ de: "Gelöschte Elemente", en: "Deleted Items" }), "deleteditems"),
];

export const SHARED_MESSAGES: MessageSummary[] = [
  message({
    id: "geteilt-anfrage",
    folderId: "geteilt-inbox",
    conversationId: "conv-anfrage",
    subject: say({ de: "Anfrage: Planung für ein Bürogebäude", en: "Enquiry: planning an office building" }),
    fromName: say({ de: "Jonas Keller", en: "Jonah Keller" }),
    fromAddress: say({ de: "j.keller@kellerbau.example", en: "j.keller@kellerbuild.example" }),
    receivedAt: ago(1),
    isRead: false,
    preview: say({
      de: "Guten Tag, wir suchen ein Büro für die Planung eines Neubaus mit drei Geschossen.",
      en: "Hello, we’re looking for a firm to plan a new three-storey building.",
    }),
  }),
  message({
    id: "geteilt-termin",
    folderId: "geteilt-inbox",
    conversationId: "conv-besichtigung",
    subject: say({ de: "Besichtigung nächste Woche", en: "Site visit next week" }),
    fromName: say({ de: "Sofia Brandt", en: "Sophie Brand" }),
    fromAddress: say({ de: "sofia.brandt@stadtwerke.example", en: "sophie.brand@utilities.example" }),
    receivedAt: ago(5),
    isRead: false,
    preview: say({
      de: "Passt Ihnen Dienstag um 10 Uhr? Der Hausmeister kann dann alle Räume aufschließen.",
      en: "Would Tuesday morning suit you? The caretaker can unlock all the rooms then.",
    }),
  }),
  message({
    id: "geteilt-rechnung",
    folderId: "geteilt-inbox",
    conversationId: "conv-kopierer",
    subject: say({
      de: "Rechnung für die Wartung des Kopierers",
      en: "Invoice for the photocopier maintenance",
    }),
    fromName: say({ de: "Bürotechnik Nord", en: "Office Equipment North" }),
    fromAddress: say({ de: "rechnung@buerotechnik.example", en: "invoice@officeequipment.example" }),
    receivedAt: ago(27),
    preview: say({
      de: "Anbei die Rechnung für die Wartung im Dezember.",
      en: "Attached is the invoice for the maintenance in December.",
    }),
  }),
  message({
    id: "geteilt-angebot",
    folderId: "geteilt-angebote",
    conversationId: "conv-angebot",
    subject: say({ de: "Unser Angebot für die Turnhalle", en: "Our quote for the sports hall" }),
    ...from(BEN),
    receivedAt: ago(24 * 4),
    preview: say({
      de: "Das Angebot ist raus, die Schule meldet sich bis Mitte Januar.",
      en: "The quote has gone out, the school will get back to us by mid-January.",
    }),
  }),
];
