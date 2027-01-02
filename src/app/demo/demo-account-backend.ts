import { groupBy } from "../features/account/owned";
import type { ChangeArea, PendingChange } from "../features/areas/pending-changes-api";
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
import type { DemoAccount } from "./demo-accounts";
import {
  DEMO_ATTACHMENTS,
  DEMO_DETAILS,
  DEMO_INLINE_IMAGES,
  DEMO_REMOTE_DRAFTS,
  type RemoteDraft,
} from "./demo-data";
import { DemoAutoReply } from "./demo-auto-reply";
import { DemoCalendarBackend } from "./demo-calendar-backend";
import { DemoContacts } from "./demo-contacts";
import { emitForAccount } from "./demo-events";
import { DemoFolders } from "./demo-folders";
import { DemoList, DemoMailActions } from "./demo-mail-actions";
import { exportRules, readRules } from "./demo-rule-file";
import { DemoRuleHabits } from "./demo-rule-habits";
import { DemoRules, coversSender } from "./demo-rules";
import { demoPeople, demoSuggestions } from "./demo-suggestions";
import { isOverLimit, isRejected, isUnclear, say } from "./demo-text";

/** So lange „sendet“ die Demo eine Mail, sobald sie an der Reihe ist. */
const SEND_DELAY_MS = 2500;
/** Länger wartet `setTimeout` nicht; so weit im Voraus Geplantes bleibt in der Demo liegen. */
const MAX_TIMEOUT_MS = 2 ** 31 - 1;
/** So lange „sucht“ die Demo beim Anbieter. */
const SERVER_SEARCH_DELAY_MS = 600;

/** So lange wartet eine Mail, wenn das Konto sein Sendelimit erreicht hat. */
const LIMIT_MS = 2 * 3_600_000;

let draftCount = 0;

/** Eindeutig über alle Konten, wie beim Kern: Ein Entwurf kann umziehen und behält seine ID. */
function newDraftId(): string {
  return `demo-draft-${++draftCount}`;
}

/** Ein lokaler Entwurf der Demo. */
export interface DemoDraft {
  input: DraftInput & { id: string };
  updatedAt: string;
  remoteDraftId: string | null;
  attachments: AttachmentItem[];
  /** Bilder im Text; auch die, die gerade nicht darin stehen. */
  images: InlineImage[];
}

/** Eigene Änderungen eines Bereichs, die auf den „Anbieter“ warten. */
interface DemoChanges {
  list(): PendingChange[];
  retry(id: string): unknown;
  discard(id: string): unknown;
}

/** Eine Mail in der Outbox mit dem Entwurf, zu dem sie wieder werden kann. */
interface DemoOutgoing {
  item: OutboxItem;
  draft: DemoDraft;
  /** Der nächste Versuch lässt offen, ob die Mail hinausging. */
  unclear: boolean;
  /** Der nächste Versuch trifft auf das Sendelimit des Kontos. */
  limited: boolean;
}

/**
 * Ein Konto im Demo-Modus: hält Ordner, Mails und Outbox im Speicher und
 * beantwortet die Tauri-Kommandos dazu wie `src-tauri/src/commands`.
 * Gesendete Mails landen nach kurzer Zeit in „Gesendete Elemente“; eine Mail an
 * eine Adresse mit „abgelehnt“ lehnt die Demo ab wie Graph mit 400.
 */
export class DemoAccountBackend {
  private readonly messages: MessageSummary[];
  /** Womit das Konto am Sendelimit ablehnt; `null`, wo die Demo keines hat. */
  protected readonly sendLimit: string | null = null;
  private readonly outbox: DemoOutgoing[] = [];
  private readonly drafts = new Map<string, DemoDraft>();
  private nextId = 1;
  private readonly arrived: ArrivedState = {
    since: new Date(Date.now() - 7 * 86_400_000).toISOString(),
    doneFolderId: null,
    senders: [],
  };
  private readonly folderChanges: DemoFolders;
  private readonly calendar: DemoCalendarBackend;
  private readonly actions: DemoMailActions;
  private readonly contacts: DemoContacts;
  private readonly changes: Record<ChangeArea, DemoChanges>;
  private readonly rules: DemoRules;
  private readonly habits: DemoRuleHabits;
  private readonly autoReply: DemoAutoReply;

  /** `settings` liest die Einstellungen zur Mail, wie sie gerade gelten. */
  constructor(
    protected readonly data: DemoAccount,
    private readonly offline: boolean,
    private readonly settings: () => Settings["mail"],
  ) {
    const { id: accountId } = data.account;
    data.messages.forEach((m, i) => (data.messages[i] = { ...m, accountId }));
    this.messages = data.messages;
    this.folderChanges = new DemoFolders(data.folders, data.messages);
    this.calendar = new DemoCalendarBackend(data, offline);
    this.actions = new DemoMailActions(
      data,
      offline,
      (m, destination) => this.placeOf(m, destination),
      (ids) => this.nameLabels(ids),
    );
    this.contacts = new DemoContacts(data, offline);
    this.changes = { mail: this.actions, calendar: this.calendar, contacts: this.contacts };
    this.habits = new DemoRuleHabits(data);
    this.rules = new DemoRules(data, {
      messages: this.messages,
      detail: (id) => this.detail(id) as MessageDetail,
      isPlanned: (id) => this.actions.isPlanned(id),
      apply: (id, action) => {
        const { folderId } = this.messages.find((m) => m.id === id)!;
        void this.actions.apply({ folderId, labelId: null }, [id], false, action);
      },
      categorize: (id, add, remove) => this.actions.categorize(id, add, remove),
    });
    this.autoReply = new DemoAutoReply(offline);
  }

  /** Wo eine Mail liegt, die jemand nach `destination` verschiebt. */
  protected placeOf(_message: MessageSummary, destination: string): string {
    return destination;
  }

  /** Namen eigener Labels; nur Gmail hat welche. */
  protected nameLabels(_ids: readonly string[]): string[] {
    return [];
  }

  /** Ob es eigene Termine gibt, die beim Abmelden verloren gingen. */
  hasEvents(): boolean {
    return this.calendar.hasEvents();
  }

  cancelAllow(): void {
    this.autoReply.cancel();
  }

  handle(cmd: string, args: Record<string, unknown>): unknown {
    switch (cmd) {
      case "auto_reply":
        return this.autoReply.load();
      case "save_auto_reply":
        return this.autoReply.save(args["reply"] as AutoReply);
      case "allow_auto_reply":
        return this.autoReply.allow();
      case "sync_mail":
        return this.online<SyncSummary>({ foldersChanged: 0, messagesChanged: 0 });
      case "sync_folder":
        return this.online(0);
      case "mail_folders":
        return this.folders();
      case "mail_labels":
        return [];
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
        return this.conversations(this.inFolder(args["folderId"] as string));
      case "conversation_messages":
        return this.conversation(args["messageId"] as string);
      case "message_detail":
        return this.detail(args["messageId"] as string);
      case "queue_mail":
        return this.queue(args["mail"] as OutgoingMail);
      case "outbox_items":
        return this.outbox.map(({ item }) => item);
      case "retry_outbox_item":
        return this.retry(args["id"] as string);
      case "confirm_outbox_item":
        return this.confirm(args["id"] as string);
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
      case "search_messages":
        return this.search(args["query"] as string, args["includeServer"] as boolean);
      case "sync_calendar":
        return this.online<CalendarSyncSummary>({ calendarsChanged: 0, eventsChanged: 0 });
      case "calendars":
        return this.data.calendars;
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
      case "apply_mail_action":
        return this.applyByHand(
          {
            folderId: args["folderId"] as string,
            labelId: (args["labelId"] as string | null | undefined) ?? null,
          },
          args["messageIds"] as string[],
          args["wholeConversations"] as boolean,
          args["action"] as MailAction,
        );
      case "pending_changes":
        return this.changes[args["area"] as ChangeArea].list();
      case "retry_pending_change":
        return this.withChange(args["id"] as string).retry(args["id"] as string);
      case "discard_pending_change":
        return this.withChange(args["id"] as string).discard(args["id"] as string);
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
          this.inFolder(this.folderId("inbox")),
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
        return exportRules(this.rules.list(), this.data.folders);
      case "read_mail_rules":
        return readRules(args["content"] as string, this.rules.list(), this.data.folders);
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
      case "suggest_recipients":
        return demoSuggestions(
          args["query"] as string,
          (args["limit"] as number | undefined) ?? 8,
          this.data,
          DEMO_DETAILS,
          this.outbox.flatMap(({ draft: { input } }) => [...input.to, ...input.cc, ...input.bcc]),
        );
      case "suggest_people":
        return this.online(
          demoPeople(args["query"] as string, (args["limit"] as number | undefined) ?? 8),
        );
      default:
        throw new Error(`Demo kennt das Kommando ${cmd} nicht`);
    }
  }

  /** Der Bereich, in dem die Änderung `id` wartet. */
  private withChange(id: string): DemoChanges {
    const found = Object.values(this.changes).find((c) => c.list().some((change) => change.id === id));
    if (!found) {
      throw { kind: "notFound", message: say({
        de: "Die Änderung wartet nicht mehr.",
        en: "The change is no longer pending.",
      }) } satisfies CommandError;
    }
    return found;
  }

  private online<T>(value: T): T | Promise<never> {
    return this.offline
      ? Promise.reject<never>({
          kind: "network",
          message: say({ de: "Demo im Offline-Modus", en: "Demo in offline mode" }),
        } satisfies CommandError)
      : value;
  }

  private folders(): FolderSummary[] {
    return this.data.folders.map((f) => {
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

  /** Neueste Mails des Posteingangs, für „Alle Konten“. */
  inboxMessages(): MessageSummary[] {
    return this.inFolder(this.folderId("inbox"));
  }

  inboxConversations(): ConversationSummary[] {
    return this.conversations(this.inboxMessages());
  }

  private inFolder(folderId: string): MessageSummary[] {
    return this.newestFirst((m) => m.folderId === folderId);
  }

  protected newestFirst(belongs: (message: MessageSummary) => boolean): MessageSummary[] {
    return this.messages
      .filter(belongs)
      .sort((a, b) => (b.receivedAt ?? "").localeCompare(a.receivedAt ?? ""));
  }

  /** Die Konversationen zu `listed`, in deren Reihenfolge. */
  protected conversations(listed: readonly MessageSummary[]): ConversationSummary[] {
    return groupBy(listed, (m) => m.conversationId ?? m.id).map((mails) => {
      const [latest] = mails;
      const all = this.conversation(latest.id);
      return {
        latest,
        messageCount: all.length,
        unreadCount: all.filter((m) => !m.isRead).length,
        hasAttachments: all.some((m) => m.hasAttachments),
        isFlagged: all.some((m) => m.isFlagged),
        labels: [...new Set(all.flatMap((m) => m.labels))],
        folderIds: [...new Set(mails.map((m) => m.folderId))],
      };
    });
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
        message: say({ de: "Die Mail gibt es nicht mehr.", en: "This message no longer exists." }),
      } satisfies CommandError);
    }
    return {
      toRecipients: [{ name: this.data.account.displayName, address: this.data.account.email }],
      ccRecipients: [],
      body: { contentType: "text", content: message.preview ?? "" },
    };
  }

  private queue(mail: OutgoingMail): OutboxItem | Promise<never> {
    const recipients = [...mail.to, ...mail.cc, ...mail.bcc];
    if (recipients.length === 0) {
      return Promise.reject<never>({
        kind: "invalid",
        message: say({
          de: "Die Mail braucht mindestens einen Empfänger.",
          en: "The message needs at least one recipient.",
        }),
      } satisfies CommandError);
    }
    const { sendDelaySecs } = this.settings();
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
      accepted: false,
      attempts: 0,
      lastError: null,
      atSendLimit: false,
      createdAt: now.toISOString(),
      nextAttemptAt: mail.sendAt ?? new Date(now.getTime() + sendDelaySecs * 1000).toISOString(),
      remoteDraftId: null,
    };
    const unclear = recipients.some((r) => isUnclear(r.address));
    const limited = this.sendLimit !== null && recipients.some((r) => isOverLimit(r.address));
    this.outbox.push({ item, draft: { ...draft, remoteDraftId: null }, unclear, limited });
    this.scheduleSend(item);
    return { ...item };
  }

  /** Eine Mail, die noch wartet, ist danach wieder ein Entwurf. */
  private recall(id: string): DraftDetail | Promise<never> {
    const waiting = this.outbox.find(({ item }) => item.id === id);
    if (!waiting || waiting.item.attempts > 0 || Date.parse(waiting.item.nextAttemptAt) <= Date.now()) {
      return Promise.reject<never>({
        kind: "invalid",
        message: say({
          de: "Die Mail ist schon unterwegs und lässt sich nicht mehr zurückholen.",
          en: "The message is already on its way and can’t be brought back.",
        }),
      } satisfies CommandError);
    }
    this.removeFromOutbox(id);
    this.drafts.set(id, waiting.draft);
    return this.draftDetail(id);
  }

  private saveDraft(input: DraftInput): string {
    const id = input.id && this.drafts.has(input.id) ? input.id : newDraftId();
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
        message: say({ de: "Den Entwurf gibt es nicht mehr.", en: "This draft no longer exists." }),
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

  /** Übernimmt einen Entwurf aus einem anderen Programm als lokalen Entwurf. */
  private adoptDraft(messageId: string): DraftDetail | Promise<never> {
    const existing = [...this.drafts.values()].find((d) => d.remoteDraftId === messageId);
    if (existing) {
      return this.draftDetail(existing.input.id);
    }
    const message = this.messages.find((m) => m.id === messageId);
    const remote = this.remoteDraft(messageId);
    if (!message || !remote) {
      return Promise.reject<never>({
        kind: "notFound",
        message: say({ de: "Den Entwurf gibt es nicht mehr.", en: "This draft no longer exists." }),
      } satisfies CommandError);
    }
    if (this.offline) {
      return this.online(null as never);
    }
    const id = newDraftId();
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
      attachments: [...(remote.attachments ?? [])],
      images: [],
    });
    return this.draftDetail(id);
  }

  /** Was der Anbieter zu einem Entwurf aus einem anderen Programm liefert. */
  protected remoteDraft(messageId: string): RemoteDraft | undefined {
    return DEMO_REMOTE_DRAFTS[messageId];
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
        message: say({ de: "Den Entwurf gibt es nicht mehr.", en: "This draft no longer exists." }),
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
    list: DemoList,
    messageIds: string[],
    whole: boolean,
    action: MailAction,
  ): number | Promise<never> {
    const before = this.actions
      .affected(list, messageIds, whole, action)
      .map((m) => ({ ...m }));
    const changed = this.actions.apply(list, messageIds, whole, action);
    this.habits.remember(before, action);
    return changed;
  }

  private senderFolder(address: string): string | null {
    const discarded = this.folderChanges.discarded();
    const own = new Set(
      this.data.folders.filter((f) => f.role === null && !discarded.has(f.id)).map((f) => f.id),
    );
    return this.messages.find((m) => m.fromAddress === address && own.has(m.folderId))?.folderId ?? null;
  }

  /** Lädt eine kleine Textdatei herunter, damit „Speichern“ sichtbar etwas tut. */
  private saveAttachment(attachment: RemoteAttachment): SavedFile | Promise<never> {
    if (this.offline) {
      return this.online(null as never);
    }
    const name = attachment.kind === "item" ? `${attachment.name}.eml` : attachment.name;
    const blob = new Blob([`${say({
      de: "Daylane-Demo: Inhalt von",
      en: "Daylane demo: contents of",
    })} ${attachment.name}\n`], {
      type: "text/plain",
    });
    const link = document.createElement("a");
    link.href = URL.createObjectURL(blob);
    link.download = `${name}.txt`;
    link.click();
    URL.revokeObjectURL(link.href);
    return { path: `~/Downloads/${name}`, name, canOpen: true };
  }

  /** Mails von, an und mit jemandem und die Termine dazu, wie `commands/people.rs`. */
  private personHistory(addresses: string[]): PersonHistory {
    const wanted = new Set(addresses.map((a) => a.toLowerCase()));
    const known = (address: string | null) => wanted.has(address?.toLowerCase() ?? "");
    const hidden = new Set([
      ...this.folderChanges.discarded(),
      ...this.data.folders.filter((f) => f.role === "drafts").map((f) => f.id),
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

  /** Sucht in Betreff, Absender und Vorschau; „beim Anbieter“ etwas später. */
  private search(query: string, includeServer: boolean): MessageSummary[] | Promise<MessageSummary[]> {
    const hits = this.messages
      .filter(matches(query))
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
      item.atSendLimit = false;
      // „Jetzt senden“ bei einer geplanten Mail ist noch kein Versuch.
      item.attempts += Date.parse(item.nextAttemptAt) > Date.now() ? 0 : 1;
      item.nextAttemptAt = new Date().toISOString();
      item.to = item.to.filter((r) => !isRejected(r.address));
      draft.input = { ...draft.input, to: item.to };
      this.scheduleSend(item);
    }
    return null;
  }

  private confirm(id: string): null {
    const item = this.outbox.find((o) => o.item.id === id)?.item;
    if (item) {
      item.status = "queued";
      item.accepted = true;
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
        item.lastError = say({
          de: "Netzwerkfehler: Demo im Offline-Modus",
          en: "Network error: Demo in offline mode",
        });
      } else if ([...draft.input.to, ...draft.input.cc].some((r) => isRejected(r.address))) {
        item.status = "failed";
        item.attempts += 1;
        item.lastError = say({
          de: "Ungültiger Empfänger (Demo: Adresse enthält „abgelehnt“)",
          en: "Invalid recipient (demo: the address contains “rejected”)",
        });
      } else if (waiting.limited) {
        // Auch das nur beim ersten Mal.
        waiting.limited = false;
        item.attempts += 1;
        item.atSendLimit = true;
        item.lastError = this.sendLimit;
        item.nextAttemptAt = new Date(Date.now() + LIMIT_MS).toISOString();
        this.scheduleSend(item);
      } else if (waiting.unclear) {
        // Nur beim ersten Mal; „Erneut senden“ gelingt.
        waiting.unclear = false;
        item.status = "unclear";
        item.attempts += 1;
      } else {
        this.removeFromOutbox(item.id);
        this.messages.push(this.sentCopy(draft));
        emitForAccount(this.data.account.id, MAIL_SYNCED_EVENT, { foldersChanged: 0, messagesChanged: 1 });
      }
      emitForAccount(this.data.account.id, OUTBOX_CHANGED_EVENT);
    }, wait);
  }

  private removeFromOutbox(id: string): void {
    const index = this.outbox.findIndex(({ item }) => item.id === id);
    if (index >= 0) {
      this.outbox.splice(index, 1);
    }
  }

  /** Gibt einen Entwurf samt Anhängen für ein anderes Konto her. */
  giveDraft(id: string): DemoDraft | null {
    const draft = this.drafts.get(id);
    this.discardDraft(id);
    return draft ? { ...draft, remoteDraftId: null } : null;
  }

  takeDraft(draft: DemoDraft): void {
    this.drafts.set(draft.input.id, draft);
  }

  /** Vorschläge für Regeln sind abgeschaltet; dann zählt auch das Bisherige nicht mehr. */
  forgetHabits(): void {
    this.habits.clear();
  }

  /** Leer, solange das Konto noch keine Ordner hat. */
  private folderId(role: FolderSummary["role"]): string {
    return this.data.folders.find((f) => f.role === role)?.id ?? "";
  }

  /** Kopie in „Gesendete Elemente“, bei Antworten in derselben Konversation. */
  private sentCopy(draft: DemoDraft): MessageSummary {
    const { input: mail } = draft;
    const { id } = mail;
    const source = this.messages.find((m) => m.id === mail.sourceMessageId);
    const text = plainText(mail.bodyHtml);
    DEMO_DETAILS[id] = {
      toRecipients: mail.to,
      ccRecipients: mail.cc,
      body: { contentType: "html", content: mail.bodyHtml || "<p></p>" },
    };
    DEMO_INLINE_IMAGES[id] = draft.images;
    return {
      accountId: this.data.account.id,
      id,
      folderId: this.folderId("sentitems"),
      conversationId: mail.kind === "forward" ? null : (source?.conversationId ?? null),
      subject: mail.subject,
      fromName: this.data.account.displayName,
      fromAddress: this.data.account.email,
      receivedAt: new Date().toISOString(),
      isRead: true,
      hasAttachments: hasFiles(draft),
      isFlagged: false,
      preview: text,
      categories: [],
      labels: [],
      fromPerson: true,
    };
  }
}

/** Anhänge, die nicht nur Bilder im Text sind. */
function hasFiles(draft: DemoDraft): boolean {
  return draft.attachments.some((a) => a.contentId === null);
}

function plainText(html: string): string {
  return html.replace(/<[^>]*>/g, " ").replace(/\s+/g, " ").trim();
}

/** Ob jedes Wort der Suche in Betreff, Absender oder Vorschau einer Mail steht. */
export function matches(query: string): (mail: MessageSummary) => boolean {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  return (m) => {
    const text = [m.subject, m.fromName, m.fromAddress, m.preview].join(" ").toLowerCase();
    return words.every((w) => text.includes(w));
  };
}
