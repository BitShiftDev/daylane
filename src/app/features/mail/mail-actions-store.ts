import { Service, inject } from "@angular/core";

import { onAccountEvent } from "../account/account-events";
import { groupBy } from "../account/owned";
import { AccountErrors } from "../account/per-account";
import { SessionStore } from "../account/session-store";
import { PendingChanges } from "../areas/pending-changes";
import { SettingsStore } from "../settings/settings-store";
import { ComposeStore } from "./compose-store";
import { MoveTarget, moveTargets } from "./folder-tree";
import { allLabelRows } from "./label-tree";
import { LabelAction, MailAction, MailApi, MessageSummary } from "./mail-api";
import { MailLabel, MailLabelStore } from "./mail-label-store";
import { MAIL_CHANGES_EVENT, MailListEntry, MailStore } from "./mail-store";
import { SendUndo } from "./send-undo";

/** Aktionen, nach denen die Mail in einem anderen Ordner liegt oder gelöscht ist. */
export function removes(action: MailAction): boolean {
  return (
    action.action === "archive" ||
    action.action === "delete" ||
    action.action === "move" ||
    (action.action === "label" && action.folderId !== null)
  );
}

/** Nimmt Mails ein Label und lässt sie, wo sie sind. */
export function removalOf(labelId: string): LabelAction {
  return { action: "label", add: [], remove: [labelId], folderId: null };
}

/** Zeilen, die in demselben Ordner desselben Kontos stehen. */
export interface Place {
  accountId: string;
  folderId: string;
  entries: MailListEntry[];
}

/** Zerlegt Zeilen nach Konto und Ordner; Ordner-IDs gelten nur in ihrem Konto. */
export function byPlace(entries: readonly MailListEntry[]): Place[] {
  return groupBy(entries, ({ latest }) => `${latest.accountId} ${latest.folderId}`).map(
    (group) => ({
      accountId: group[0].latest.accountId,
      folderId: group[0].latest.folderId,
      entries: group,
    }),
  );
}

/**
 * Mail-Aktionen: Gelesen und Ungelesen, Kennzeichnen, Labels, Verschieben,
 * Archivieren und Löschen, für eine Zeile oder mehrere. Sie wirken sofort, der
 * Rust-Kern schickt sie im Hintergrund an den Anbieter; was er ablehnt, steht
 * in `changes`.
 */
@Service()
export class MailActionsStore {
  private readonly api = inject(MailApi);
  private readonly mail = inject(MailStore);
  private readonly compose = inject(ComposeStore);
  private readonly sending = inject(SendUndo);
  private readonly session = inject(SessionStore);
  private readonly settings = inject(SettingsStore);
  private readonly labels = inject(MailLabelStore);

  /** Änderungen an Mails, die noch nicht beim Anbieter sind. */
  readonly changes = new PendingChanges("mail", () => this.mail.refresh());

  private readonly errors = new AccountErrors();
  /** Warum die letzte Aktion nicht ausgeführt wurde. */
  readonly error = this.errors.shown;

  constructor() {
    onAccountEvent(MAIL_CHANGES_EVENT, () => this.changes.reload());
  }

  /**
   * Ob sich an einer Mail etwas ändern lässt; manche zeigt Daylane nur (`MailStore.canChange`).
   * Hier fragt alles, was Aktionen anbietet oder ausführt.
   */
  readonly canChange = this.mail.canChange;

  /** Die Zeilen, für die `canChange` gilt; es können weniger sein als gewählt. */
  changeable(entries: readonly MailListEntry[]): MailListEntry[] {
    return entries.filter((e) => this.canChange(e.latest));
  }

  /**
   * Wofür Leisten und Kürzel gelten: die Zeilen, die sich ändern lassen, und nur wenn es davon
   * keine gibt, die Entwürfe, die sich bloß löschen lassen.
   */
  actionable(entries: readonly MailListEntry[]): MailListEntry[] {
    const changeable = this.changeable(entries);
    return changeable.length > 0 ? changeable : entries.filter((e) => this.deletesDraft(e));
  }

  /**
   * Die Zeilen, bei denen eine Aktion möglich ist und etwas bewirken kann. Im Papierkorb löscht
   * nicht jedes Konto endgültig, und bei Gmail liegt Gesendetes schon dort, wohin „Archivieren“
   * es legte.
   */
  concerned(entries: readonly MailListEntry[], { action }: MailAction): MailListEntry[] {
    return entries.filter((entry) => {
      const { latest } = entry;
      if (!this.canChange(latest)) {
        return action === "delete" && this.deletesDraft(entry);
      }
      switch (action) {
        case "delete":
          return this.mail.canTrash(latest) || this.session.allows("deletesForever", latest.accountId);
        case "archive":
          return this.placesOf(entry).some(
            (m) => this.mail.roleOf(m) === "archive" || !this.mail.isArchived(m),
          );
        default:
          return true;
      }
    });
  }

  /** Wie `concerned`, ohne die Entwürfe, denen Aktionen aus der Liste nicht gelten. */
  applicable(entries: readonly MailListEntry[], action: MailAction): MailListEntry[] {
    return this.concerned(entries, action).filter(
      (e) => !e.draft || this.mail.onlyDeletes(e.latest),
    );
  }

  /**
   * Die neueste Mail der Zeile, so als läge sie in jedem der Ordner, die Verschieben, Archivieren
   * und Löschen betreffen. In der Ansicht eines Labels ist das oft die eigene Antwort in
   * „Gesendet“, während die Mail davor noch im Posteingang liegt.
   */
  private placesOf({ latest, folderIds }: MailListEntry): MessageSummary[] {
    return folderIds.map((folderId) => ({ ...latest, folderId }));
  }

  /** Jedes Konto der Mails hat ein Archiv, und nicht alle liegen schon dort. */
  canArchive(entries: readonly MailListEntry[]): boolean {
    const mails = entries.flatMap((e) => this.placesOf(e));
    return (
      mails.every((m) => this.mail.isArchived(m) || this.mail.canArchive(m)) &&
      mails.some((m) => this.mail.canArchive(m))
    );
  }

  /** Ob eine Zeile „Archivieren“ anbietet. */
  readonly canArchiveRow = (entry: MailListEntry): boolean => this.canArchive([entry]);

  canDelete(entries: readonly MailListEntry[]): boolean {
    return this.concerned(entries, { action: "delete" }).length > 0;
  }

  /** Ob eine Zeile „Löschen“ anbietet: in den Papierkorb oder einen Entwurf, endgültig. */
  readonly canDeleteRow = (entry: MailListEntry): boolean =>
    this.mail.onlyDeletes(entry.latest)
      ? this.deletesDraft(entry)
      : !entry.draft && this.mail.canTrash(entry.latest);

  /** Ein Entwurf, der sich löschen lässt; der im offenen Formular wird dort verworfen. */
  private deletesDraft({ latest, draft }: MailListEntry): boolean {
    if (!this.mail.onlyDeletes(latest)) {
      return false;
    }
    const openId = this.compose.openId();
    if (openId === null || this.compose.draft()?.accountId !== latest.accountId) {
      return true;
    }
    // Nur unter „Entwürfe“ ist klar, welcher offen ist. Ein Treffer der Suche kann dessen Stand
    // beim Anbieter sein, und mit ihm ginge der lokale samt Anhängen.
    return draft !== undefined && !("outboxId" in draft && draft.outboxId === openId);
  }

  /**
   * Mindestens eine Zeile löscht „Löschen“ endgültig, weil sie schon in „Gelöschte Elemente“
   * liegt oder ein Entwurf ist, für den es keinen Papierkorb gibt.
   */
  deletesForever(entries: readonly MailListEntry[]): boolean {
    return this.concerned(entries, { action: "delete" }).some((e) => !this.mail.canTrash(e.latest));
  }

  /**
   * Wohin sich die Zeilen verschieben lassen, als Baum und ohne den Ordner, in dem sie alle schon
   * stehen. `null` bei Mails aus mehreren Konten, denn Verschieben geht nur innerhalb von einem,
   * und wenn sich an einer nichts ändern lässt.
   */
  moveTargets(entries: readonly MailListEntry[]): MoveTarget[] | null {
    const accountId = this.onlyAccount(entries);
    if (accountId === null) {
      return null;
    }
    const places = new Set(entries.flatMap((e) => e.folderIds));
    const folders = this.mail.foldersOf(accountId);
    const targets = moveTargets(folders, places.size === 1 ? [...places][0] : null);
    if (!this.session.placesByLabel(accountId)) {
      return targets;
    }
    // „Gesendet“ vergibt dort niemand, und von dort geht nichts ins Archiv.
    const impossible = folders
      .filter((f) => f.role === "sentitems" || (f.role === "archive" && !this.canArchive(entries)))
      .map((f) => f.id);
    return targets.filter((t) => !impossible.includes(t.id));
  }

  /** Das eine Konto, zu dem alle Zeilen gehören; `null`, wenn sich an einer nichts ändern lässt. */
  private onlyAccount(entries: readonly MailListEntry[]): string | null {
    const accounts = new Set(entries.map((e) => e.latest.accountId));
    const [accountId] = accounts;
    return accounts.size === 1 && this.changeable(entries).length === entries.length
      ? accountId
      : null;
  }

  /**
   * Die Labels, die sich den Zeilen geben und nehmen lassen, auch in der Leiste ausgeblendete.
   * Leer bei Mails aus mehreren Konten und wo es keine gibt.
   */
  labelsFor(entries: readonly MailListEntry[]): readonly MailLabel[] {
    return this.labels.of(this.onlyAccount(entries) ?? undefined);
  }

  /** Das Konto, dessen Labels sich den Zeilen geben lassen, auch wenn es noch keine hat. */
  labelAccount(entries: readonly MailListEntry[]): string | null {
    const accountId = this.onlyAccount(entries);
    return accountId !== null && this.session.placesByLabel(accountId) ? accountId : null;
  }

  /** Ob eine Mail Labels bekommen kann; Entwürfe lässt Gmail nicht ändern. */
  readonly takesLabels = (message: MessageSummary): boolean =>
    this.mail.roleOf(message) !== "drafts";

  /** Welche Labels jede Mail hinter den Zeilen trägt, soweit sie welche bekommen kann. */
  async labelsOf(entries: readonly MailListEntry[]): Promise<(readonly string[])[]> {
    const messages = await this.messagesOf(entries);
    return messages.filter(this.takesLabels).map((m) => m.labels);
  }

  /** Alle Mails hinter den Zeilen, bei Konversationen aus der Sicht ihres Ordners. */
  async messagesOf(entries: readonly MailListEntry[]): Promise<MessageSummary[]> {
    const threads = await Promise.all(
      entries.map(({ latest, messageCount }) =>
        messageCount > 1
          ? this.api.conversationMessages(latest.accountId, latest.folderId, latest.id)
          : [latest],
      ),
    );
    return threads.flat();
  }

  /** Dieselben Labels als Ziele zum Verschieben, ohne das gerade geöffnete. */
  labelTargets(entries: readonly MailListEntry[]): MoveTarget[] {
    return allLabelRows(this.labelsFor(entries))
      .filter(({ label }) => label.id !== this.mail.openLabelId())
      .map(({ label, name, depth }) => ({
        id: label.id,
        label: "\u2003".repeat(depth) + name,
        title: label.name,
      }));
  }

  /**
   * Die Aktion, die Zeilen eines Kontos zu `targetId` bringt, einem Ordner oder Label. In ein
   * Label zu verschieben heißt: Es kommt dazu, und die Mail wandert ins Archiv. Aus der Ansicht
   * eines Labels heraus verliert sie dieses.
   */
  moveTo(entries: readonly MailListEntry[], targetId: string): MailAction {
    const accountId = entries[0]?.latest.accountId;
    if (!this.labels.of(accountId).some((label) => label.id === targetId)) {
      return { action: "move", folderId: targetId };
    }
    const from = this.mail.openLabelId();
    const archive = this.mail.foldersOf(accountId).find((f) => f.role === "archive");
    return {
      action: "label",
      add: [targetId],
      remove: from && from !== targetId ? [from] : [],
      folderId: archive?.id ?? null,
    };
  }

  /**
   * Ob Zeilen nach der Aktion nicht mehr in der gezeigten Liste stehen. Ein Label behält eine
   * Mail, wohin sie auch kommt, außer in den Papierkorb oder den Spam, und bis es ihr jemand
   * nimmt.
   */
  clearsRows(action: MailAction): boolean {
    const openLabel = this.mail.openLabelId();
    if (openLabel !== null && action.action === "label" && action.remove.includes(openLabel)) {
      return true;
    }
    if (!removes(action) || this.mail.searching()) {
      return removes(action);
    }
    const target = "folderId" in action ? this.roleOf(action.folderId) : null;
    if (openLabel !== null) {
      return action.action === "delete" || target === "deleteditems" || target === "junkemail";
    }
    // Ins Label und ins Archiv: Was schon dort liegt, bleibt, ebenso Gesendetes.
    const own = this.mail.selectedFolder()?.role;
    return !(action.action === "label" && target === "archive" && (own === "archive" || own === "sentitems"));
  }

  /** Das geöffnete Label, wenn seine Liste nach Konversationen gruppiert ist. */
  private conversationLabel(): string | null {
    return this.mail.threaded() ? this.mail.openLabelId() : null;
  }

  /**
   * Die Mails hinter Zeilen desselben Ordners, denen Verschieben, Archivieren und Löschen gelten:
   * die aus diesem Ordner, in der Ansicht eines Labels alle, die es tragen und keine Entwürfe
   * sind. Spiegel von `mail_ops::affected_messages` im Rust-Kern.
   */
  listedIn({ folderId, entries }: Place, messages: readonly MessageSummary[]): MessageSummary[] {
    const labelId = this.conversationLabel();
    const named = new Set(entries.map((e) => e.latest.id));
    return messages.filter(
      (m) =>
        named.has(m.id) ||
        (labelId ? m.labels.includes(labelId) && this.takesLabels(m) : m.folderId === folderId),
    );
  }

  private roleOf(folderId: string | null) {
    return this.mail.folderList().find((f) => f.id === folderId)?.role ?? null;
  }

  /**
   * Öffnet eine Zeile im Lesebereich. Eine ungelesene Konversation bzw. Mail
   * gilt damit als gelesen, sofern die Einstellungen das nicht abschalten. In
   * einem geteilten Postfach sehen das alle, deshalb gilt dort sein eigener
   * Schalter. Entwürfe öffnen sich im Formular.
   */
  open(key: string): void {
    this.mail.selectEntry(key);
    const entry = this.mail.selectedEntry();
    const mailbox = entry && this.session.find(entry.latest.accountId)?.mailbox;
    const markRead = mailbox ? mailbox.markRead : this.settings.settings().mail.markReadOnOpen;
    if (markRead && entry && !entry.draft && entry.unreadCount > 0) {
      void this.applyTo([entry], { action: "markRead" });
    }
  }

  /** Strg+Klick: nimmt eine Zeile zur Auswahl dazu oder heraus. */
  toggle(key: string): void {
    this.choose(this.mail.toggledSelection(key));
  }

  /** Umschalt+Klick oder Umschalt+Pfeil: wählt alle Zeilen bis `key`. */
  extendTo(key: string): void {
    this.choose(this.mail.rangeTo(key));
  }

  /** Strg+A in der Liste. */
  selectAll(): void {
    this.choose(this.mail.allKeys());
  }

  /** Mehrere Zeilen bilden eine Mehrfachauswahl, eine einzelne öffnet sich, keine hebt die Wahl auf. */
  private choose(keys: string[]): void {
    if (keys.length > 1) {
      this.mail.selectMany(keys);
    } else if (keys.length === 1) {
      this.open(keys[0]);
    } else {
      this.mail.clearSelection();
    }
  }

  /**
   * Wendet eine Aktion auf `entries` an, ohne danach eine andere Zeile zu
   * öffnen. In der nach Konversationen gruppierten Liste gilt sie der ganzen
   * Konversation (wie genau, entscheidet der Rust-Kern; siehe `listedIn`), sonst der einzelnen
   * Mail. Zeilen aus mehreren Ordnern oder Konten gehen je Ordner an den
   * Kern; was sich nicht ändern lässt, bleibt liegen. `false`, wenn sie nicht (ganz)
   * ausgeführt wurde; den Grund nennt `error`.
   */
  async applyTo(entries: readonly MailListEntry[], action: MailAction): Promise<boolean> {
    const searching = this.mail.searching();
    const wholeConversations = this.mail.threaded() && !searching;
    const labelId = this.conversationLabel();
    const places = byPlace(this.concerned(entries, action));
    if (places.length === 0) {
      return false;
    }
    return this.change(async () => {
      for (const { accountId, folderId, entries } of places) {
        const messageIds: string[] = [];
        for (const { latest, draft } of entries) {
          if (draft && "outboxId" in draft) {
            // Den Stand beim Anbieter nimmt der Kern dabei mit.
            await this.api.discardOutboxItem(accountId, draft.outboxId);
          } else {
            messageIds.push(latest.id);
          }
        }
        if (messageIds.length > 0) {
          await this.api.applyMailAction(
            accountId,
            folderId,
            messageIds,
            wholeConversations,
            action,
            labelId,
          );
        }
        if (searching) {
          entries.forEach((e) => this.mail.patchSearchResults(e.latest, action));
        }
      }
    }, places[0].accountId);
  }

  /**
   * Führt Änderungen an Mails aus und liest danach alles neu; `false` bei
   * einem Fehler, der dann bei `accountId` steht, ohne Angabe beim gezeigten Konto.
   */
  async change(run: () => Promise<void>, accountId?: string): Promise<boolean> {
    // „Rückgängig“ gilt ab jetzt dieser Änderung, nicht mehr einer verworfenen Mail.
    this.compose.finishDiscard();
    this.sending.yieldShortcut();
    const done = await this.errors.attempt(run, accountId);
    this.mail.refresh();
    this.changes.reload();
    return done;
  }

  dismissError(): void {
    this.errors.setShown();
  }
}
