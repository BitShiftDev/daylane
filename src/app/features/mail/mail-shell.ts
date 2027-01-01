import { NgTemplateOutlet } from "@angular/common";
import {
  Component,
  ElementRef,
  Injector,
  afterNextRender,
  computed,
  inject,
  viewChild,
} from "@angular/core";

import { describeError } from "../../shared/command-error";
import { EmptyState } from "../../shared/empty-state";
import { rescueFocus } from "../../shared/focus-rescue";
import { Icon } from "../../shared/icons/icon";
import { ShortcutId, ariaShortcuts, withShortcut } from "../../shared/shortcuts/shortcut-catalog";
import { registerShortcuts } from "../../shared/shortcuts/shortcut-service";
import { StepFocus } from "../../shared/step-focus";
import { texts } from "../../texts/texts";
import { SessionStore } from "../account/session-store";
import { syncOnOpen } from "../account/sync-on-open";
import { AreaNotices } from "../areas/area-notices";
import { ClassicNavigator, onArrival } from "../classic/classic-navigator";
import { MailDesk } from "../classic/mail-desk";
import { PaneDivider } from "../classic/pane-divider";
import { PaneFrame, paneSwitch } from "../classic/pane-frame";
import { PaneStore } from "../classic/pane-store";
import { UndoToast } from "../lane/undo-toast";
import { ComposeForm } from "./compose-form";
import { ComposeStore } from "./compose-store";
import { ConversationView } from "./conversation-view";
import { FolderList } from "./folder-list";
import { JointFolders } from "./joint-folders";
import { LabelList } from "./label-list";
import { MailAction } from "./mail-api";
import { MailActionsStore, removalOf } from "./mail-actions-store";
import { UNREADABLE_LIST, emptyListOf, noMailSelected } from "./mail-empty";
import { MailNotices } from "./mail-notices";
import type { PrintMode } from "./mail-printer";
import { MailListEntry, MailStore, describeSearch } from "./mail-store";
import { MailToolbar, ReplyKind } from "./mail-toolbar";
import { MessageList } from "./message-list";
import { OutboxPanel } from "./outbox-panel";
import { OutboxStore } from "./outbox-store";
import { SendUndo } from "./send-undo";
import { ComposeRequest } from "./thread-message";

function hint(label: string, id: ShortcutId) {
  return { title: withShortcut(label, id), keys: ariaShortcuts(id) };
}

/**
 * Mailansicht: Ordnerleiste, Mailliste und Lesebereich mit dem Verlauf, bei
 * Mehrfachauswahl nur mit den Aktionen. Im engen Fenster wechseln sich Liste
 * und Lesebereich ab. Mails lassen sich auf einen Ordner oder ein Label ziehen. Die
 * Tastenkürzel hängen hier, die zum Bewegen in der Liste an der Liste.
 */
@Component({
  selector: "app-mail-shell",
  imports: [
    FolderList,
    JointFolders,
    LabelList,
    MessageList,
    ConversationView,
    ComposeForm,
    OutboxPanel,
    AreaNotices,
    MailToolbar,
    MailNotices,
    EmptyState,
    Icon,
    NgTemplateOutlet,
    PaneDivider,
    StepFocus,
    UndoToast,
  ],
  hostDirectives: [PaneFrame],
  host: {
    "[class.detail-shown]": "view.detailShown()",
    "[class.choosing]": "store.multiSelection() && compose.open().length === 0",
  },
  templateUrl: "./mail-shell.html",
  styleUrls: ["../classic/panes.css", "./mail-shell.css"],
})
export class MailShell {
  protected readonly t = texts.mail;
  protected readonly list = texts.mail.list;
  protected readonly accounts = texts.accounts;
  protected readonly retry = texts.common.retry;
  protected readonly cancel = texts.common.cancel;

  protected readonly store = inject(MailStore);
  protected readonly session = inject(SessionStore);
  protected readonly compose = inject(ComposeStore);
  protected readonly outbox = inject(OutboxStore);
  protected readonly sending = inject(SendUndo);
  protected readonly actions = inject(MailActionsStore);

  protected readonly desk = inject(MailDesk);
  protected readonly navigator = inject(ClassicNavigator);

  protected readonly panes = inject(PaneStore);
  protected readonly frame = inject(PaneFrame, { self: true });
  private readonly injector = inject(Injector);

  private readonly searchField = viewChild.required<ElementRef<HTMLInputElement>>("searchField");
  private readonly folderTitle = viewChild<ElementRef<HTMLElement>>("folderTitle");
  private readonly messageList = viewChild(MessageList);
  private readonly toolbar = viewChild(MailToolbar);
  private readonly conversation = viewChild(ConversationView);
  private readonly back = viewChild<ElementRef<HTMLElement>>("back");

  /** Was im engen Fenster zu sehen ist: Liste oder Lesebereich. */
  protected readonly view = paneSwitch({
    content: () => {
      const draft = this.compose.draft();
      return draft ? `draft:${draft.id}` : this.store.selectedKey();
    },
    focusList: () => this.focusList(),
    focusDetail: () => this.back()?.nativeElement.focus(),
  });

  protected readonly describeError = describeError;
  protected readonly describeSearch = describeSearch;
  protected readonly hints = {
    new: hint(this.t.newMail, "mailNew"),
    sync: hint(this.list.sync, "mailSync"),
    search: hint(this.list.search, "mailSearch"),
  };
  protected readonly unreadable = UNREADABLE_LIST;
  /** Die Mails des Ordners ließen sich nicht lesen. */
  protected readonly listFailed = computed(
    () => !this.store.searching() && this.store.entries.error() !== undefined,
  );
  protected readonly noSelection = computed(() =>
    noMailSelected(
      this.store.listEntries()?.length === 0 || this.listFailed() || this.store.withoutFolders(),
      this.compose.canWrite(),
    ),
  );

  /** Was die leere Liste zeigt: nach Ordner, Abruf oder Suche. */
  protected readonly emptyList = computed(() => emptyListOf(this.store));

  /** Die gewählten Zeilen, für die es Aktionen gibt. */
  protected readonly actionable = computed(() =>
    this.actions.actionable(this.store.selectedEntries()),
  );

  /** Zeile im Lesebereich bei Mehrfachauswahl. */
  protected readonly selectionText = computed(() =>
    this.list.selected(this.store.selectedEntries().length),
  );

  protected openFolder(folderId: string): void {
    void this.store.selectFolder(folderId);
    this.view.showList();
  }

  protected openEntry(key: string): void {
    this.desk.dismissUndo();
    this.actions.open(key);
    this.view.showDetail();
  }

  protected print(mode: PrintMode): void {
    this.conversation()?.print(mode);
  }

  protected composeFor(request: ComposeRequest): void {
    this.compose.openFor(request.kind, request.message, request.detail);
  }

  /** Wendet eine Aktion an und nimmt den Fokus mit, bevor seine Zeile verschwindet. */
  protected act(entries: readonly MailListEntry[], action: MailAction): void {
    const list = this.messageList();
    const focused = list?.focusedKey();
    const keys = new Set(entries.map((e) => e.key));
    if (list && focused && this.actions.clearsRows(action) && keys.has(focused)) {
      const next = this.store.neighbourOutside(keys);
      if (next) {
        list.focusEntry(next.key);
      }
    }
    // Wer im engen Fenster die Liste sieht, soll dort bleiben, und ein offenes Formular auch.
    const advance =
      this.compose.open().length === 0 && (!this.frame.narrow() || this.view.detailShown());
    void this.desk.act(entries, action, { advance });
  }

  /** Öffnet sich dabei eine Mail wieder, geht ein Fokus in der Liste mit. */
  protected async undo(): Promise<void> {
    await this.desk.undo();
    const key = this.store.selectedKey();
    if (key && this.messageList()?.focusedKey()) {
      this.messageList()?.focusEntry(key);
    }
  }

  /** An der offenen Mail lassen sich Labels direkt entfernen. */
  protected readonly labelsChangeable = computed(() => {
    const entry = this.store.selectedEntry();
    return entry !== null && this.actions.canChange(entry.latest);
  });

  /** Gilt wie jede Aktion der Zeile, in einer Konversation also allen ihren Mails. */
  protected removeLabel(labelId: string): void {
    const entry = this.store.selectedEntry();
    if (entry) {
      this.act([entry], removalOf(labelId));
    }
  }

  protected actOnRow(key: string, action: MailAction): void {
    const [row] = this.entriesFor([key]);
    if (row && !(action.action === "delete" && this.askToDelete(row))) {
      this.act([row], action);
    }
  }

  /** Fragt nach, bevor ein Entwurf aus der Liste endgültig verschwindet; `false` bei allem anderen. */
  private askToDelete(row: MailListEntry): boolean {
    const asks = this.store.onlyDeletes(row.latest) && this.actions.canDeleteRow(row);
    if (asks) {
      this.desk.askToDelete(row);
    }
    return asks;
  }

  protected confirmDeletion(): void {
    const row = this.desk.confirmDeletion();
    if (row) {
      this.act([row], { action: "delete" });
    }
  }

  /** Zieht die Zeile, mit ihr die ganze Mehrfachauswahl, wenn sie dazugehört. */
  protected startDrag(key: string): void {
    const checked = this.store.checkedKeys();
    this.desk.startDrag(this.entriesFor(checked.has(key) ? checked : [key]));
  }

  protected dropOn(folderId: string): void {
    const { entries, action } = this.desk.drop(folderId);
    this.act(entries, action);
  }

  constructor() {
    syncOnOpen(this.store);
    registerShortcuts({
      mailNew: () => this.compose.openNew(),
      mailReply: () => this.composeFromThread("reply"),
      mailReplyAll: () => this.composeFromThread("replyAll"),
      mailForward: () => this.composeFromThread("forward"),
      mailPrint: () => this.conversation()?.print("paper") ?? false,
      mailArchive: () =>
        this.byKey(
          (row) => (this.actions.canArchiveRow(row) ? { action: "archive" } : null),
          (toolbar) => toolbar.archiveSelected(),
        ),
      mailDelete: () => {
        const row = this.focusedRow();
        if (row && this.askToDelete(row)) {
          return true;
        }
        return this.byKey(
          // Endgültig löscht sonst nur die Leiste, nach einer Rückfrage.
          (row) => (this.store.canTrash(row.latest) ? { action: "delete" } : null),
          (toolbar) => toolbar.deleteSelected(),
        );
      },
      mailRead: () =>
        this.byKey(
          (row) => (row.unreadCount > 0 ? { action: "markRead" } : null),
          (toolbar) => toolbar.markRead(),
        ),
      mailUnread: () =>
        this.byKey(
          () => ({ action: "markUnread" }),
          (toolbar) => toolbar.markUnread(),
        ),
      mailFlag: () =>
        this.byKey(
          (row) => ({ action: row.isFlagged ? "unflag" : "flag" }),
          (toolbar) => toolbar.toggleFlag(),
        ),
      mailMove: () =>
        this.byKey(
          () => null,
          (toolbar) => toolbar.openMove(),
        ),
      mailLabel: () =>
        this.byKey(
          () => null,
          (toolbar) => toolbar.openLabels(),
        ),
      mailUndo: () => this.sending.undoLatest(this.desk.undoStep() && (() => this.undo())),
      mailNext: () => this.openAdjacent(1),
      mailPrevious: () => this.openAdjacent(-1),
      mailSearch: () => this.focusSearch(),
      mailSync: () => void this.store.syncAll(),
      mailClearSelection: () => {
        if (this.desk.deletionQuestion()) {
          this.desk.cancelDeletion();
          return true;
        }
        if (!this.store.multiSelection()) {
          return false;
        }
        this.store.clearSelection();
        return true;
      },
    });
    // Nach Archivieren, Löschen oder Verschieben öffnet sich die nächste
    // Zeile, und die Werkzeugleiste mit dem Fokus wird neu gebaut; ebenso
    // verschwindet ein geschlossenes Formular oder „Rückgängig“. Der Fokus
    // kehrt dann in die Liste zurück.
    rescueFocus(
      () => [this.store.selectedKey(), this.compose.open().length, this.desk.undoStep(), this.sending.step(), this.desk.deletionQuestion()],
      () => {
        // Was das Suchfeld öffnet, übernimmt den Fokus erst, wenn es da ist.
        if (!this.navigator.arrival()) {
          this.focusList();
        }
      },
    );
    onArrival({
      view: this.view,
      // Eine gerade geöffnete Mail steht erst in der Liste, wenn die geladen ist.
      ready: (at) =>
        at === "list" || this.compose.open().length > 0 || this.store.selectedEntry() !== null,
      // Ein Formular holt sich den Fokus selbst.
      focus: (at) => {
        if (at === "list" || this.compose.open().length === 0) {
          this.focusList();
        }
      },
    });
  }

  /**
   * Antworten oder Weiterleiten per Kürzel: auf die neueste Mail der offenen
   * Konversation (`MailStore.answerable`), mit ihren Empfängern für „Allen antworten“.
   * Nicht, solange ein Formular offen ist.
   */
  protected composeFromThread(kind: ReplyKind): boolean {
    const possible = this.compose.open().length === 0 && !this.focusedRow();
    const message = possible ? this.store.answerable() : null;
    if (!message) {
      return false;
    }
    void this.compose.openForMessage(kind, message);
    return true;
  }

  /**
   * Kürzel für Aktionen: Gilt der Mail im Lesebereich über die Leiste. Ist
   * dort keine zu sehen, gilt es der Zeile mit dem Fokus (`null`: geht dort nicht).
   */
  private byKey(
    forRow: (row: MailListEntry) => MailAction | null,
    forToolbar: (toolbar: MailToolbar) => boolean,
  ): boolean {
    const row = this.focusedRow();
    if (row) {
      const action = row.draft || !this.actions.canChange(row.latest) ? null : forRow(row);
      if (action) {
        this.act([row], action);
      }
      return action !== null;
    }
    const toolbar = this.toolbar();
    return toolbar !== undefined && forToolbar(toolbar);
  }

  /** Zeile mit dem Fokus, solange im Lesebereich keine Mail und keine Mehrfachauswahl zu sehen ist. */
  private focusedRow(): MailListEntry | null {
    const key = this.messageList()?.focusedKey() ?? null;
    const reading =
      this.store.selectedKey() !== null && (!this.frame.narrow() || this.view.detailShown());
    if (key === null || reading || this.store.multiSelection()) {
      return null;
    }
    return this.entriesFor([key])[0] ?? null;
  }

  private entriesFor(keys: Iterable<string>): MailListEntry[] {
    const wanted = new Set(keys);
    return (this.store.listEntries() ?? []).filter((e) => wanted.has(e.key));
  }

  /** Fokus auf die gewählte Zeile, nach dem Wegräumen auf ihren Nachbarn, ohne beide auf die Überschrift der Liste. */
  private focusList(): void {
    if (this.view.detailShown()) {
      // Die Liste ist im engen Fenster verdeckt und nähme den Fokus nicht an.
      this.back()?.nativeElement.focus();
      return;
    }
    const next = this.desk.nextKey();
    const key = this.store.selectedKey() ?? (next && this.entriesFor([next]).length > 0 ? next : null);
    const list = this.messageList();
    if (key && list) {
      list.focusEntry(key);
    } else {
      this.folderTitle()?.nativeElement.focus();
    }
  }

  /** Strg+. und Strg+,: nächste bzw. vorige Zeile öffnen; ohne Wahl die erste bzw. letzte. */
  private openAdjacent(offset: 1 | -1): boolean {
    const entries = this.store.listEntries() ?? [];
    if (entries.length === 0) {
      return false;
    }
    const key = this.store.selectedKey();
    const index = key ? entries.findIndex((e) => e.key === key) : -1;
    const next =
      index === -1
        ? offset > 0
          ? 0
          : entries.length - 1
        : Math.min(Math.max(index + offset, 0), entries.length - 1);
    if (next !== index) {
      this.openEntry(entries[next].key);
    }
    return true;
  }

  /** Fokus ins Suchfeld; im engen Fenster kommt dafür erst die Liste zurück. */
  private focusSearch(): void {
    this.view.showList();
    afterNextRender(
      () => {
        const field = this.searchField().nativeElement;
        field.focus();
        field.select();
      },
      { injector: this.injector },
    );
  }
}
