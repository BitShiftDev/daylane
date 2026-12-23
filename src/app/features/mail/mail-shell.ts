import { NgTemplateOutlet } from "@angular/common";
import {
  Component,
  ElementRef,
  Injector,
  OnInit,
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
import { SessionStore } from "../account/session-store";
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
import { MailAction } from "./mail-api";
import { MailActionsStore, removes } from "./mail-actions-store";
import { NO_MAIL_SELECTED, emptyListView } from "./mail-empty";
import { MailChangesPanel } from "./mail-changes-panel";
import { MailNotices } from "./mail-notices";
import type { PrintMode } from "./mail-printer";
import { MailListEntry, MailStore } from "./mail-store";
import { MailToolbar, ReplyKind } from "./mail-toolbar";
import { MessageList } from "./message-list";
import { OutboxPanel } from "./outbox-panel";
import { OutboxStore } from "./outbox-store";
import { SendUndo } from "./send-undo";
import { ComposeRequest } from "./thread-message";

function hint(label: string, id: ShortcutId) {
  return { title: withShortcut(label, id), keys: ariaShortcuts(id) };
}

const HINTS = {
  new: hint("Neue Mail", "mailNew"),
  sync: hint("Abrufen", "mailSync"),
  search: hint("Mails durchsuchen", "mailSearch"),
};

/**
 * Mailansicht: Ordnerleiste, Mailliste und Lesebereich mit dem Verlauf, bei
 * Mehrfachauswahl nur mit den Aktionen. Im engen Fenster wechseln sich Liste
 * und Lesebereich ab. Mails lassen sich auf einen Ordner ziehen. Die
 * Tastenkürzel hängen hier, die zum Bewegen in der Liste an der Liste.
 */
@Component({
  selector: "app-mail-shell",
  imports: [
    FolderList,
    MessageList,
    ConversationView,
    ComposeForm,
    OutboxPanel,
    MailChangesPanel,
    MailToolbar,
    MailNotices,
    EmptyState,
    Icon,
    NgTemplateOutlet,
    PaneDivider,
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
export class MailShell implements OnInit {
  protected readonly store = inject(MailStore);
  protected readonly session = inject(SessionStore);
  protected readonly compose = inject(ComposeStore);
  protected readonly outbox = inject(OutboxStore);
  protected readonly sending = inject(SendUndo);
  protected readonly actions = inject(MailActionsStore);

  protected readonly desk = inject(MailDesk);
  private readonly navigator = inject(ClassicNavigator);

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
  protected readonly hints = HINTS;
  protected readonly noSelection = NO_MAIL_SELECTED;

  /** Was die leere Liste zeigt: nach Ordner oder „keine Treffer“. */
  protected readonly emptyList = computed(() =>
    emptyListView(this.store.selectedFolder(), this.store.searching()),
  );

  /** Zeile im Lesebereich bei Mehrfachauswahl. */
  protected readonly selectionText = computed(() => {
    const count = this.store.selectedEntries().length;
    return count === 1 ? "1 Eintrag ausgewählt" : `${count} Einträge ausgewählt`;
  });

  /** Ordnernamen je ID, damit Suchtreffer zeigen, wo sie liegen. */
  protected readonly folderNames = computed(
    () =>
      new Map(
        (this.store.folders.hasValue() ? this.store.folders.value() : []).map((f) => [
          f.id,
          f.name,
        ]),
      ),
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
    if (list && focused && removes(action) && keys.has(focused)) {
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

  protected actOnRow(key: string, action: MailAction): void {
    this.act(this.entriesFor([key]), action);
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
    registerShortcuts({
      mailNew: () => this.compose.openNew(),
      mailReply: () => this.composeFromThread("reply"),
      mailReplyAll: () => this.composeFromThread("replyAll"),
      mailForward: () => this.composeFromThread("forward"),
      mailPrint: () => {
        this.conversation()?.print("paper");
        return this.conversation() !== undefined;
      },
      mailArchive: () =>
        this.byKey(
          (row) =>
            this.desk.archiveId() !== null && row.latest.folderId !== this.desk.archiveId()
              ? { action: "archive" }
              : null,
          (toolbar) => toolbar.archiveSelected(),
        ),
      mailDelete: () =>
        this.byKey(
          // Endgültig löscht nur die Leiste, nach einer Rückfrage.
          (row) => (row.latest.folderId !== this.desk.trashId() ? { action: "delete" } : null),
          (toolbar) => toolbar.deleteSelected(),
        ),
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
      mailUndo: () => this.sending.undoLatest(this.desk.undoStep() && (() => this.undo())),
      mailNext: () => this.openAdjacent(1),
      mailPrevious: () => this.openAdjacent(-1),
      mailSearch: () => this.focusSearch(),
      mailSync: () => void this.store.syncAll(),
      mailClearSelection: () => {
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
      () => [this.store.selectedKey(), this.compose.open().length, this.desk.undoStep(), this.sending.step()],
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

  ngOnInit(): void {
    this.syncOnStart();
  }

  /**
   * Antworten oder Weiterleiten per Kürzel: auf die neueste Mail der offenen
   * Konversation, mit ihren Empfängern für „Allen antworten“. Nicht, solange
   * ein Formular offen ist.
   */
  protected composeFromThread(kind: ReplyKind): boolean {
    const possible = this.compose.open().length === 0 && !this.focusedRow();
    const message = possible ? this.store.threadMessages()?.at(-1) : null;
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
    forToolbar: (toolbar: MailToolbar) => boolean | void,
  ): boolean {
    const row = this.focusedRow();
    if (row) {
      const action = row.draft ? null : forRow(row);
      if (action) {
        this.act([row], action);
      }
      return action !== null;
    }
    const toolbar = this.toolbar();
    return toolbar !== undefined && forToolbar(toolbar) !== false;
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

  /** Beim Start abrufen; kehrt man aus dem Kalender zurück, genügt der Abruf im Hintergrund. */
  private syncOnStart(): void {
    if (!this.store.lastSync()) {
      void this.store.syncAll();
    }
  }
}
