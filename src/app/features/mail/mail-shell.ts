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
import { PaneDivider } from "../classic/pane-divider";
import { PaneFrame, paneSwitch } from "../classic/pane-frame";
import { PaneStore } from "../classic/pane-store";
import { ComposeForm } from "./compose-form";
import { ComposeStore } from "./compose-store";
import { ConversationView } from "./conversation-view";
import { FolderList } from "./folder-list";
import { ComposeKind } from "./mail-api";
import { MailActionsStore } from "./mail-actions-store";
import { NO_MAIL_SELECTED, emptyListView } from "./mail-empty";
import { MailChangesPanel } from "./mail-changes-panel";
import { MailNotices } from "./mail-notices";
import { MailStore } from "./mail-store";
import { MailToolbar } from "./mail-toolbar";
import { MessageList } from "./message-list";
import { OutboxPanel } from "./outbox-panel";
import { OutboxStore } from "./outbox-store";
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
 * und Lesebereich ab. Die Tastenkürzel für Neu,
 * Antworten, Weiterleiten, Blättern, Suche und Abruf hängen hier, die für
 * Aktionen an der Werkzeugleiste, die für die Liste an der Liste.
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
  protected readonly actions = inject(MailActionsStore);

  protected readonly panes = inject(PaneStore);
  protected readonly frame = inject(PaneFrame, { self: true });
  private readonly injector = inject(Injector);

  private readonly searchField = viewChild.required<ElementRef<HTMLInputElement>>("searchField");
  private readonly folderTitle = viewChild<ElementRef<HTMLElement>>("folderTitle");
  private readonly messageList = viewChild(MessageList);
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
    this.actions.open(key);
    this.view.showDetail();
  }

  protected composeFor(request: ComposeRequest): void {
    this.compose.openFor(request.kind, request.message, request.detail);
  }

  constructor() {
    registerShortcuts({
      mailNew: () => this.compose.openNew(),
      mailReply: () => this.composeFromThread("reply"),
      mailReplyAll: () => this.composeFromThread("replyAll"),
      mailForward: () => this.composeFromThread("forward"),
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
    // verschwindet ein geschlossenes Formular. Der Fokus kehrt dann in die
    // Liste zurück.
    rescueFocus(
      () => [this.store.selectedKey(), this.compose.open().length],
      () => this.focusList(),
    );
  }

  ngOnInit(): void {
    this.syncOnStart();
  }

  /**
   * Antworten oder Weiterleiten per Kürzel: auf die neueste Mail der offenen
   * Konversation, mit ihren Empfängern für „Allen antworten“. Nicht, solange
   * ein Formular offen ist.
   */
  private composeFromThread(kind: Exclude<ComposeKind, "new">): boolean {
    const message = this.compose.open().length === 0 ? this.store.threadMessages()?.at(-1) : null;
    if (!message) {
      return false;
    }
    void this.compose.openForMessage(kind, message);
    return true;
  }

  /** Fokus auf die gewählte Zeile, ohne sie auf die Überschrift der Liste. */
  private focusList(): void {
    const key = this.store.selectedKey();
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
