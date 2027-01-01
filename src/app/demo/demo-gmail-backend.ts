import type { FolderSummary, MessageSummary, SyncSummary } from "../features/mail/mail-api";
import { MAIL_SYNCED_EVENT } from "../features/mail/mail-store";
import type { CommandError } from "../shared/command-error";
import { DemoAccountBackend, matches } from "./demo-account-backend";
import { emitForAccount } from "./demo-events";
import {
  GMAIL_ATTACHMENTS,
  GMAIL_DETAILS,
  GMAIL_FOLDERS,
  GMAIL_INLINE_IMAGES,
  GMAIL_LABELS,
  GMAIL_MESSAGES,
  READ_AT_GMAIL,
} from "./demo-gmail-data";
import { say } from "./demo-text";

/** So lange dauert der erste Abruf und das erste Öffnen eines Ordners. */
const FIRST_SYNC_MS = 1500;
/** So viel später kommt jeder Abschnitt älterer Mails. */
const SECTION_MS = 6000;
/** Mails je Abschnitt; beim Kern sind es mehr. */
const FIRST_SECTION = 4;
const SECTION = 2;
/** So lange nach dem ersten Abruf liest jemand „bei Gmail“ eine Mail. */
const READ_ELSEWHERE_MS = 8000;

/** Mails und Ordner lassen sich nur ansehen; siehe `AccountState::require_mail_changes`. */
const CHANGES = new Set([
  "apply_mail_action",
  "plan_mail",
  "unplan_mail",
  "create_mail_folder",
  "rename_mail_folder",
  "trash_mail_folder",
  "restore_mail_folder",
  "delete_mail_folder",
]);

/** Was der Kern bei Gmail noch nicht kann (`ProviderError::Unsupported`). */
const UNSUPPORTED = new Set(["adopt_draft", "queue_mail"]);

/**
 * Ein Gmail-Postfach im Demo-Modus, wie `src-tauri/src/google`: Der erste Abruf bringt
 * Ordner und die neuesten Mails, ältere kommen in Abschnitten nach. Einen Ordner neben
 * Posteingang und Gesendeten füllt erst das Öffnen; die Suche „beim Anbieter“ findet
 * auch, was noch fehlt. Eine Mail wird nach einer Weile
 * „bei Gmail“ gelesen.
 */
export class DemoGmailBackend extends DemoAccountBackend {
  /** Was noch nicht abgeglichen ist, die neuesten zuerst. */
  private waiting = [...GMAIL_MESSAGES];

  override handle(cmd: string, args: Record<string, unknown>): unknown {
    if (CHANGES.has(cmd)) {
      return refuse("invalid", {
        de: "Daylane kann die Mails dieses Kontos bisher nur anzeigen.",
        en: "Daylane can only display this account’s messages so far.",
      });
    }
    if (UNSUPPORTED.has(cmd)) {
      return refuse("other", {
        de: "Das bietet der Anbieter für dieses Konto nicht an",
        en: "The provider doesn’t offer this for this account",
      });
    }
    switch (cmd) {
      case "sync_mail":
        return this.data.folders.length > 0 ? super.handle(cmd, args) : this.firstSync();
      case "sync_folder":
        return this.openFolder(args["folderId"] as string);
      case "search_messages":
        return args["includeServer"]
          ? this.searchEverywhere(cmd, args)
          : super.handle(cmd, args);
      case "mail_labels":
        // Sie kommen mit den Ordnern.
        return this.data.folders.length > 0 ? GMAIL_LABELS : [];
      case "message_detail":
        return GMAIL_DETAILS[args["messageId"] as string] ?? super.handle(cmd, args);
      case "message_attachments":
        return GMAIL_ATTACHMENTS[args["messageId"] as string] ?? [];
      case "message_inline_images":
        return GMAIL_INLINE_IMAGES[args["messageId"] as string] ?? [];
      case "mail_folders":
        return (super.handle(cmd, args) as FolderSummary[]).map((f) => this.withWaiting(f));
      default:
        return super.handle(cmd, args);
    }
  }

  private async firstSync(): Promise<SyncSummary> {
    await pause(FIRST_SYNC_MS);
    if (this.data.folders.length > 0) {
      return { foldersChanged: 0, messagesChanged: 0 };
    }
    this.data.folders.push(...GMAIL_FOLDERS.map((f) => ({ ...f })));
    const messagesChanged = this.take("INBOX", FIRST_SECTION) + this.take("SENT", 1);
    void this.loadOlder();
    void this.readElsewhere();
    return { foldersChanged: GMAIL_FOLDERS.length, messagesChanged };
  }

  private async loadOlder(): Promise<void> {
    while (this.data.folders.some((f) => f.olderMissing)) {
      await pause(SECTION_MS);
      const messagesChanged = this.take("INBOX", SECTION) + this.take("SENT", 1);
      emitForAccount(this.data.account.id, MAIL_SYNCED_EVENT, { foldersChanged: 0, messagesChanged });
    }
  }

  private async readElsewhere(): Promise<void> {
    await pause(READ_ELSEWHERE_MS);
    const mail = this.data.messages.find((m) => m.id === READ_AT_GMAIL);
    if (mail) {
      mail.isRead = true;
      emitForAccount(this.data.account.id, MAIL_SYNCED_EVENT, {
        foldersChanged: 0,
        messagesChanged: 1,
      });
    }
  }

  private async openFolder(folderId: string): Promise<number> {
    if (folderId === "INBOX" || folderId === "SENT" || !this.waitingIn(folderId).length) {
      return 0;
    }
    await pause(FIRST_SYNC_MS);
    return this.take(folderId, Infinity);
  }

  /** Was Gmail findet und hier noch fehlt, kommt mit der Antwort dazu. */
  private async searchEverywhere(cmd: string, args: Record<string, unknown>): Promise<unknown> {
    await super.handle(cmd, args);
    this.receive(this.waiting.filter(matches(args["query"] as string)));
    return super.handle(cmd, { ...args, includeServer: false });
  }

  private receive(mails: readonly MessageSummary[]): void {
    this.waiting = this.waiting.filter((m) => !mails.includes(m));
    this.data.messages.push(...mails.map((m) => ({ ...m })));
  }

  /** Gleicht die nächsten `count` Mails eines Ordners ab und gibt ihre Zahl zurück. */
  private take(folderId: string, count: number): number {
    const next = this.waitingIn(folderId).slice(0, count);
    this.receive(next);
    const folder = this.data.folders.find((f) => f.id === folderId);
    if (folder) {
      folder.olderMissing = this.waitingIn(folderId).length > 0;
    }
    return next.length;
  }

  private waitingIn(folderId: string): MessageSummary[] {
    return this.waiting.filter((m) => m.folderId === folderId);
  }

  /** Die Zahlen nennt Gmail selbst, auch für Mails, die noch fehlen. */
  private withWaiting(folder: FolderSummary): FolderSummary {
    const waiting = this.waitingIn(folder.id);
    return {
      ...folder,
      totalCount: folder.totalCount + waiting.length,
      unreadCount: folder.unreadCount + waiting.filter((m) => !m.isRead).length,
    };
  }
}

function pause(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

function refuse(kind: CommandError["kind"], message: { de: string; en: string }): Promise<never> {
  return Promise.reject<never>({ kind, message: say(message) } satisfies CommandError);
}
