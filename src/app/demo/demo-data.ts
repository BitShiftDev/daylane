import type { Account } from "../features/account/account-api";
import type {
  AttachmentItem,
  FolderSummary,
  InlineImage,
  MessageDetail,
  MessageSummary,
  RemoteAttachment,
} from "../features/mail/mail-api";
import { ALEX, ANNA, BEN, CARLA, JANA, JOERG, from } from "./demo-people";
import { say } from "./demo-text";
import { looksLikePerson } from "./sender-kind";

/** Erfundene Beispieldaten für den Demo-Modus; Adressen unter example.org. */

/** Firma der Beispieldaten, etwa im Bild unter einer Mail. */
export const COMPANY = say({ de: "Nordlicht Planung", en: "Northlight Planning" });

/** Das Konto der Arbeit; Mails und Termine der Demo gehören ihm, wenn nichts anderes dabeisteht. */
export const WORK_ACCOUNT: Account = {
  id: "demo-user",
  email: ALEX.address,
  displayName: ALEX.name,
};

/** Zeitpunkt vor `hours` Stunden, damit „heute“ und „gestern“ in der Liste stimmen. */
export function ago(hours: number): string {
  return new Date(Date.now() - hours * 3_600_000).toISOString();
}

export function folder(
  id: string,
  name: string,
  role: FolderSummary["role"],
  parentId = "root",
): FolderSummary {
  return { id, parentId, name, role, unreadCount: 0, totalCount: 0, olderMissing: false };
}

export const DEMO_FOLDERS: FolderSummary[] = [
  folder("inbox-id", say({ de: "Posteingang", en: "Inbox" }), "inbox"),
  folder("drafts-id", say({ de: "Entwürfe", en: "Drafts" }), "drafts"),
  folder("sent-id", say({ de: "Gesendete Elemente", en: "Sent Items" }), "sentitems"),
  folder("archive-id", say({ de: "Archiv", en: "Archive" }), "archive"),
  folder("projects-id", say({ de: "Projekte", en: "Projects" }), null, "archive-id"),
  folder("news-id", say({ de: "Newsletter", en: "Newsletters" }), null),
  folder("junk-id", say({ de: "Junk-E-Mail", en: "Junk Email" }), "junkemail"),
  folder("deleted-id", say({ de: "Gelöschte Elemente", en: "Deleted Items" }), "deleteditems"),
];

export function message(overrides: Partial<MessageSummary> & { id: string }): MessageSummary {
  return {
    // Setzt erst `DemoAccountBackend` ein.
    accountId: "",
    folderId: "inbox-id",
    conversationId: null,
    subject: null,
    fromName: null,
    fromAddress: null,
    receivedAt: ago(1),
    isRead: true,
    hasAttachments: false,
    isFlagged: false,
    preview: null,
    categories: [],
    labels: [],
    fromPerson: looksLikePerson(overrides.fromAddress ?? null),
    ...overrides,
  };
}

export const DEMO_MESSAGES: MessageSummary[] = [
  message({
    id: "plan-1",
    conversationId: "conv-plan",
    subject: say({ de: "Abstimmung Projektplan Q1", en: "Q1 project plan review" }),
    ...from(ANNA),
    receivedAt: ago(30),
    preview: say({
      de: "Hallo zusammen, anbei der Entwurf für das erste Quartal. Wann passt es euch?",
      en: "Hello everyone, here’s the draft for the first quarter. When would suit you?",
    }),
    hasAttachments: true,
  }),
  message({
    id: "plan-2",
    folderId: "sent-id",
    conversationId: "conv-plan",
    subject: say({ de: "AW: Abstimmung Projektplan Q1", en: "RE: Q1 project plan review" }),
    ...from(ALEX),
    receivedAt: ago(28),
    preview: say({ de: "Dienstag Vormittag geht bei mir.", en: "Tuesday morning works for me." }),
  }),
  message({
    id: "plan-3",
    conversationId: "conv-plan",
    subject: say({ de: "AW: AW: Abstimmung Projektplan Q1", en: "RE: RE: Q1 project plan review" }),
    ...from(BEN),
    receivedAt: ago(2),
    isRead: false,
    preview: say({
      de: "Dienstag passt mir auch, ich buche den Raum.",
      en: "Tuesday suits me too, I’ll book the room.",
    }),
  }),
  message({
    id: "invoice",
    categories: [say({ de: "Rechnung", en: "Invoice" }), say({ de: "Dringend", en: "Urgent" })],
    conversationId: "conv-invoice",
    subject: say({ de: "Rechnung Dezember", en: "December invoice" }),
    fromName: say({ de: "Buchhaltung", en: "Billing" }),
    fromAddress: say({ de: "buchhaltung@example.org", en: "billing@example.org" }),
    receivedAt: ago(5),
    isRead: false,
    isFlagged: true,
    hasAttachments: true,
    preview: say({
      de: "Im Anhang die Rechnung für Dezember. Bitte bis zum 20. prüfen.",
      en: "Attached is the invoice for December. Please check it by the 20th.",
    }),
  }),
  message({
    id: "lunch",
    conversationId: "conv-lunch",
    subject: say({ de: "Mittagessen morgen?", en: "Lunch tomorrow?" }),
    ...from(CARLA),
    receivedAt: ago(7),
    preview: say({
      de: "Wollen wir morgen zusammen essen gehen? Die Kantine hat Linsensuppe.",
      en: "Shall we have lunch together tomorrow? The canteen has lentil soup.",
    }),
  }),
  message({
    id: "contract",
    categories: [say({ de: "Kunde Nordlicht", en: "Northlight client" })],
    conversationId: "conv-contract",
    subject: say({ de: "Freigabe für den Nordlicht-Vertrag", en: "Approval for the Northlight contract" }),
    ...from(JANA),
    receivedAt: ago(3),
    isRead: false,
    preview:
      say({
        de: "Der Vertrag ist von der Rechtsabteilung zurück, zwei Stellen sind geändert. Schaust du vor dem Kundentermin kurz drüber?",
        en: "The contract is back from legal with two changes. Could you take a quick look before the client meeting?",
      }),
  }),
  message({
    id: "tickets",
    conversationId: "conv-tickets",
    subject: say({ de: "3 Tickets warten auf Rückmeldung", en: "3 tickets are waiting for a reply" }),
    fromName: say({ de: "Ticketsystem", en: "Ticket system" }),
    fromAddress: "noreply@example.org",
    receivedAt: ago(9),
    preview: say({
      de: "Dir sind drei offene Tickets zugewiesen, das älteste seit vier Tagen.",
      en: "Three open tickets are assigned to you, the oldest for four days.",
    }),
  }),
  message({
    id: "old-offer",
    conversationId: "conv-offer",
    subject: say({ de: "Angebot Teamausflug", en: "Quote for the team outing" }),
    ...from(CARLA),
    receivedAt: ago(24 * 9),
    preview: say({
      de: "Hier das Angebot vom Seminarhaus. Älter als „Angekommen“ zurückreicht.",
      en: "Here’s the quote from the retreat centre. Older than “Arrived” goes back.",
    }),
  }),
  message({
    id: "newsletter",
    folderId: "news-id",
    conversationId: "conv-news",
    subject: say({ de: "Neuigkeiten aus dem Team", en: "News from the team" }),
    fromName: say({ de: "Team-Newsletter", en: "Team newsletter" }),
    fromAddress: "newsletter@example.org",
    receivedAt: ago(50),
    isRead: false,
    preview: say({
      de: "Diese Woche: neue Kolleginnen, das Sommerfest und ein Rückblick.",
      en: "This week: new colleagues, the summer party and a look back.",
    }),
  }),
  message({
    id: "draft-outlook",
    folderId: "drafts-id",
    conversationId: "conv-moebel",
    subject: say({ de: "Angebot Büromöbel", en: "Quote for office furniture" }),
    ...from(ALEX),
    receivedAt: ago(20),
    preview: say({
      de: "Hallo Herr Krämer, vielen Dank für das Angebot. Bevor wir bestellen,",
      en: "Hello Mr Cramer, thank you for the quote. Before we order,",
    }),
  }),
  // Von der Beispielregel sortiert, siehe demo-rules.ts.
  message({
    id: "tickets-sorted",
    folderId: "projects-id",
    conversationId: "conv-tickets-sorted",
    subject: say({ de: "Ticket 482 wurde gelöst", en: "Ticket 482 has been resolved" }),
    fromName: say({ de: "Ticketsystem", en: "Ticket system" }),
    fromAddress: "noreply@example.org",
    receivedAt: ago(4),
    preview: say({
      de: "Das Ticket „Drucker im 2. Stock“ ist gelöst und geschlossen.",
      en: "The ticket “Printer on the 2nd floor” has been resolved and closed.",
    }),
  }),
  message({
    id: "archive-1",
    categories: [say({ de: "Kunde Nordlicht", en: "Northlight client" })],
    folderId: "projects-id",
    conversationId: "conv-archive",
    subject: say({ de: "Abschlussbericht Projekt Nordlicht", en: "Final report on the Northlight project" }),
    ...from(ANNA),
    receivedAt: ago(24 * 40),
    preview: say({
      de: "Der Bericht ist fertig und liegt im Projektordner.",
      en: "The report is finished and in the project folder.",
    }),
  }),
];

/** Texte je Mail-ID; fehlt einer, zeigt die Demo die Vorschau als Text. */
export const DEMO_DETAILS: Record<string, MessageDetail> = {
  "plan-1": {
    toRecipients: [ALEX, BEN],
    ccRecipients: [CARLA],
    body: {
      contentType: "html",
      content: `${say({
        de: `<p>Hallo zusammen,</p>
<p>anbei der <a href="https://example.org/plan">Entwurf für das erste Quartal</a>.
Wann passt es euch für eine Abstimmung?</p>`,
        en: `<p>Hello everyone,</p>
<p>here’s the <a href="https://example.org/plan">draft for the first quarter</a>.
When would suit you to go through it?</p>`,
      })}
<p><img src="https://example.org/logo.png" alt="Logo" width="120"></p>
<p>${say({ de: "Viele Grüße", en: "Best wishes" })}<br>Anna</p>
<p><img src="cid:signatur@example.org" alt="${COMPANY}" width="180" height="40"></p>`,
    },
  },
  "plan-3": {
    toRecipients: [ANNA],
    ccRecipients: [ALEX],
    body: {
      contentType: "html",
      content: say({
        de: "<p>Dienstag passt mir auch, ich buche den Raum.</p><p>Ben</p>",
        en: "<p>Tuesday suits me too, I’ll book the room.</p><p>Ben</p>",
      }),
    },
  },
  invoice: {
    toRecipients: [ALEX],
    ccRecipients: [],
    body: {
      contentType: "text",
      content: say({
        de: "Hallo Alex,\n\nim Anhang die Rechnung für Dezember. Bitte bis zum 20. prüfen.\n\nBuchhaltung",
        en: "Hello Alex,\n\nattached is the invoice for December. Please check it by the 20th.\n\nBilling",
      }),
    },
  },
  // Mit eigenen Farben: Im dunklen Design passt Daylane sie an.
  newsletter: {
    toRecipients: [ALEX],
    ccRecipients: [],
    body: {
      contentType: "html",
      content: `<table width="100%" cellpadding="16" style="background-color: #f4efe6; color: #3b2f22">
<tr><td>
<h2 style="color: #8a4b12; margin-top: 0">${say({
  de: "Neuigkeiten aus dem Team",
  en: "News from the team",
})}</h2>
<p>${say({
        de: "Diese Woche: neue Kolleginnen, das Sommerfest und ein Rückblick.",
        en: "This week: new colleagues, the summer party and a look back.",
      })}</p>
<p style="background: #8a4b12; color: #ffffff; padding: 8px 12px; display: inline-block">${say({
  de: "Zum Rückblick",
  en: "Look back with us",
})}</p>
</td></tr>
</table>`,
    },
  },
};

const SIGNATURE = `<svg xmlns="http://www.w3.org/2000/svg" width="180" height="40" viewBox="0 0 180 40">
<circle cx="20" cy="20" r="14" fill="#2f6f8f"/><path d="M12 24 20 11l8 13z" fill="#fff"/>
<text x="42" y="25" font-family="sans-serif" font-size="14" fill="#2f6f8f">${COMPANY}</text>
</svg>`;

/** Bilder je Mail-ID, die der Text mit `cid:` einbindet. */
export const DEMO_INLINE_IMAGES: Record<string, InlineImage[]> = {
  "plan-1": [
    {
      contentId: "signatur@example.org",
      url: `data:image/svg+xml;base64,${btoa(SIGNATURE)}`,
    },
  ],
};

/** Anhänge je Mail-ID; eingebettete Bilder blendet die Liste aus. */
export const DEMO_ATTACHMENTS: Record<string, RemoteAttachment[]> = {
  "plan-1": [
    {
      id: "plan-1-a",
      name: say({ de: "Projektplan Q1.pdf", en: "Q1 project plan.pdf" }),
      contentType: "application/pdf",
      size: 245_760,
      isInline: false,
      kind: "file",
    },
    {
      id: "plan-1-logo",
      name: "logo.png",
      contentType: "image/png",
      size: 4_096,
      isInline: true,
      kind: "file",
    },
  ],
  invoice: [
    {
      id: "invoice-a",
      name: say({ de: "Rechnung-2026-12.pdf", en: "Invoice-2026-12.pdf" }),
      contentType: "application/pdf",
      size: 88_412,
      isInline: false,
      kind: "file",
    },
    {
      id: "invoice-b",
      name: say({ de: "Lieferschein (weitergeleitet)", en: "Delivery note (forwarded)" }),
      contentType: null,
      size: 12_300,
      isInline: false,
      kind: "item",
    },
  ],
};

/** Ein in einem anderen Programm angefangener Entwurf, wie ihn der Anbieter liefert. */
export interface RemoteDraft {
  to: { name: string | null; address: string | null }[];
  bodyHtml: string;
  attachments?: AttachmentItem[];
}

export const DEMO_REMOTE_DRAFTS: Record<string, RemoteDraft> = {
  "draft-outlook": {
    to: [JOERG],
    bodyHtml: say({
      de:
        "<p>Hallo Herr Krämer,</p><p>vielen Dank für das Angebot. Bevor wir bestellen, " +
        "hätte ich noch eine Frage zur Lieferzeit der Schreibtische.</p>",
      en:
        "<p>Hello Mr Cramer,</p><p>thank you for the quote. Before we order, " +
        "I have one more question about the delivery time of the desks.</p>",
    }),
  },
  "privat-entwurf": {
    to: [
      {
        name: say({ de: "Tomasz Lindner", en: "Thomas Lindley" }),
        address: say({ de: "t.lindner@schule.example", en: "t.lindley@school.example" }),
      },
    ],
    bodyHtml: say({
      de:
        "<p>Hallo Herr Lindner,</p><p>zum Elternabend bringe ich den ausgefüllten Bogen mit. " +
        "Vorab hängt er schon hier an.</p>",
      en:
        "<p>Hello Mr Lindley,</p><p>I’ll bring the completed form to the parents’ evening. " +
        "It’s attached here in advance.</p>",
    }),
    attachments: [
      {
        id: "privat-entwurf-a",
        name: say({ de: "Elternbogen.pdf", en: "Parents’ form.pdf" }),
        contentType: "application/pdf",
        size: 61_440,
        contentId: null,
      },
    ],
  },
};
