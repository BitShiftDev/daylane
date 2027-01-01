import type { ChangeAction, PendingChange } from "../features/areas/pending-changes-api";
import type {
  FolderSummary,
  MailAction,
  MessageSummary,
} from "../features/mail/mail-api";
import type { MailPlan } from "../features/lane/plan-api";
import { MAIL_CHANGES_EVENT } from "../features/mail/mail-store";
import type { CommandError } from "../shared/command-error";
import type { DemoAccount } from "./demo-accounts";
import { emitForAccount } from "./demo-events";
import { say } from "./demo-text";

/** So lange braucht die Demo, bis der „Anbieter“ eine Änderung annimmt. */
const APPLY_DELAY_MS = 1200;
/** In diesen Ordner lässt die Demo nichts verschieben, wie Graph ohne Berechtigung. */
export const DEMO_REJECTING_FOLDER = "news-id";

/** Woher eine Aktion kommt: aus einem Ordner oder der Ansicht eines Labels. */
export interface DemoList {
  folderId: string;
  labelId: string | null;
}

/** Eine wartende Änderung samt dem Stand der Mail davor, für „Verwerfen“. */
interface DemoChange extends PendingChange {
  before: MessageSummary;
  destination: string | null;
}

/**
 * Mail-Aktionen im Demo-Modus, angelehnt an `src-tauri/src/sync/mail_ops.rs`:
 * Sie wirken sofort, stehen kurz als wartende Änderung da und sind nach
 * `APPLY_DELAY_MS` „beim Anbieter“. Offline warten sie; Verschieben nach
 * „Newsletter“ lehnt die Demo ab.
 */
export class DemoMailActions {
  private readonly changes: DemoChange[] = [];
  /** Eingeplante Mails; `flagged`: Das Einplanen hat sie gekennzeichnet. */
  private readonly planned = new Map<string, { start: string; flagged: boolean }>();
  private nextId = 1;

  private readonly folders: FolderSummary[];
  /** Aktionen ändern die Liste an Ort und Stelle. */
  private readonly messages: MessageSummary[];

  constructor(
    private readonly data: DemoAccount,
    private readonly offline: boolean,
    /** Wo eine Mail liegt, die nach `destination` soll. */
    private readonly placeOf: (message: MessageSummary, destination: string) => string,
    private readonly nameLabels: (ids: readonly string[]) => string[],
  ) {
    ({ folders: this.folders, messages: this.messages } = data);
  }

  apply(
    list: DemoList,
    messageIds: string[],
    wholeConversations: boolean,
    action: MailAction,
  ): number | Promise<never> {
    const affected = this.affected(list, messageIds, wholeConversations, action);
    if (affected.length === 0 && messageIds.length > 0) {
      return reject("notFound", say({
        de: "Die Mail gibt es nicht mehr.",
        en: "This message no longer exists.",
      }));
    }
    const role = (r: FolderSummary["role"]) => this.folders.find((f) => f.role === r)?.id ?? null;
    let destination: string | null = null;
    if (action.action === "archive") {
      destination = role("archive");
    } else if (action.action === "delete") {
      destination = role("deleteditems");
    } else if (action.action === "move" || action.action === "label") {
      destination = action.folderId;
    }
    let changed = 0;
    for (const m of affected) {
      const { id } = m;
      // Ein Label bekommt die ganze Konversation, auch was nicht auf der Liste steht.
      const moves = this.isOn(list, m) || messageIds.includes(id) || action.action !== "label";
      if (destination && moves) {
        this.unplan(id);
      }
      const message = this.messages.find((m) => m.id === id)!;
      const place = destination && moves ? this.placeOf(message, destination) : null;
      if (this.applyOne(message, action, place)) {
        changed++;
      }
    }
    return changed;
  }

  /** Kategorien vergeben oder nehmen; nur Regeln tun das. */
  categorize(messageId: string, add: string[], remove: string[]): void {
    const message = this.messages.find((m) => m.id === messageId);
    if (message) {
      const kept = message.categories.filter((c) => !remove.includes(c) && !add.includes(c));
      this.record(message, { ...message, categories: [...kept, ...add] }, "categorize", null);
    }
  }

  /** Wie `db::mail_plans`: nur im Posteingang und nur, solange nichts Neueres kam. */
  plans(): MailPlan[] {
    const inbox = this.messages.filter((m) => this.isInInbox(m));
    return inbox.flatMap((m) => {
      const plan = this.planned.get(m.id);
      const superseded = inbox.some(
        (n) =>
          m.conversationId !== null &&
          n.conversationId === m.conversationId &&
          (n.receivedAt ?? "") > (m.receivedAt ?? ""),
      );
      return plan && !superseded ? [{ ...m, messageId: m.id, start: plan.start }] : [];
    });
  }

  plan(messageId: string, start: string): null | Promise<never> {
    const message = this.messages.find((m) => m.id === messageId && this.isInInbox(m));
    if (!message) {
      return reject("invalid", say({
        de: "Einplanen lassen sich nur Mails im Posteingang.",
        en: "Only messages in the inbox can be scheduled.",
      }));
    }
    const flagged = this.applyOne(message, { action: "flag" }, null);
    this.planned.set(messageId, {
      start,
      flagged: flagged || (this.planned.get(messageId)?.flagged ?? false),
    });
    return null;
  }

  unplan(messageId: string): null {
    const message = this.messages.find((m) => m.id === messageId);
    const plan = this.planned.get(messageId);
    this.planned.delete(messageId);
    if (message && plan?.flagged) {
      this.applyOne(message, { action: "unflag" }, null);
    }
    return null;
  }

  private isInInbox({ folderId }: MessageSummary): boolean {
    return this.folders.some((f) => f.id === folderId && f.role === "inbox");
  }

  isPlanned(messageId: string): boolean {
    return this.planned.has(messageId);
  }

  list(): PendingChange[] {
    return this.changes.map(({ before: _before, destination: _destination, ...change }) => change);
  }

  retry(id: string): null {
    const change = this.changes.find((c) => c.id === id);
    if (change) {
      change.status = "queued";
      this.schedule(change, true);
    }
    return null;
  }

  /** Verwirft eine Änderung; die Mail bekommt ihren Stand davor zurück. */
  discard(id: string): null {
    const index = this.changes.findIndex((c) => c.id === id);
    if (index === -1) {
      return null;
    }
    const [change] = this.changes.splice(index, 1);
    const at = this.messages.findIndex((m) => m.id === change.before.id);
    if (at === -1) {
      this.messages.push(change.before);
    } else {
      this.messages[at] = change.before;
    }
    return null;
  }

  /** Dieselbe Auswahl wie `mail_ops::affected_messages` im Rust-Kern. */
  affected(
    list: DemoList,
    ids: string[],
    whole: boolean,
    action: MailAction,
  ): MessageSummary[] {
    const removes = ["archive", "delete", "move"].includes(action.action);
    const expand = whole && action.action !== "markUnread" && action.action !== "flag";
    const found = new Map<string, MessageSummary>();
    for (const id of ids) {
      const message = this.messages.find((m) => m.id === id);
      if (!message) {
        continue;
      }
      const thread =
        expand && message.conversationId
          ? this.messages.filter((m) => m.conversationId === message.conversationId)
          : [message];
      for (const m of thread) {
        const listed =
          action.action !== "label" ||
          m.folderId === list.folderId ||
          this.takesLabels(m.folderId);
        if (listed && (!removes || this.isOn(list, m) || m.id === id)) {
          found.set(m.id, m);
        }
      }
    }
    return [...found.values()];
  }

  private isOn({ folderId, labelId }: DemoList, message: MessageSummary): boolean {
    return labelId === null
      ? message.folderId === folderId
      : message.labels.includes(labelId) && !this.isDiscarded(message.folderId);
  }

  private isDiscarded(folderId: string): boolean {
    const role = this.folders.find((f) => f.id === folderId)?.role;
    return role === "deleteditems" || role === "junkemail";
  }

  /** Mails im Papierkorb, im Spam und Entwürfe bekommen kein Label mit, das der Konversation gilt. */
  private takesLabels(folderId: string): boolean {
    const role = this.folders.find((f) => f.id === folderId)?.role ?? "";
    return !["deleteditems", "junkemail", "drafts"].includes(role);
  }

  private applyOne(
    message: MessageSummary,
    action: MailAction,
    destination: string | null,
  ): boolean {
    let next: MessageSummary | null = { ...message };
    let kind: ChangeAction;
    switch (action.action) {
      case "markRead":
      case "markUnread":
        next.isRead = action.action === "markRead";
        kind = action.action;
        break;
      case "flag":
      case "unflag":
        next.isFlagged = action.action === "flag";
        kind = action.action;
        break;
      case "label": {
        const kept = message.labels.filter((id) => !action.remove.includes(id));
        next.labels = [...kept, ...action.add.filter((id) => !kept.includes(id))];
        next.folderId = destination ?? message.folderId;
        kind = "label";
        break;
      }
      default:
        if (action.action === "delete" && message.folderId === destination) {
          next = null;
          kind = "delete";
        } else {
          next.folderId = destination ?? message.folderId;
          kind = "move";
        }
    }
    if (next && JSON.stringify(next) === JSON.stringify(message)) {
      return false;
    }
    this.record(message, next, kind, destination);
    return true;
  }

  /** Setzt den neuen Stand (`null`: gelöscht) und merkt die Änderung zum Senden vor. */
  private record(
    message: MessageSummary,
    next: MessageSummary | null,
    kind: ChangeAction,
    destination: string | null,
  ): void {
    const at = this.messages.findIndex((m) => m.id === message.id);
    if (next) {
      this.messages[at] = next;
    } else {
      this.messages.splice(at, 1);
    }
    const target = kind === "delete" ? undefined : this.folders.find((f) => f.id === destination);
    const now = new Date().toISOString();
    const change: DemoChange = {
      id: `demo-mail-change-${this.nextId++}`,
      area: "mail",
      action: kind,
      folderName: target?.name ?? null,
      folderRole: target?.role ?? null,
      addedLabels: this.labelNames(next?.labels ?? [], message.labels),
      removedLabels: this.labelNames(message.labels, next?.labels ?? message.labels),
      subject: message.subject ?? "",
      status: "queued",
      attempts: 0,
      lastError: null,
      createdAt: now,
      nextAttemptAt: now,
      before: message,
      destination: target?.id ?? null,
    };
    this.changes.push(change);
    this.schedule(change, false);
  }

  /** Namen der Labels in `ids`, die in `others` fehlen. */
  private labelNames(ids: readonly string[], others: readonly string[]): string[] {
    return this.nameLabels(ids.filter((id) => !others.includes(id)));
  }

  /** Nach kurzer Zeit angenommen, abgelehnt oder (offline) weiter wartend. */
  private schedule(change: DemoChange, retried: boolean): void {
    setTimeout(() => {
      if (!this.changes.includes(change)) {
        return;
      }
      if (this.offline) {
        change.attempts += 1;
        change.lastError = say({
          de: "Netzwerkfehler: Demo im Offline-Modus",
          en: "Network error: Demo in offline mode",
        });
      } else if (change.destination === DEMO_REJECTING_FOLDER && !retried) {
        change.status = "failed";
        change.attempts += 1;
        change.lastError =
          say({
            de: "HTTP 403 (ErrorAccessDenied): In „Newsletter“ darf die Demo nichts verschieben.",
            en: "HTTP 403 (ErrorAccessDenied): The demo can’t move anything to “Newsletters”.",
          });
      } else {
        this.changes.splice(this.changes.indexOf(change), 1);
      }
      emitForAccount(this.data.account.id, MAIL_CHANGES_EVENT);
    }, APPLY_DELAY_MS);
  }
}

function reject(kind: CommandError["kind"], message: string): Promise<never> {
  return Promise.reject<never>({ kind, message } satisfies CommandError);
}
