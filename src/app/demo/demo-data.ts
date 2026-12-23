import type { Account } from "../features/account/account-api";
import type {
  FolderSummary,
  InlineImage,
  MessageDetail,
  MessageSummary,
  RemoteAttachment,
} from "../features/mail/mail-api";
import { looksLikePerson } from "./sender-kind";

/** Erfundene Beispieldaten für den Demo-Modus; Adressen unter example.org. */

/** Das Konto der Arbeit; Mails und Termine der Demo gehören ihm, wenn nichts anderes dabeisteht. */
export const WORK_ACCOUNT: Account = {
  id: "demo-user",
  email: "alex.neumann@example.org",
  displayName: "Alex Neumann",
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
  return { id, parentId, name, role, unreadCount: 0, totalCount: 0 };
}

export const DEMO_FOLDERS: FolderSummary[] = [
  folder("inbox-id", "Posteingang", "inbox"),
  folder("drafts-id", "Entwürfe", "drafts"),
  folder("sent-id", "Gesendete Elemente", "sentitems"),
  folder("archive-id", "Archiv", "archive"),
  folder("projects-id", "Projekte", null, "archive-id"),
  folder("news-id", "Newsletter", null),
  folder("junk-id", "Junk-E-Mail", "junkemail"),
  folder("deleted-id", "Gelöschte Elemente", "deleteditems"),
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
    fromPerson: looksLikePerson(overrides.fromAddress ?? null),
    ...overrides,
  };
}

export const DEMO_MESSAGES: MessageSummary[] = [
  message({
    id: "plan-1",
    conversationId: "conv-plan",
    subject: "Abstimmung Projektplan Q1",
    fromName: "Anna Berger",
    fromAddress: "anna.berger@example.org",
    receivedAt: ago(30),
    preview: "Hallo zusammen, anbei der Entwurf für das erste Quartal. Wann passt es euch?",
    hasAttachments: true,
  }),
  message({
    id: "plan-2",
    folderId: "sent-id",
    conversationId: "conv-plan",
    subject: "AW: Abstimmung Projektplan Q1",
    fromName: "Alex Neumann",
    fromAddress: "alex.neumann@example.org",
    receivedAt: ago(28),
    preview: "Dienstag Vormittag geht bei mir.",
  }),
  message({
    id: "plan-3",
    conversationId: "conv-plan",
    subject: "AW: AW: Abstimmung Projektplan Q1",
    fromName: "Ben Hoff",
    fromAddress: "ben.hoff@example.org",
    receivedAt: ago(2),
    isRead: false,
    preview: "Dienstag passt mir auch, ich buche den Raum.",
  }),
  message({
    id: "invoice",
    categories: ["Rechnung", "Dringend"],
    conversationId: "conv-invoice",
    subject: "Rechnung Dezember",
    fromName: "Buchhaltung",
    fromAddress: "buchhaltung@example.org",
    receivedAt: ago(5),
    isRead: false,
    isFlagged: true,
    hasAttachments: true,
    preview: "Im Anhang die Rechnung für Dezember. Bitte bis zum 20. prüfen.",
  }),
  message({
    id: "lunch",
    conversationId: "conv-lunch",
    subject: "Mittagessen morgen?",
    fromName: "Carla Weiß",
    fromAddress: "carla.weiss@example.org",
    receivedAt: ago(7),
    preview: "Wollen wir morgen zusammen essen gehen? Die Kantine hat Linsensuppe.",
  }),
  message({
    id: "contract",
    categories: ["Kunde Nordlicht"],
    conversationId: "conv-contract",
    subject: "Freigabe für den Nordlicht-Vertrag",
    fromName: "Jana Köhler",
    fromAddress: "jana.koehler@example.org",
    receivedAt: ago(3),
    isRead: false,
    preview:
      "Der Vertrag ist von der Rechtsabteilung zurück, zwei Stellen sind geändert. Schaust du vor dem Kundentermin kurz drüber?",
  }),
  message({
    id: "tickets",
    conversationId: "conv-tickets",
    subject: "3 Tickets warten auf Rückmeldung",
    fromName: "Ticketsystem",
    fromAddress: "noreply@example.org",
    receivedAt: ago(9),
    preview: "Dir sind drei offene Tickets zugewiesen, das älteste seit vier Tagen.",
  }),
  message({
    id: "old-offer",
    conversationId: "conv-offer",
    subject: "Angebot Teamausflug",
    fromName: "Carla Weiß",
    fromAddress: "carla.weiss@example.org",
    receivedAt: ago(24 * 9),
    preview: "Hier das Angebot vom Seminarhaus. Älter als „Angekommen“ zurückreicht.",
  }),
  message({
    id: "newsletter",
    folderId: "news-id",
    conversationId: "conv-news",
    subject: "Neuigkeiten aus dem Team",
    fromName: "Team-Newsletter",
    fromAddress: "newsletter@example.org",
    receivedAt: ago(50),
    isRead: false,
    preview: "Diese Woche: neue Kolleginnen, das Sommerfest und ein Rückblick.",
  }),
  message({
    id: "draft-outlook",
    folderId: "drafts-id",
    conversationId: "conv-moebel",
    subject: "Angebot Büromöbel",
    fromName: "Alex Neumann",
    fromAddress: "alex.neumann@example.org",
    receivedAt: ago(20),
    preview: "Hallo Herr Krämer, vielen Dank für das Angebot. Bevor wir bestellen,",
  }),
  // Von der Beispielregel sortiert, siehe demo-rules.ts.
  message({
    id: "tickets-sorted",
    folderId: "projects-id",
    conversationId: "conv-tickets-sorted",
    subject: "Ticket 482 wurde gelöst",
    fromName: "Ticketsystem",
    fromAddress: "noreply@example.org",
    receivedAt: ago(4),
    preview: "Das Ticket „Drucker im 2. Stock“ ist gelöst und geschlossen.",
  }),
  message({
    id: "archive-1",
    categories: ["Kunde Nordlicht"],
    folderId: "projects-id",
    conversationId: "conv-archive",
    subject: "Abschlussbericht Projekt Nordlicht",
    fromName: "Anna Berger",
    fromAddress: "anna.berger@example.org",
    receivedAt: ago(24 * 40),
    preview: "Der Bericht ist fertig und liegt im Projektordner.",
  }),
];

const ALEX = { name: "Alex Neumann", address: "alex.neumann@example.org" };
const BEN = { name: "Ben Hoff", address: "ben.hoff@example.org" };

/** Texte je Mail-ID; fehlt einer, zeigt die Demo die Vorschau als Text. */
export const DEMO_DETAILS: Record<string, MessageDetail> = {
  "plan-1": {
    toRecipients: [ALEX, BEN],
    ccRecipients: [{ name: "Carla Weiß", address: "carla.weiss@example.org" }],
    body: {
      contentType: "html",
      content: `<p>Hallo zusammen,</p>
<p>anbei der <a href="https://example.org/plan">Entwurf für das erste Quartal</a>.
Wann passt es euch für eine Abstimmung?</p>
<p><img src="https://example.org/logo.png" alt="Logo" width="120"></p>
<p>Viele Grüße<br>Anna</p>
<p><img src="cid:signatur@example.org" alt="Nordlicht Planung" width="180" height="40"></p>`,
    },
  },
  "plan-3": {
    toRecipients: [{ name: "Anna Berger", address: "anna.berger@example.org" }],
    ccRecipients: [ALEX],
    body: {
      contentType: "html",
      content: "<p>Dienstag passt mir auch, ich buche den Raum.</p><p>Ben</p>",
    },
  },
  invoice: {
    toRecipients: [ALEX],
    ccRecipients: [],
    body: {
      contentType: "text",
      content:
        "Hallo Alex,\n\nim Anhang die Rechnung für Dezember. Bitte bis zum 20. prüfen.\n\nBuchhaltung",
    },
  },
  // Mit eigenen Farben: bleibt auch im dunklen Design hell.
  newsletter: {
    toRecipients: [ALEX],
    ccRecipients: [],
    body: {
      contentType: "html",
      content: `<table width="100%" cellpadding="16" style="background-color: #f4efe6; color: #3b2f22">
<tr><td>
<h2 style="color: #8a4b12; margin-top: 0">Neuigkeiten aus dem Team</h2>
<p>Diese Woche: neue Kolleginnen, das Sommerfest und ein Rückblick.</p>
<p style="background: #8a4b12; color: #ffffff; padding: 8px 12px; display: inline-block">Zum Rückblick</p>
</td></tr>
</table>`,
    },
  },
};

const SIGNATURE = `<svg xmlns="http://www.w3.org/2000/svg" width="180" height="40" viewBox="0 0 180 40">
<circle cx="20" cy="20" r="14" fill="#2f6f8f"/><path d="M12 24 20 11l8 13z" fill="#fff"/>
<text x="42" y="25" font-family="sans-serif" font-size="14" fill="#2f6f8f">Nordlicht Planung</text>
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
      name: "Projektplan Q1.pdf",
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
      name: "Rechnung-2026-12.pdf",
      contentType: "application/pdf",
      size: 88_412,
      isInline: false,
      kind: "file",
    },
    {
      id: "invoice-b",
      name: "Lieferschein (weitergeleitet)",
      contentType: null,
      size: 12_300,
      isInline: false,
      kind: "item",
    },
  ],
};

/** Ein in Outlook angefangener Entwurf, wie ihn der Anbieter liefert. */
export const DEMO_REMOTE_DRAFTS: Record<
  string,
  { to: { name: string | null; address: string | null }[]; bodyHtml: string }
> = {
  "draft-outlook": {
    to: [{ name: "Jörg Krämer", address: "joerg.kraemer@example.org" }],
    bodyHtml:
      "<p>Hallo Herr Krämer,</p><p>vielen Dank für das Angebot. Bevor wir bestellen, " +
      "hätte ich noch eine Frage zur Lieferzeit der Schreibtische.</p>",
  },
};
