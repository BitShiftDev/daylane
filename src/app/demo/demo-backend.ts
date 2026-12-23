import { mockIPC } from "@tauri-apps/api/mocks";

import type { AuthStatus } from "../features/account/account-api";
import type { AutoReply } from "../features/auto-reply/auto-reply-api";
import type { ContactInput } from "../features/contacts/contacts-api";
import type { ArrivedState } from "../features/lane/arrived-api";
import type { PersonHistory } from "../features/lane/people-api";
import type { RuleDefinition, RuleToLoad } from "../features/rules/rules-api";
import type { Settings } from "../features/settings/settings-api";
import type {
  CalendarSyncSummary,
  EditScope,
  EventInput,
  EventResponse,
} from "../features/calendar/calendar-api";
import {
  readAttachmentPayload,
  type AttachmentItem,
  type ConversationSummary,
  type DraftDetail,
  type DraftInput,
  type DraftItem,
  type FolderSummary,
  type InlineImage,
  type MailAction,
  type MessageDetail,
  type MessageSummary,
  type OutboxItem,
  type OutgoingMail,
  type RemoteAttachment,
  type SavedFile,
  type SyncSummary,
} from "../features/mail/mail-api";
import { OUTBOX_CHANGED_EVENT } from "../features/mail/outbox-store";
import { MAIL_SYNCED_EVENT } from "../features/mail/mail-store";
import type { CommandError } from "../shared/command-error";
import { namedAccount, needsAccount } from "./account-commands";
import {
  DEMO_ACCOUNT,
  DEMO_ATTACHMENTS,
  DEMO_DETAILS,
  DEMO_FOLDERS,
  DEMO_INLINE_IMAGES,
  DEMO_MESSAGES,
  DEMO_REMOTE_DRAFTS,
} from "./demo-data";
import { DemoAutoReply } from "./demo-auto-reply";
import { DEMO_CALENDARS } from "./demo-calendar";
import { DemoCalendarBackend } from "./demo-calendar-backend";
import { DemoContacts } from "./demo-contacts";
import { emitForAccount } from "./demo-events";
import { DemoFolders, discardedFolders } from "./demo-folders";
import { DemoMailActions } from "./demo-mail-actions";
import { exportRules, readRules } from "./demo-rule-file";
import { DemoRuleHabits } from "./demo-rule-habits";
import { DemoRules, coversSender } from "./demo-rules";
import { DemoSettings } from "./demo-settings";
import { demoPeople, demoSuggestions } from "./demo-suggestions";

/** So lange „sendet“ die Demo eine Mail, sobald sie an der Reihe ist. */
const SEND_DELAY_MS = 2500;
/** Länger wartet `setTimeout` nicht; so weit im Voraus Geplantes bleibt in der Demo liegen. */
const MAX_TIMEOUT_MS = 2 ** 31 - 1;
/** So lange „sucht“ die Demo beim Anbieter. */
const SERVER_SEARCH_DELAY_MS = 600;

/** Ein lokaler Entwurf der Demo. */
interface DemoDraft {
  input: DraftInput & { id: string };
  updatedAt: string;
  remoteDraftId: string | null;
  attachments: AttachmentItem[];
  /** Bilder im Text; auch die, die gerade nicht darin stehen. */
  images: InlineImage[];
}

/** Eine Mail in der Outbox mit dem Entwurf, zu dem sie wieder werden kann. */
interface DemoOutgoing {
  item: OutboxItem;
  draft: DemoDraft;
}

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
  private readonly setAside: boolean;
  private readonly messages = [...DEMO_MESSAGES];
  private readonly outbox: DemoOutgoing[] = [];
  private readonly drafts = new Map<string, DemoDraft>();
  private nextId = 1;
  private readonly arrived: ArrivedState = {
    since: new Date(Date.now() - 7 * 86_400_000).toISOString(),
    doneFolderId: null,
    senders: [],
  };
  private readonly folderChanges = new DemoFolders(this.messages);
  private readonly calendar: DemoCalendarBackend;
  private readonly actions: DemoMailActions;
  private readonly contacts: DemoContacts;
  private readonly rules: DemoRules;
  private readonly habits = new DemoRuleHabits();
  private readonly settings: DemoSettings;
  private readonly autoReply: DemoAutoReply;

  private constructor(variant: string | null) {
    this.setAside = variant === "alte-datenbank";
    this.signedIn =
      variant !== "abgemeldet" && variant !== "ohne-client-id" && !this.setAside;
    this.configured = variant !== "ohne-client-id";
    this.offline = variant === "offline";
    this.calendar = new DemoCalendarBackend(this.offline, variant === "voller-tag");
    this.actions = new DemoMailActions(this.messages, this.offline);
    this.contacts = new DemoContacts(this.offline);
    this.rules = new DemoRules({
      messages: this.messages,
      detail: (id) => this.detail(id) as MessageDetail,
      isPlanned: (id) => this.actions.isPlanned(id),
      apply: (id, action) => {
        const { folderId } = this.messages.find((m) => m.id === id)!;
        void this.actions.apply(folderId, [id], false, action);
      },
      categorize: (id, add, remove) => this.actions.categorize(id, add, remove),
    });
    this.settings = new DemoSettings(this.configured);
    this.autoReply = new DemoAutoReply(this.offline);
  }

  static install(variant: string | null): DemoBackend {
    const backend = new DemoBackend(variant);
    mockIPC((cmd, args) => backend.handle(cmd, (args ?? {}) as Record<string, unknown>), {
      shouldMockEvents: true,
    });
    return backend;
  }

  private handle(cmd: string, args: Record<string, unknown>): unknown {
    if (needsAccount(cmd) && !(this.signedIn && namedAccount(args) === DEMO_ACCOUNT.id)) {
      const error: CommandError = { kind: "signedOut", message: "Nicht angemeldet" };
      return Promise.reject(error);
    }
    switch (cmd) {
      case "auth_status":
        return this.authStatus();
      case "sign_in":
        this.signedIn = true;
        return DEMO_ACCOUNT;
      case "cancel_sign_in":
        this.autoReply.cancel();
        return null;
      case "auto_reply":
        return this.autoReply.load();
      case "save_auto_reply":
        return this.autoReply.save(args["reply"] as AutoReply);
      case "allow_auto_reply":
        return this.autoReply.allow();
      case "sign_out":
        this.signedIn = false;
        return null;
      case "sync_mail":
        return this.online<SyncSummary>({ foldersChanged: 0, messagesChanged: 0 });
      case "sync_folder":
        return this.online(0);
      case "mail_folders":
        return this.folders();
      case "create_mail_folder":
        return this.changeFolders(() =>
          this.folderChanges.create(args["parentId"] as string | null, args["name"] as string),
        );
      case "rename_mail_folder":
        return this.changeFolders(() =>
          this.folderChanges.rename(args["folderId"] as string, args["name"] as string),
        );
      case "trash_mail_folder":
        return this.changeFolders(() => this.folderChanges.trash(args["folderId"] as string));
      case "restore_mail_folder":
        return this.changeFolders(() =>
          this.folderChanges.restore(
            args["folderId"] as string,
            args["parentId"] as string | null,
            args["name"] as string,
          ),
        );
      case "delete_mail_folder":
        return this.changeFolders(() => this.folderChanges.delete(args["folderId"] as string));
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
        return this.outbox.map(({ item }) => item);
      case "retry_outbox_item":
        return this.retry(args["id"] as string);
      case "recall_outbox_item":
        return this.recall(args["id"] as string);
      case "discard_outbox_item":
        this.removeFromOutbox(args["id"] as string);
        this.discardDraft(args["id"] as string);
        return null;
      case "save_draft":
        return this.saveDraft(args["draft"] as DraftInput);
      case "drafts":
        return this.draftItems();
      case "open_draft":
        return this.draftDetail(args["id"] as string);
      case "adopt_draft":
        return this.adoptDraft(args["messageId"] as string);
      case "add_attachment":
        return this.addAttachment(args as unknown as Uint8Array);
      case "remove_attachment":
        return this.removeAttachment(args["outboxId"] as string, args["attachmentId"] as string);
      case "message_attachments":
        return this.online(
          (DEMO_ATTACHMENTS[args["messageId"] as string] ?? []).filter((a) => !a.isInline),
        );
      case "message_inline_images":
        return this.online(DEMO_INLINE_IMAGES[args["messageId"] as string] ?? []);
      case "draft_inline_images":
        return this.drafts.get(args["id"] as string)?.images ?? [];
      case "save_attachment":
        return this.saveAttachment(args["attachment"] as RemoteAttachment);
      case "print_mail":
        return printInBrowser(args["html"] as string);
      case "save_mail_pdf":
        return savePage(args["html"] as string, args["name"] as string);
      case "open_saved_file":
        console.info("Daylane-Demo: Öffnen", args["path"]);
        return null;
      case "search_messages":
        return this.search(args["query"] as string, args["includeServer"] as boolean);
      case "sync_calendar":
        return this.online<CalendarSyncSummary>({ calendarsChanged: 0, eventsChanged: 0 });
      case "calendars":
        return DEMO_CALENDARS;
      case "calendar_events":
        return this.calendar.calendarEvents(args["start"] as string, args["end"] as string);
      case "event_detail":
        return this.calendar.eventDetail(args["eventId"] as string);
      case "attendee_times":
        return this.online(
          this.calendar.attendeeTimes(
            args["addresses"] as string[],
            args["start"] as string,
            args["end"] as string,
          ),
        );
      case "create_event":
        return this.calendar.createEvent(args["event"] as EventInput);
      case "update_event":
        return this.calendar.updateEvent(
          args["eventId"] as string,
          args["scope"] as EditScope,
          args["event"] as EventInput,
        );
      case "delete_event":
        return this.calendar.deleteEvent(args["eventId"] as string, args["scope"] as EditScope);
      case "respond_to_event":
        return this.calendar.respondToEvent(
          args["eventId"] as string,
          args["scope"] as EditScope,
          args["response"] as EventResponse,
        );
      case "calendar_changes":
        return this.calendar.calendarChanges();
      case "retry_calendar_change":
        return this.calendar.retry(args["id"] as string);
      case "discard_calendar_change":
        return this.calendar.discard(args["id"] as string);
      case "apply_mail_action":
        return this.applyByHand(
          args["folderId"] as string,
          args["messageIds"] as string[],
          args["wholeConversations"] as boolean,
          args["action"] as MailAction,
        );
      case "mail_changes":
        return this.actions.list();
      case "retry_mail_change":
        return this.actions.retry(args["id"] as string);
      case "discard_mail_change":
        return this.actions.discard(args["id"] as string);
      case "person_history":
        return this.personHistory(args["addresses"] as string[]);
      case "arrived_state":
        return this.arrived;
      case "set_sender_group":
        this.arrived.senders = [
          ...this.arrived.senders.filter((s) => s.address !== args["address"]),
          { address: args["address"] as string, isPerson: args["isPerson"] as boolean },
        ];
        return null;
      case "set_done_folder":
        this.arrived.doneFolderId = args["folderId"] as string;
        return null;
      case "mail_plans":
        return this.actions.plans();
      case "plan_mail":
        return this.actions.plan(args["messageId"] as string, args["start"] as string);
      case "unplan_mail":
        return this.actions.unplan(args["messageId"] as string);
      case "mail_rules":
        return this.rules.list();
      case "save_mail_rule":
        return this.rules.save(
          args["id"] as string | null,
          args["name"] as string,
          args["definition"] as RuleDefinition,
        );
      case "delete_mail_rule":
        return this.rules.delete(args["id"] as string);
      case "enable_mail_rule":
        return this.rules.enable(args["id"] as string, args["enabled"] as boolean);
      case "order_mail_rules":
        return this.rules.order(args["ids"] as string[]);
      case "preview_mail_rule":
        return this.rules.preview(
          args["id"] as string | null,
          args["definition"] as RuleDefinition,
          this.inFolder("inbox-id"),
        );
      case "used_categories":
        return this.rules.usedCategories();
      case "rule_suggestion":
        return this.habits.suggestion(coversSender, this.rules.list());
      case "decline_rule_suggestion":
        return this.habits.decline(args["address"] as string);
      case "sender_folder":
        return this.senderFolder(args["address"] as string);
      case "export_mail_rules":
        return exportRules(this.rules.list());
      case "read_mail_rules":
        return readRules(args["content"] as string, this.rules.list());
      case "import_mail_rules":
        return this.rules.import(args["rules"] as RuleToLoad[]);
      case "load_rule_texts":
        return this.rules.loadTexts(args["ruleId"] as string | null, args["folderId"] as string);
      case "rule_history":
        return this.rules.history(args["ruleId"] as string | null, args["limit"] as number);
      case "rule_run_entries":
        return this.rules.runEntries(args["runId"] as string);
      case "message_rule_entry":
        return this.rules.messageEntry(args["messageId"] as string);
      case "undo_rule_entry":
        return this.rules.undoEntry(args["id"] as number);
      case "preview_rule_run":
        return this.rules.previewRun(
          args["ruleId"] as string | null,
          args["folderId"] as string,
        );
      case "start_rule_run":
        return this.rules.startRun(args["ruleId"] as string | null, args["folderId"] as string);
      case "undo_rule_run":
        return this.rules.undoRun(args["runId"] as string);
      case "rule_job":
        return this.rules.job();
      case "cancel_rule_job":
        return this.rules.cancelJob();
      case "sync_contacts":
        return this.contacts.sync();
      case "contact_folders":
        return this.contacts.folders();
      case "contacts":
        return this.contacts.contacts(
          args["folderId"] as string | null,
          args["query"] as string | null,
        );
      case "contact_detail":
        return this.contacts.detail(args["contactId"] as string);
      case "create_contact":
        return this.contacts.create(args["contact"] as ContactInput);
      case "update_contact":
        return this.contacts.update(args["contactId"] as string, args["contact"] as ContactInput);
      case "delete_contact":
        return this.contacts.delete(args["contactId"] as string);
      case "contact_changes":
        return this.contacts.list();
      case "retry_contact_change":
        return this.contacts.retry(args["id"] as string);
      case "discard_contact_change":
        return this.contacts.discard(args["id"] as string);
      case "suggest_recipients":
        return demoSuggestions(
          args["query"] as string,
          (args["limit"] as number | undefined) ?? 8,
          DEMO_ACCOUNT.email,
          this.messages,
          DEMO_DETAILS,
          this.outbox.flatMap(({ draft: { input } }) => [...input.to, ...input.cc, ...input.bcc]),
        );
      case "suggest_people":
        return this.online(
          demoPeople(args["query"] as string, (args["limit"] as number | undefined) ?? 8),
        );
      case "settings":
        return this.settings.state();
      case "update_settings":
        if (!(args["settings"] as Settings).mail.suggestRules) {
          this.habits.clear();
        }
        return this.settings.update(args["settings"] as Settings);
      case "quit":
        // Im Browser gibt es nichts zu beenden.
        return null;
      default:
        throw new Error(`Demo kennt das Kommando ${cmd} nicht`);
    }
  }

  private authStatus(): AuthStatus {
    return {
      accounts: this.signedIn ? [DEMO_ACCOUNT] : [],
      configured: this.configured,
      problem: this.configured ? null : "Keine Client-ID eingetragen (Demo)",
      configPath: "~/.config/io.github.BitShiftDev.daylane/config.json",
      setAside: this.setAside
        ? "~/.local/share/io.github.BitShiftDev.daylane/daylane-alt-20261223-091500.sqlite"
        : null,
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

  /** Ordner ändern sich nur mit Verbindung. */
  private changeFolders<T>(change: () => T): T | Promise<never> {
    return this.offline ? this.online(null as never) : change();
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
    const { sendDelaySecs } = this.settings.state().settings.mail;
    const now = new Date();
    const id = this.saveDraft(mail);
    const draft = this.drafts.get(id)!;
    this.discardDraft(id);
    const item: OutboxItem = {
      id,
      kind: mail.kind,
      subject: mail.subject,
      to: mail.to,
      status: "queued",
      attempts: 0,
      lastError: null,
      createdAt: now.toISOString(),
      nextAttemptAt: mail.sendAt ?? new Date(now.getTime() + sendDelaySecs * 1000).toISOString(),
      remoteDraftId: null,
    };
    this.outbox.push({ item, draft: { ...draft, remoteDraftId: null } });
    this.scheduleSend(item);
    return { ...item };
  }

  /** Eine Mail, die noch wartet, ist danach wieder ein Entwurf. */
  private recall(id: string): DraftDetail | Promise<never> {
    const waiting = this.outbox.find(({ item }) => item.id === id);
    if (!waiting || waiting.item.attempts > 0 || Date.parse(waiting.item.nextAttemptAt) <= Date.now()) {
      return Promise.reject<never>({
        kind: "invalid",
        message: "Die Mail ist schon unterwegs und lässt sich nicht mehr zurückholen.",
      } satisfies CommandError);
    }
    this.removeFromOutbox(id);
    this.drafts.set(id, waiting.draft);
    return this.draftDetail(id);
  }

  private saveDraft(input: DraftInput): string {
    const id = input.id && this.drafts.has(input.id) ? input.id : `demo-draft-${this.nextId++}`;
    const previous = this.drafts.get(id);
    this.drafts.set(id, {
      input: { ...input, id },
      updatedAt: new Date().toISOString(),
      remoteDraftId: previous?.remoteDraftId ?? null,
      attachments: previous?.attachments ?? [],
      images: previous?.images ?? [],
    });
    return id;
  }

  private draftItems(): DraftItem[] {
    return [...this.drafts.values()]
      .sort((a, b) => b.updatedAt.localeCompare(a.updatedAt))
      .map((d) => ({
        id: d.input.id,
        kind: d.input.kind,
        subject: d.input.subject,
        to: d.input.to,
        preview: plainText(d.input.bodyHtml).slice(0, 160),
        updatedAt: d.updatedAt,
        remoteDraftId: d.remoteDraftId,
        hasAttachments: hasFiles(d),
        lastError: null,
      }));
  }

  private draftDetail(id: string): DraftDetail | Promise<never> {
    const draft = this.drafts.get(id);
    if (!draft) {
      return Promise.reject<never>({
        kind: "notFound",
        message: "Den Entwurf gibt es nicht mehr.",
      } satisfies CommandError);
    }
    const { input } = draft;
    return {
      id,
      kind: input.kind,
      source: this.messages.find((m) => m.id === input.sourceMessageId) ?? null,
      sourceMessageId: input.sourceMessageId,
      subject: input.subject,
      to: input.to,
      cc: input.cc,
      bcc: input.bcc,
      bodyHtml: input.bodyHtml,
      attachments: draft.attachments,
      hasRemoteAttachments: false,
    };
  }

  /** Übernimmt den Entwurf „aus Outlook“ als lokalen Entwurf. */
  private adoptDraft(messageId: string): DraftDetail | Promise<never> {
    const existing = [...this.drafts.values()].find((d) => d.remoteDraftId === messageId);
    if (existing) {
      return this.draftDetail(existing.input.id);
    }
    const message = this.messages.find((m) => m.id === messageId);
    const remote = DEMO_REMOTE_DRAFTS[messageId];
    if (!message || !remote) {
      return Promise.reject<never>({
        kind: "notFound",
        message: "Den Entwurf gibt es nicht mehr.",
      } satisfies CommandError);
    }
    if (this.offline) {
      return this.online(null as never);
    }
    const id = `demo-draft-${this.nextId++}`;
    this.drafts.set(id, {
      input: {
        id,
        kind: "new",
        sourceMessageId: null,
        subject: message.subject ?? "",
        to: remote.to,
        cc: [],
        bcc: [],
        bodyHtml: remote.bodyHtml,
      },
      updatedAt: message.receivedAt ?? new Date().toISOString(),
      remoteDraftId: messageId,
      attachments: [],
      images: [],
    });
    return this.draftDetail(id);
  }

  private discardDraft(id: string): void {
    const draft = this.drafts.get(id);
    if (!draft) {
      return;
    }
    this.drafts.delete(id);
    if (draft.remoteDraftId) {
      const index = this.messages.findIndex((m) => m.id === draft.remoteDraftId);
      if (index >= 0) {
        this.messages.splice(index, 1);
      }
    }
  }

  private addAttachment(payload: Uint8Array): AttachmentItem | Promise<never> {
    const { outboxId, name, contentType, inline, content } = readAttachmentPayload(payload);
    const draft = this.drafts.get(outboxId);
    if (!draft) {
      return Promise.reject<never>({
        kind: "notFound",
        message: "Den Entwurf gibt es nicht mehr.",
      } satisfies CommandError);
    }
    const id = `demo-att-${this.nextId++}`;
    const contentId = inline ? `${id}@daylane` : null;
    const item: AttachmentItem = {
      id,
      name,
      contentType: contentType || "application/octet-stream",
      size: content.length,
      contentId,
    };
    draft.attachments.push(item);
    if (contentId) {
      const binary = Array.from(content, (byte) => String.fromCharCode(byte)).join("");
      draft.images.push({ contentId, url: `data:${contentType};base64,${btoa(binary)}` });
    }
    return item;
  }

  private removeAttachment(outboxId: string, attachmentId: string): null {
    const draft = this.drafts.get(outboxId);
    if (draft) {
      draft.attachments = draft.attachments.filter((a) => a.id !== attachmentId);
    }
    return null;
  }

  /** Von Hand Weggeräumtes zählt für die Vorschläge, was Regeln tun nicht. */
  private applyByHand(
    folderId: string,
    messageIds: string[],
    whole: boolean,
    action: MailAction,
  ): number | Promise<never> {
    const before = this.actions
      .affected(folderId, messageIds, whole, action)
      .map((m) => ({ ...m }));
    const changed = this.actions.apply(folderId, messageIds, whole, action);
    this.habits.remember(before, action);
    return changed;
  }

  private senderFolder(address: string): string | null {
    const discarded = discardedFolders();
    const own = new Set(
      DEMO_FOLDERS.filter((f) => f.role === null && !discarded.has(f.id)).map((f) => f.id),
    );
    return this.messages.find((m) => m.fromAddress === address && own.has(m.folderId))?.folderId ?? null;
  }

  /** Lädt eine kleine Textdatei herunter, damit „Speichern“ sichtbar etwas tut. */
  private saveAttachment(attachment: RemoteAttachment): SavedFile | Promise<never> {
    if (this.offline) {
      return this.online(null as never);
    }
    const name = attachment.kind === "item" ? `${attachment.name}.eml` : attachment.name;
    const blob = new Blob([`Daylane-Demo: Inhalt von ${attachment.name}\n`], {
      type: "text/plain",
    });
    const link = document.createElement("a");
    link.href = URL.createObjectURL(blob);
    link.download = `${name}.txt`;
    link.click();
    URL.revokeObjectURL(link.href);
    return { path: `~/Downloads/${name}`, name, canOpen: true };
  }

  /** Sucht in Betreff, Absender und Vorschau; „beim Anbieter“ etwas später. */
  /** Mails von, an und mit jemandem und die Termine dazu, wie `commands/people.rs`. */
  private personHistory(addresses: string[]): PersonHistory {
    const wanted = new Set(addresses.map((a) => a.toLowerCase()));
    const known = (address: string | null) => wanted.has(address?.toLowerCase() ?? "");
    const hidden = new Set([
      ...discardedFolders(),
      ...DEMO_FOLDERS.filter((f) => f.role === "drafts").map((f) => f.id),
    ]);
    return {
      messages: this.messages
        .filter((m) => {
          const { toRecipients, ccRecipients } = this.detail(m.id) as MessageDetail;
          const others = [...toRecipients, ...ccRecipients].map((r) => r.address);
          return !hidden.has(m.folderId) && [m.fromAddress, ...others].some(known);
        })
        .sort((a, b) => (b.receivedAt ?? "").localeCompare(a.receivedAt ?? "")),
      events: this.calendar.eventsWith(known),
    };
  }

  private search(query: string, includeServer: boolean): MessageSummary[] | Promise<MessageSummary[]> {
    const words = query.toLowerCase().split(/\s+/).filter(Boolean);
    const hits = this.messages
      .filter((m) => {
        const text = [m.subject, m.fromName, m.fromAddress, m.preview].join(" ").toLowerCase();
        return words.every((w) => text.includes(w));
      })
      .sort((a, b) => (b.receivedAt ?? "").localeCompare(a.receivedAt ?? ""));
    if (!includeServer) {
      return hits;
    }
    if (this.offline) {
      return this.online(hits);
    }
    return new Promise((resolve) => setTimeout(() => resolve(hits), SERVER_SEARCH_DELAY_MS));
  }

  private retry(id: string): null {
    const waiting = this.outbox.find(({ item }) => item.id === id);
    if (waiting) {
      const { item, draft } = waiting;
      item.status = "queued";
      // „Jetzt senden“ bei einer geplanten Mail ist noch kein Versuch.
      item.attempts += Date.parse(item.nextAttemptAt) > Date.now() ? 0 : 1;
      item.nextAttemptAt = new Date().toISOString();
      item.to = item.to.filter((r) => !isRejected(r.address));
      draft.input = { ...draft.input, to: item.to };
      this.scheduleSend(item);
    }
    return null;
  }

  /** Kurz nach ihrem Zeitpunkt gesendet oder abgelehnt, wie es der Rust-Kern meldet. */
  private scheduleSend(item: OutboxItem): void {
    const planned = item.nextAttemptAt;
    const wait = Math.max(Date.parse(planned) - Date.now(), 0) + SEND_DELAY_MS;
    if (wait > MAX_TIMEOUT_MS) {
      return;
    }
    setTimeout(() => {
      const waiting = this.outbox.find((o) => o.item === item);
      if (!waiting || item.nextAttemptAt !== planned) {
        return;
      }
      const { draft } = waiting;
      if (this.offline) {
        item.attempts += 1;
        item.lastError = "Netzwerkfehler: Demo im Offline-Modus";
      } else if ([...draft.input.to, ...draft.input.cc].some((r) => isRejected(r.address))) {
        item.status = "failed";
        item.attempts += 1;
        item.lastError = "Ungültiger Empfänger (Demo: Adresse enthält „abgelehnt“)";
      } else {
        this.removeFromOutbox(item.id);
        this.messages.push(sentCopy(draft));
        emitForAccount(MAIL_SYNCED_EVENT, { foldersChanged: 0, messagesChanged: 1 });
      }
      emitForAccount(OUTBOX_CHANGED_EVENT);
    }, wait);
  }

  private removeFromOutbox(id: string): void {
    const index = this.outbox.findIndex(({ item }) => item.id === id);
    if (index >= 0) {
      this.outbox.splice(index, 1);
    }
  }
}

/** Anhänge, die nicht nur Bilder im Text sind. */
function hasFiles(draft: DemoDraft): boolean {
  return draft.attachments.some((a) => a.contentId === null);
}

function isRejected(address: string | null): boolean {
  return address?.includes("abgelehnt") ?? false;
}

function plainText(html: string): string {
  return html.replace(/<[^>]*>/g, " ").replace(/\s+/g, " ").trim();
}

/** Kopie in „Gesendete Elemente“, bei Antworten in derselben Konversation. */
function sentCopy(draft: DemoDraft): MessageSummary {
  const { input: mail } = draft;
  const { id } = mail;
  const source = DEMO_MESSAGES.find((m) => m.id === mail.sourceMessageId);
  const text = plainText(mail.bodyHtml);
  DEMO_DETAILS[id] = {
    toRecipients: mail.to,
    ccRecipients: mail.cc,
    body: { contentType: "html", content: mail.bodyHtml || "<p></p>" },
  };
  DEMO_INLINE_IMAGES[id] = draft.images;
  return {
    id,
    folderId: "sent-id",
    conversationId: mail.kind === "forward" ? null : (source?.conversationId ?? null),
    subject: mail.subject,
    fromName: DEMO_ACCOUNT.displayName,
    fromAddress: DEMO_ACCOUNT.email,
    receivedAt: new Date().toISOString(),
    isRead: true,
    hasAttachments: hasFiles(draft),
    isFlagged: false,
    preview: text,
    categories: [],
    fromPerson: true,
  };
}

/** Druckdialog des Browsers für `html`, wie `print.rs` ohne Skripte. */
function printInBrowser(html: string): Promise<boolean> {
  const frame = document.createElement("iframe");
  frame.setAttribute("sandbox", "allow-same-origin allow-modals");
  frame.style.cssText = "position: fixed; right: 100%; width: 210mm; height: 297mm;";
  frame.srcdoc = html;
  return new Promise((resolve) => {
    frame.addEventListener("load", () => {
      frame.contentWindow?.print();
      frame.remove();
      resolve(true);
    });
    document.body.append(frame);
  });
}

/** Ein PDF kann die Demo nicht erzeugen; sie lädt dieselbe Seite als HTML herunter. */
function savePage(html: string, name: string): SavedFile {
  const file = name.replace(/[/\\:*?"<>|]/g, "_");
  const link = document.createElement("a");
  link.href = URL.createObjectURL(new Blob([html], { type: "text/html" }));
  link.download = `${file}.html`;
  link.click();
  URL.revokeObjectURL(link.href);
  return { path: `~/Downloads/${file}.pdf`, name: `${file}.pdf`, canOpen: true };
}
