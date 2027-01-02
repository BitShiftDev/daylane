import type {
  FolderSummary,
  LabelEdit,
  LabelLoss,
  LabelPlace,
  LabelSummary,
  MailAction,
  MessageSummary,
  NewLabel,
  SyncSummary,
} from "../features/mail/mail-api";
import { MAIL_SYNCED_EVENT } from "../features/mail/mail-store";
import type { CommandError } from "../shared/command-error";
import { DemoAccountBackend, matches } from "./demo-account-backend";
import type { RemoteDraft } from "./demo-data";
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

/** Ordner lassen sich nicht ändern; siehe `Capabilities::changes_folders` im Kern. */
const CHANGES = new Set([
  "create_mail_folder",
  "rename_mail_folder",
  "trash_mail_folder",
  "restore_mail_folder",
  "delete_mail_folder",
]);

/** So lange antwortet Gmail auf eine Änderung an Labels. */
const LABEL_MS = 300;

/**
 * Ein Gmail-Postfach im Demo-Modus, wie `src-tauri/src/google`: Der erste Abruf bringt
 * Ordner und die neuesten Mails, ältere kommen in Abschnitten nach. Einen Ordner neben
 * Posteingang und Gesendeten füllt erst das Öffnen, ein Label ebenso, auch in Abschnitten.
 * Die Suche „beim Anbieter“ findet auch, was noch fehlt. Eine Mail wird nach einer Weile
 * „bei Gmail“ gelesen. Mails lassen sich ändern wie dort: Was selbst geschrieben ist, liegt
 * archiviert in „Gesendet“, und den Papierkorb leert nur Gmail. Labels lassen sich anlegen,
 * ändern und löschen; einen vergebenen Namen lehnt es ab. Gesendet wird wie sonst in der Demo;
 * dazu kommt das Sendelimit, und ein „im Browser“ begonnener Entwurf lässt sich fortsetzen.
 */
export class DemoGmailBackend extends DemoAccountBackend {
  /** Was noch nicht abgeglichen ist, die neuesten zuerst. */
  private waiting = [...GMAIL_MESSAGES];
  private labels = GMAIL_LABELS.map((label) => ({ ...label }));
  private createdLabels = 0;
  /** Labels, die schon jemand geöffnet hat. */
  private readonly openedLabels = new Set<string>();
  protected override readonly sendLimit = say({
    de: "Gmail nimmt gerade keine weiteren Mails an.",
    en: "Gmail isn’t accepting any more emails right now.",
  });

  override handle(cmd: string, args: Record<string, unknown>): unknown {
    if (CHANGES.has(cmd)) {
      return refuse("invalid", {
        de: "Das bietet der Anbieter für dieses Konto nicht an",
        en: "The provider doesn’t offer this for this account",
      });
    }
    switch (cmd) {
      case "apply_mail_action":
        return (
          this.refuseImpossible(args["messageIds"] as string[], args["action"] as MailAction) ??
          super.handle(cmd, args)
        );
      case "sync_mail":
        return this.data.folders.length > 0 ? super.handle(cmd, args) : this.firstSync();
      case "sync_folder":
        return this.labels.some((label) => label.id === args["folderId"])
          ? this.openLabel(args["folderId"] as string)
          : this.openFolder(args["folderId"] as string);
      case "search_messages":
        return args["includeServer"]
          ? this.searchEverywhere(cmd, args)
          : super.handle(cmd, args);
      case "mail_labels":
        // Sie kommen mit den Ordnern.
        return this.data.folders.length > 0 ? this.labels.map((l) => this.counted(l)) : [];
      case "create_mail_label":
        return this.createLabel(args["label"] as NewLabel);
      case "change_mail_label":
        return this.changeLabel(args["labelId"] as string, args["edit"] as LabelEdit);
      case "mail_label_loss":
        return this.labelLoss(args["labelId"] as string);
      case "delete_mail_label":
        return this.deleteLabel(args["labelId"] as string);
      case "label_messages":
        return this.labeled(args["labelId"] as string);
      case "label_conversations":
        return this.conversations(this.labeled(args["labelId"] as string));
      case "message_detail":
        return GMAIL_DETAILS[args["messageId"] as string] ?? super.handle(cmd, args);
      case "message_attachments":
        return GMAIL_ATTACHMENTS[args["messageId"] as string] ?? [];
      case "message_inline_images":
        return GMAIL_INLINE_IMAGES[args["messageId"] as string] ?? super.handle(cmd, args);
      case "mail_folders":
        return (super.handle(cmd, args) as FolderSummary[]).map((f) => this.withWaiting(f));
      default:
        return super.handle(cmd, args);
    }
  }

  protected override placeOf(message: MessageSummary, destination: string): string {
    if (message.folderId === "DRAFT") {
      return message.folderId;
    }
    return destination === "#archive" && this.isSent(message) ? "SENT" : destination;
  }

  protected override remoteDraft(messageId: string): RemoteDraft | undefined {
    const draft = GMAIL_DETAILS[messageId];
    return draft && { to: draft.toRecipients, bodyHtml: `<p>${draft.body.content}</p>` };
  }

  /** Was jemand selbst schreibt, trägt bei Gmail immer das Label von „Gesendet“. */
  private isSent({ fromAddress }: MessageSummary): boolean {
    return fromAddress === this.data.account.email;
  }

  protected override nameLabels(ids: readonly string[]): string[] {
    return this.labels.filter(({ id }) => ids.includes(id)).map(({ name }) => name);
  }

  private refuseImpossible(ids: readonly string[], action: MailAction): Promise<never> | null {
    const mails = this.data.messages.filter((m) => ids.includes(m.id));
    if (action.action === "delete" && mails.some((m) => m.folderId === "TRASH")) {
      return refuse("invalid", {
        de: "Im Papierkorb löscht Gmail Mails nach 30 Tagen selbst.",
        en: "Gmail deletes messages in the trash after 30 days.",
      });
    }
    const target = "folderId" in action ? action.folderId : null;
    return target === "DRAFT" || (target === "SENT" && !mails.every((m) => this.isSent(m)))
      ? refuse("invalid", {
          de: "Dorthin lassen sich bei Gmail keine Mails verschieben.",
          en: "Gmail doesn’t let you move messages there.",
        })
      : null;
  }

  private async createLabel({ place, color, sidebar, inLists }: NewLabel): Promise<string> {
    await pause(LABEL_MS);
    const name = await this.freeName(place, []);
    const id = `Label_new_${++this.createdLabels}`;
    this.labels.push({
      id,
      name,
      textColor: color?.textColor ?? null,
      backgroundColor: color?.backgroundColor ?? null,
      sidebar,
      inLists,
      unreadCount: 0,
      olderMissing: false,
    });
    this.openedLabels.add(id);
    this.sortLabels();
    return id;
  }

  private async changeLabel(id: string, edit: LabelEdit): Promise<void> {
    await pause(LABEL_MS);
    const before = this.labels.find((l) => l.id === id)!;
    const below = this.labelsBelow(before.name);
    const name = edit.place ? await this.freeName(edit.place, [before, ...below]) : before.name;
    this.labels = this.labels.map((label) => {
      if (below.includes(label)) {
        return { ...label, name: name + label.name.slice(before.name.length) };
      }
      const color = edit.removesColor ? { textColor: null, backgroundColor: null } : edit.color;
      const { sidebar = label.sidebar, inLists = label.inLists } = edit;
      return label === before ? { ...label, name, ...color, sidebar, inLists } : label;
    });
    this.sortLabels();
  }

  private async labelLoss(id: string): Promise<LabelLoss> {
    await pause(LABEL_MS);
    const mails = [...this.data.messages, ...this.waiting].filter((m) => m.labels.includes(id));
    const { name } = this.labels.find((l) => l.id === id)!;
    return { mails: mails.length, below: this.labelsBelow(name).map((l) => l.id) };
  }

  private async deleteLabel(id: string): Promise<void> {
    await pause(LABEL_MS);
    const label = this.labels.find((l) => l.id === id)!;
    const gone = [label, ...this.labelsBelow(label.name)];
    const ids = gone.map((l) => l.id);
    this.labels = this.labels.filter((l) => !gone.includes(l));
    for (const mail of this.data.messages) {
      mail.labels = mail.labels.filter((l) => !ids.includes(l));
    }
    this.waiting = this.waiting.map((m) => ({
      ...m,
      labels: m.labels.filter((l) => !ids.includes(l)),
    }));
  }

  private labelsBelow(name: string): LabelSummary[] {
    return this.labels.filter((l) => l.name.startsWith(`${name}/`));
  }

  /** Der ganze Name, wenn er frei ist; `moving` geben ihren gerade ab. */
  private freeName(
    { parentId, name }: LabelPlace,
    moving: readonly LabelSummary[],
  ): string | Promise<never> {
    const parent = this.labels.find((l) => l.id === parentId);
    const full = [...(parent ? [parent.name] : []), name.trim()].join("/");
    if (!name.trim()) {
      return refuse("invalid", {
        de: "Das Label braucht einen Namen.",
        en: "The label needs a name.",
      });
    }
    const isSame = (l: LabelSummary) => l.name.toLowerCase() === full.toLowerCase();
    return this.labels.some((l) => !moving.includes(l) && isSame(l))
      ? refuse("invalid", {
          de: "Ein Label mit diesem Namen gibt es schon.",
          en: "There’s already a label with this name.",
        })
      : full;
  }

  /** Der Kern nennt sie nach Name sortiert. */
  private sortLabels(): void {
    this.labels.sort((a, b) => a.name.localeCompare(b.name));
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

  private async openLabel(labelId: string): Promise<number> {
    const isNew = !this.openedLabels.has(labelId);
    if (!isNew || !this.waitingWith(labelId).length) {
      this.openedLabels.add(labelId);
      return 0;
    }
    await pause(FIRST_SYNC_MS);
    this.openedLabels.add(labelId);
    const messagesChanged = this.takeLabeled(labelId, FIRST_SECTION);
    void this.loadLabel(labelId);
    return messagesChanged;
  }

  private async loadLabel(labelId: string): Promise<void> {
    while (this.waitingWith(labelId).length > 0) {
      await pause(SECTION_MS);
      const messagesChanged = this.takeLabeled(labelId, SECTION);
      emitForAccount(this.data.account.id, MAIL_SYNCED_EVENT, { foldersChanged: 0, messagesChanged });
    }
  }

  /** Mails mit dem Label, die schon da sind, ohne Gelöschte, Junk und Entwürfe. */
  private labeled(labelId: string): MessageSummary[] {
    return this.newestFirst((m) => isListed(m, labelId));
  }

  private waitingWith(labelId: string): MessageSummary[] {
    return this.waiting.filter((m) => isListed(m, labelId));
  }

  private takeLabeled(labelId: string, count: number): number {
    const next = this.waitingWith(labelId).slice(0, count);
    this.receive(next);
    return next.length;
  }

  private counted(label: LabelSummary): LabelSummary {
    return {
      ...label,
      unreadCount: this.labeled(label.id).filter((m) => !m.isRead).length,
      olderMissing: !this.openedLabels.has(label.id) || this.waitingWith(label.id).length > 0,
    };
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

function isListed({ labels, folderId }: MessageSummary, labelId: string): boolean {
  return labels.includes(labelId) && !["SPAM", "TRASH", "DRAFT"].includes(folderId);
}

function pause(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

function refuse(kind: CommandError["kind"], message: { de: string; en: string }): Promise<never> {
  return Promise.reject<never>({ kind, message: say(message) } satisfies CommandError);
}
