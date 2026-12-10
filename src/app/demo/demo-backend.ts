import { emit } from "@tauri-apps/api/event";
import { mockIPC } from "@tauri-apps/api/mocks";

import type { AuthStatus } from "../features/account/account-api";
import type {
  ConversationSummary,
  FolderSummary,
  MessageDetail,
  MessageSummary,
  OutboxItem,
  OutgoingMail,
  SyncSummary,
} from "../features/mail/mail-api";
import { OUTBOX_CHANGED_EVENT } from "../features/mail/outbox-store";
import { MAIL_SYNCED_EVENT } from "../features/mail/mail-store";
import type { CommandError } from "../shared/command-error";
import { DEMO_ACCOUNT, DEMO_DETAILS, DEMO_FOLDERS, DEMO_MESSAGES } from "./demo-data";

/** So lange „sendet“ die Demo eine Mail aus der Outbox. */
const SEND_DELAY_MS = 2500;

/**
 * Nachgebauter Rust-Kern für den Demo-Modus: hält Ordner, Mails und Outbox im
 * Speicher und beantwortet die Tauri-Kommandos wie `src-tauri/src/commands`.
 * Gesendete Mails landen nach kurzer Zeit in „Gesendete Elemente“; eine Mail an
 * eine Adresse mit „abgelehnt“ lehnt die Demo ab wie Graph mit 400.
 */
export class DemoBackend {
  private signedIn: boolean;
  private readonly offline: boolean;
  private readonly configured: boolean;
  private readonly messages = [...DEMO_MESSAGES];
  private readonly outbox: (OutboxItem & { mail: OutgoingMail })[] = [];
  private nextId = 1;

  private constructor(variant: string | null) {
    this.signedIn = variant !== "abgemeldet" && variant !== "ohne-client-id";
    this.configured = variant !== "ohne-client-id";
    this.offline = variant === "offline";
  }

  static install(variant: string | null): DemoBackend {
    const backend = new DemoBackend(variant);
    mockIPC((cmd, args) => backend.handle(cmd, (args ?? {}) as Record<string, unknown>), {
      shouldMockEvents: true,
    });
    return backend;
  }

  private handle(cmd: string, args: Record<string, unknown>): unknown {
    switch (cmd) {
      case "auth_status":
        return this.authStatus();
      case "sign_in":
        this.signedIn = true;
        return DEMO_ACCOUNT;
      case "cancel_sign_in":
        return null;
      case "sign_out":
        this.signedIn = false;
        return null;
      case "sync_mail":
        return this.online<SyncSummary>({ foldersChanged: 0, messagesChanged: 0 });
      case "sync_folder":
        return this.online(0);
      case "mail_folders":
        return this.folders();
      case "folder_messages":
        return this.inFolder(args["folderId"] as string);
      case "folder_conversations":
        return this.conversations(args["folderId"] as string);
      case "conversation_messages":
        return this.conversation(args["messageId"] as string);
      case "message_detail":
        return this.detail(args["messageId"] as string);
      case "open_link":
        window.open(args["url"] as string, "_blank", "noopener");
        return null;
      case "queue_mail":
        return this.queue(args["mail"] as OutgoingMail);
      case "outbox_items":
        return this.outbox.map(({ mail: _mail, ...item }) => item);
      case "retry_outbox_item":
        return this.retry(args["id"] as string);
      case "discard_outbox_item":
        this.removeFromOutbox(args["id"] as string);
        return null;
      default:
        throw new Error(`Demo kennt das Kommando ${cmd} nicht`);
    }
  }

  private authStatus(): AuthStatus {
    return {
      account: this.signedIn ? DEMO_ACCOUNT : null,
      configured: this.configured,
      problem: this.configured ? null : "Keine Client-ID eingetragen (Demo)",
      configPath: "~/.config/io.github.BitShiftDev.daylane/config.json",
    };
  }

  private online<T>(value: T): T | Promise<never> {
    return this.offline
      ? Promise.reject<never>({
          kind: "network",
          message: "Demo im Offline-Modus",
        } satisfies CommandError)
      : value;
  }

  private folders(): FolderSummary[] {
    return DEMO_FOLDERS.map((f) => {
      const inFolder = this.inFolder(f.id);
      return {
        ...f,
        totalCount: inFolder.length,
        unreadCount: inFolder.filter((m) => !m.isRead).length,
      };
    });
  }

  private inFolder(folderId: string): MessageSummary[] {
    return this.messages
      .filter((m) => m.folderId === folderId)
      .sort((a, b) => (b.receivedAt ?? "").localeCompare(a.receivedAt ?? ""));
  }

  private conversations(folderId: string): ConversationSummary[] {
    const seen = new Set<string>();
    const result: ConversationSummary[] = [];
    for (const latest of this.inFolder(folderId)) {
      const key = latest.conversationId ?? latest.id;
      if (seen.has(key)) {
        continue;
      }
      seen.add(key);
      const all = this.conversation(latest.id);
      result.push({
        latest,
        messageCount: all.length,
        unreadCount: all.filter((m) => !m.isRead).length,
        hasAttachments: all.some((m) => m.hasAttachments),
        isFlagged: all.some((m) => m.isFlagged),
      });
    }
    return result;
  }

  private conversation(messageId: string): MessageSummary[] {
    const message = this.messages.find((m) => m.id === messageId);
    if (!message) {
      return [];
    }
    return this.messages
      .filter((m) =>
        message.conversationId ? m.conversationId === message.conversationId : m.id === messageId,
      )
      .sort((a, b) => (a.receivedAt ?? "").localeCompare(b.receivedAt ?? ""));
  }

  private detail(messageId: string): MessageDetail | Promise<never> {
    const detail = DEMO_DETAILS[messageId];
    if (detail) {
      return detail;
    }
    const message = this.messages.find((m) => m.id === messageId);
    if (!message) {
      return Promise.reject<never>({
        kind: "notFound",
        message: "Die Mail gibt es nicht mehr.",
      } satisfies CommandError);
    }
    return {
      toRecipients: [{ name: DEMO_ACCOUNT.displayName, address: DEMO_ACCOUNT.email }],
      ccRecipients: [],
      body: { contentType: "text", content: message.preview ?? "" },
    };
  }

  private queue(mail: OutgoingMail): OutboxItem | Promise<never> {
    const recipients = [...mail.to, ...mail.cc, ...mail.bcc];
    if (recipients.length === 0) {
      return Promise.reject<never>({
        kind: "invalid",
        message: "Die Mail braucht mindestens einen Empfänger.",
      } satisfies CommandError);
    }
    const now = new Date().toISOString();
    const item = {
      id: `demo-out-${this.nextId++}`,
      kind: mail.kind,
      subject: mail.subject,
      to: mail.to,
      status: "queued" as const,
      attempts: 0,
      lastError: null,
      createdAt: now,
      nextAttemptAt: now,
      mail,
    };
    this.outbox.push(item);
    this.scheduleSend(item.id);
    const { mail: _mail, ...summary } = item;
    return summary;
  }

  private retry(id: string): null {
    const item = this.outbox.find((i) => i.id === id);
    if (item) {
      item.status = "queued";
      item.attempts += 1;
      item.mail = { ...item.mail, to: item.mail.to.filter((r) => !isRejected(r.address)) };
      item.to = item.mail.to;
      this.scheduleSend(id);
    }
    return null;
  }

  /** Nach kurzer Zeit gesendet oder abgelehnt, wie es der Rust-Kern meldet. */
  private scheduleSend(id: string): void {
    setTimeout(() => {
      const item = this.outbox.find((i) => i.id === id);
      if (!item) {
        return;
      }
      if (this.offline) {
        item.attempts += 1;
        item.lastError = "Netzwerkfehler: Demo im Offline-Modus";
      } else if ([...item.mail.to, ...item.mail.cc].some((r) => isRejected(r.address))) {
        item.status = "failed";
        item.attempts += 1;
        item.lastError = "Ungültiger Empfänger (Demo: Adresse enthält „abgelehnt“)";
      } else {
        this.removeFromOutbox(id);
        this.messages.push(sentCopy(item.mail, item.id));
        void emit(MAIL_SYNCED_EVENT, { foldersChanged: 0, messagesChanged: 1 });
      }
      void emit(OUTBOX_CHANGED_EVENT, null);
    }, SEND_DELAY_MS);
  }

  private removeFromOutbox(id: string): void {
    const index = this.outbox.findIndex((i) => i.id === id);
    if (index >= 0) {
      this.outbox.splice(index, 1);
    }
  }
}

function isRejected(address: string | null): boolean {
  return address?.includes("abgelehnt") ?? false;
}

/** Kopie in „Gesendete Elemente“, bei Antworten in derselben Konversation. */
function sentCopy(mail: OutgoingMail, id: string): MessageSummary {
  const source = DEMO_MESSAGES.find((m) => m.id === mail.sourceMessageId);
  const text = mail.bodyHtml.replace(/<[^>]*>/g, " ").replace(/\s+/g, " ").trim();
  DEMO_DETAILS[id] = {
    toRecipients: mail.to,
    ccRecipients: mail.cc,
    body: { contentType: "html", content: mail.bodyHtml || "<p></p>" },
  };
  return {
    id,
    folderId: "sent-id",
    conversationId: mail.kind === "forward" ? null : (source?.conversationId ?? null),
    subject: mail.subject,
    fromName: DEMO_ACCOUNT.displayName,
    fromAddress: DEMO_ACCOUNT.email,
    receivedAt: new Date().toISOString(),
    isRead: true,
    hasAttachments: false,
    isFlagged: false,
    preview: text,
  };
}
