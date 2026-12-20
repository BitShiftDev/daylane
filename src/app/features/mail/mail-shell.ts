import { Component, ElementRef, OnInit, computed, inject, viewChild } from "@angular/core";

import { CommandError, describeError } from "../../shared/command-error";
import { EmptyState } from "../../shared/empty-state";
import { rescueFocus } from "../../shared/focus-rescue";
import { Icon } from "../../shared/icons/icon";
import { ShortcutId, ariaShortcuts, withShortcut } from "../../shared/shortcuts/shortcut-catalog";
import { registerShortcuts } from "../../shared/shortcuts/shortcut-service";
import { SessionStore } from "../account/session-store";
import { ComposeForm } from "./compose-form";
import { ComposeStore } from "./compose-store";
import { ConversationView } from "./conversation-view";
import { FolderList } from "./folder-list";
import { ComposeKind, MailApi, MessageDetail, MessageSummary } from "./mail-api";
import { MailActionsStore } from "./mail-actions-store";
import { NO_MAIL_SELECTED, emptyListView } from "./mail-empty";
import { MailChangesPanel } from "./mail-changes-panel";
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
 * Mehrfachauswahl nur mit den Aktionen. Die Tastenkürzel für Neu,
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
    EmptyState,
    Icon,
  ],
  templateUrl: "./mail-shell.html",
  styleUrl: "./mail-shell.css",
})
export class MailShell implements OnInit {
  protected readonly store = inject(MailStore);
  protected readonly session = inject(SessionStore);
  protected readonly compose = inject(ComposeStore);
  protected readonly outbox = inject(OutboxStore);
  protected readonly actions = inject(MailActionsStore);
  private readonly api = inject(MailApi);

  private readonly searchField = viewChild.required<ElementRef<HTMLInputElement>>("searchField");
  private readonly folderTitle = viewChild<ElementRef<HTMLElement>>("folderTitle");
  private readonly messageList = viewChild(MessageList);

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

  /** Warum der Verlauf der gewählten Zeile nicht angezeigt werden kann. */
  protected readonly threadProblem = computed(() => {
    const error = this.store.threadError();
    if (!error) {
      return null;
    }
    return error.kind === "notFound" ? "Diese Mail gibt es nicht mehr." : describeError(error);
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

  protected draftProblem(error: CommandError): string {
    switch (error.kind) {
      case "network":
        return "Der Entwurf liegt nur beim Anbieter und lässt sich offline nicht öffnen.";
      case "notFound":
        return "Diesen Entwurf gibt es nicht mehr.";
      default:
        return describeError(error);
    }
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
    void this.detailOf(message).then((detail) => this.compose.openFor(kind, message, detail));
    return true;
  }

  /** Empfänger und Text; offline ohne gespeicherten Text antwortet man ohne sie. */
  private async detailOf(message: MessageSummary): Promise<MessageDetail | null> {
    try {
      return await this.api.messageDetail(message.id);
    } catch {
      return null;
    }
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
      this.actions.open(entries[next].key);
    }
    return true;
  }

  private focusSearch(): void {
    const field = this.searchField().nativeElement;
    field.focus();
    field.select();
  }

  /** Beim Start abrufen; kehrt man aus dem Kalender zurück, genügt der Abruf im Hintergrund. */
  private syncOnStart(): void {
    if (!this.store.lastSync()) {
      void this.store.syncAll();
    }
  }
}
