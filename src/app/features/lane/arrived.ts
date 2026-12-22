import {
  Component,
  DOCUMENT,
  ElementRef,
  OnInit,
  computed,
  effect,
  inject,
  output,
  untracked,
  viewChild,
} from "@angular/core";

import { describeError } from "../../shared/command-error";
import { EmptyState, EmptyView } from "../../shared/empty-state";
import { rescueFocus } from "../../shared/focus-rescue";
import { Icon } from "../../shared/icons/icon";
import { ShortcutId, ariaShortcuts, withShortcut } from "../../shared/shortcuts/shortcut-catalog";
import { registerShortcuts } from "../../shared/shortcuts/shortcut-service";
import { StepFocus } from "../../shared/step-focus";
import { ComposeForm } from "../mail/compose-form";
import { ComposeStore } from "../mail/compose-store";
import { ConversationView } from "../mail/conversation-view";
import { moveTargets } from "../mail/folder-tree";
import { ComposeKind, MailAction } from "../mail/mail-api";
import { MailActionsStore } from "../mail/mail-actions-store";
import { MailChangesPanel } from "../mail/mail-changes-panel";
import { MailNotices } from "../mail/mail-notices";
import { MailListEntry, MailStore } from "../mail/mail-store";
import { OutboxPanel } from "../mail/outbox-panel";
import { OutboxStore } from "../mail/outbox-store";
import { ArrivedGroup } from "./arrived-group";
import { ArrivedStore } from "./arrived-store";
import { LaneMailActions } from "./lane-mail-actions";
import { FreeSlots } from "./free-slots";
import { LaneToday } from "./lane-today";
import { PlanPanel } from "./plan-panel";
import { PlanStore } from "./plan-store";

function hint(label: string, id: ShortcutId) {
  return { title: withShortcut(label, id), keys: ariaShortcuts(id) };
}

const HINTS = {
  new: hint("Neue Mail", "mailNew"),
  sync: hint("Abrufen", "mailSync"),
  search: hint("Ordner und Suche", "mailSearch"),
  back: hint("Zurück", "mailClearSelection"),
  undo: hint("Rückgängig", "mailUndo"),
};

const ALL_DONE: EmptyView = {
  icon: "check",
  title: "Alles erledigt",
  hint: "Neue Mails erscheinen hier von selbst. Ältere liegen weiter im Posteingang unter „Ordner und Suche“.",
};
const LOADING: EmptyView = { icon: "refresh", title: "Mails werden abgerufen …" };

/**
 * „Angekommen“: oben der heutige Tag als Zeitspur, darunter die Mails, um die
 * sich noch niemand gekümmert hat, links von Menschen, rechts automatische.
 * Eine geöffnete Mail nimmt den Platz beider Gruppen ein, die Antwort steht
 * unter dem Verlauf. Daneben stehen freie Lücken im Kalender, auf die man die
 * Mail legen kann. Nach „Erledigt“ und Einplanen geht es zurück zur Liste.
 */
@Component({
  selector: "app-arrived",
  imports: [
    ArrivedGroup,
    ComposeForm,
    ConversationView,
    EmptyState,
    Icon,
    LaneMailActions,
    LaneToday,
    MailChangesPanel,
    MailNotices,
    OutboxPanel,
    PlanPanel,
    StepFocus,
  ],
  templateUrl: "./arrived.html",
  styleUrl: "./arrived.css",
  host: { "[class.reading]": "reading()" },
})
export class Arrived implements OnInit {
  protected readonly store = inject(ArrivedStore);
  protected readonly mail = inject(MailStore);
  protected readonly actions = inject(MailActionsStore);
  protected readonly compose = inject(ComposeStore);
  protected readonly outbox = inject(OutboxStore);
  protected readonly slots = inject(FreeSlots);
  private readonly plans = inject(PlanStore);
  private readonly document = inject(DOCUMENT);
  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;

  /** Ordner oder Suche zeigen; `true` mit dem Fokus im Suchfeld. */
  readonly foldersOpened = output<boolean>();

  private readonly title = viewChild<ElementRef<HTMLElement>>("title");
  private readonly reader = viewChild<ElementRef<HTMLElement>>("reader");
  private readonly actionBar = viewChild(LaneMailActions);

  protected readonly hints = HINTS;
  protected readonly describeError = describeError;

  protected readonly folderList = computed(() =>
    this.mail.folders.hasValue() ? this.mail.folders.value() : [],
  );
  protected readonly doneTargets = computed(() =>
    moveTargets(this.folderList(), this.mail.selectedFolderId()),
  );
  protected readonly emptyView = computed(() => {
    const planned = this.plans.active().size;
    if (planned > 0) {
      return {
        ...ALL_DONE,
        title: "Alles hat seinen Platz",
        hint: `${planned === 1 ? "1 Mail liegt" : `${planned} Mails liegen`} auf deiner Zeitspur. Neues erscheint hier von selbst.`,
      };
    }
    return this.mail.syncing() ? LOADING : ALL_DONE;
  });

  /** Die offene Mail als Liste mit höchstens einem Eintrag, für die Aktionen. */
  protected readonly opened = computed(() => {
    const entry = this.mail.selectedEntry();
    return entry ? [entry] : [];
  });

  /** Antwort auf die offene Mail; sie steht unter dem Verlauf. */
  protected readonly inlineDrafts = computed(() => {
    const ids = new Set(this.mail.threadMessages()?.map((m) => m.id));
    return this.compose
      .open()
      .filter((d) => d.kind !== "new" && ids.has(d.sourceMessageId ?? ""));
  });
  /** Neue Mail oder ein anderer Entwurf; das Formular nimmt die ganze Fläche. */
  protected readonly fullDrafts = computed(() =>
    this.inlineDrafts().length > 0 ? [] : this.compose.open(),
  );

  /** Eine Mail oder ein Formular ist offen; die Liste ist dann nicht zu sehen. */
  protected readonly reading = computed(
    () => this.mail.selectedKey() !== null || this.compose.draft() !== null,
  );
  /** Die Leiste zur Auswahl ist zu sehen. */
  protected readonly selecting = computed(
    () => this.store.selected().length > 0 && !this.reading(),
  );
  /** Was gleich gesendet ist, steht nicht erst da; nur was hängt oder abgelehnt wurde. */
  protected readonly stuckOutbox = computed(() =>
    this.outbox.list().filter((item) => item.status === "failed" || item.attempts > 0),
  );

  constructor() {
    registerShortcuts({
      mailNew: () => {
        // Ein offenes Formular behält, was darin steht.
        if (this.compose.draft()) {
          return false;
        }
        this.compose.openNew();
        return true;
      },
      mailReply: () => this.reply("reply"),
      mailReplyAll: () => this.reply("replyAll"),
      mailForward: () => this.reply("forward"),
      mailNext: () => this.store.openAdjacent(1),
      mailPrevious: () => this.store.openAdjacent(-1),
      mailSearch: () => this.foldersOpened.emit(true),
      mailSync: () => void this.mail.syncAll(),
      mailArchive: () => this.withTargets((entries) => this.store.done(entries)),
      mailDelete: () => this.applyToTargets(() => ({ action: "delete" })),
      mailRead: () => this.applyToTargets(() => ({ action: "markRead" })),
      mailUnread: () => this.applyToTargets(() => ({ action: "markUnread" })),
      mailFlag: () =>
        this.applyToTargets((entries) => ({
          action: entries.every((e) => e.isFlagged) ? "unflag" : "flag",
        })),
      mailMove: () => {
        const bar = this.actionBar();
        bar?.openMove();
        return bar !== undefined;
      },
      mailListNext: () => this.step(1, false),
      mailListPrevious: () => this.step(-1, false),
      mailExtendNext: () => this.step(1, true),
      mailExtendPrevious: () => this.step(-1, true),
      mailListFirst: () => this.jump(0),
      mailListLast: () => this.jump(-1),
      mailListToggle: () => {
        const key = this.focusedKey();
        if (key === null) {
          return false;
        }
        this.store.toggle(key);
        return true;
      },
      mailSelectAll: () => {
        if (this.focusedKey() === null) {
          return false;
        }
        this.store.selectAll();
        return true;
      },
      mailClearSelection: () => {
        // Ein Formular schließt man mit seinem eigenen Knopf.
        if (this.compose.draft()) {
          return false;
        }
        if (this.mail.selectedKey()) {
          this.store.close();
          return true;
        }
        if (this.store.checked().size === 0) {
          return false;
        }
        this.store.clearSelection();
        return true;
      },
      mailUndo: () => {
        if (!this.store.undoStep()) {
          return false;
        }
        void this.store.undo();
        return true;
      },
    });
    // Beim Öffnen beginnt die Mail oben, auch wenn die Liste gescrollt war.
    effect(() => {
      if (this.mail.selectedKey() || this.fullDrafts().length > 0) {
        untracked(() => (this.host.scrollTop = 0));
      }
    });
    rescueFocus(
      () => [
        this.mail.selectedKey(),
        this.compose.open().length,
        this.store.moves(),
        this.store.undoStep(),
        this.selecting(),
      ],
      () => this.restoreFocus(),
    );
  }

  ngOnInit(): void {
    if (!this.mail.lastSync()) {
      void this.mail.syncAll();
    }
  }

  protected find(key: string): MailListEntry[] {
    return this.store.order().filter((e) => e.key === key);
  }

  protected isPersons(entries: readonly MailListEntry[]): boolean {
    return entries.every((e) => this.store.isPerson(e));
  }

  protected selectionText(count: number): string {
    return count === 1 ? "1 Mail ausgewählt" : `${count} Mails ausgewählt`;
  }

  protected allDone(entries: MailListEntry[]): void {
    void this.store.done(entries);
  }

  /** Die Antwort ist unterwegs; mit „erledigen“ räumt sie auch die Mail weg. */
  protected replySent(done: boolean): void {
    const entries = this.opened();
    if (done && entries.length > 0) {
      this.compose.close();
      void this.store.done(entries, "Antwort gesendet, Mail erledigt");
    }
  }

  private reply(kind: Exclude<ComposeKind, "new">): boolean {
    const message = this.compose.draft() ? null : this.mail.threadMessages()?.at(-1);
    if (!message || !this.mail.selectedKey()) {
      return false;
    }
    void this.compose.openForMessage(kind, message);
    return true;
  }

  /**
   * Worauf ein Kürzel wirkt: die offene Mail, sonst die Auswahl, sonst die
   * Zeile mit dem Fokus. Nichts, solange ein Formular offen ist.
   */
  private targets(): MailListEntry[] {
    if (this.compose.draft()) {
      return [];
    }
    if (this.mail.selectedKey()) {
      return this.opened();
    }
    const selected = this.store.selected();
    return selected.length > 0 ? selected : this.find(this.focusedKey() ?? "");
  }

  private withTargets(run: (entries: MailListEntry[]) => Promise<void>): boolean {
    const entries = this.targets();
    if (entries.length === 0) {
      return false;
    }
    void run(entries);
    return true;
  }

  private applyToTargets(action: (entries: MailListEntry[]) => MailAction): boolean {
    return this.withTargets((entries) => this.store.apply(entries, action(entries)));
  }

  /** `key` der Zeile, in der der Fokus steht. */
  private focusedKey(): string | null {
    const row = this.document.activeElement?.closest("li")?.querySelector("[data-key]");
    return row instanceof HTMLElement && this.host.contains(row) ? row.dataset["key"]! : null;
  }

  private step(offset: 1 | -1, extend: boolean): boolean {
    const focused = this.focusedKey();
    if (focused === null) {
      return false;
    }
    const order = this.store.order();
    const next = order[order.findIndex((e) => e.key === focused) + offset];
    if (next) {
      if (extend) {
        this.store.extendTo(next.key);
      }
      this.focusRow(next.key);
    }
    return true;
  }

  private jump(index: 0 | -1): boolean {
    const target = this.store.order().at(index);
    if (this.focusedKey() === null || !target) {
      return false;
    }
    this.focusRow(target.key);
    return true;
  }

  private focusRow(key: string | null): boolean {
    const row = [...this.host.querySelectorAll<HTMLElement>("[data-key]")].find(
      (el) => el.dataset["key"] === key,
    );
    row?.focus();
    return row !== undefined;
  }

  /** Nach dem Schließen einer eingeplanten Mail zurück zu ihrem Zettel. */
  private focusSlip(): boolean {
    const id = this.store.plannedId(this.store.activeKey());
    const slip = [...this.host.querySelectorAll<HTMLElement>("[data-mail-id]")].find(
      (el) => el.dataset["mailId"] === id,
    );
    slip?.focus();
    return slip !== undefined;
  }

  private restoreFocus(): void {
    if (this.compose.draft()) {
      return;
    }
    const reader = this.reader()?.nativeElement;
    if (reader) {
      reader.focus({ preventScroll: true });
    } else if (!this.focusRow(this.store.activeKey()) && !this.focusSlip()) {
      this.title()?.nativeElement.focus({ preventScroll: true });
    }
  }
}
