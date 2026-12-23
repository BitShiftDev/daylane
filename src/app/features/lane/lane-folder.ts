import {
  Component,
  ElementRef,
  computed,
  effect,
  inject,
  untracked,
  viewChild,
} from "@angular/core";

import { describeError } from "../../shared/command-error";
import { EmptyState } from "../../shared/empty-state";
import { rescueFocus } from "../../shared/focus-rescue";
import { Icon } from "../../shared/icons/icon";
import { ShortcutId, ariaShortcuts, withShortcut } from "../../shared/shortcuts/shortcut-catalog";
import { registerShortcuts } from "../../shared/shortcuts/shortcut-service";
import { StepFocus } from "../../shared/step-focus";
import { ComposeForm } from "../mail/compose-form";
import { ComposeStore } from "../mail/compose-store";
import { FolderList } from "../mail/folder-list";
import { ComposeKind, MailAction } from "../mail/mail-api";
import { emptyListView } from "../mail/mail-empty";
import { MailListEntry, MailStore } from "../mail/mail-store";
import { SendUndo } from "../mail/send-undo";
import { ArrivedGroup } from "./arrived-group";
import { FolderStore } from "./folder-store";
import { LaneMailActions } from "./lane-mail-actions";
import { LaneNotices } from "./lane-notices";
import { LaneReader, inlineDrafts } from "./lane-reader";
import { RowKeys } from "./row-keys";
import { UndoToast } from "./undo-toast";

function hint(label: string, id: ShortcutId) {
  return { title: withShortcut(label, id), keys: ariaShortcuts(id) };
}

const HINTS = {
  new: hint("Neue Mail", "mailNew"),
  sync: hint("Abrufen", "mailSync"),
  back: hint("Zurück", "mailClearSelection"),
};

/**
 * Ein Ordner oder die Treffer der Suche: links der Ordnerbaum, daneben die
 * Mails über die ganze Breite. Eine geöffnete Mail nimmt wie in „Angekommen“
 * den Platz von beidem ein.
 */
@Component({
  selector: "app-lane-folder",
  imports: [
    ArrivedGroup,
    ComposeForm,
    EmptyState,
    FolderList,
    Icon,
    LaneMailActions,
    LaneNotices,
    LaneReader,
    StepFocus,
    UndoToast,
  ],
  templateUrl: "./lane-folder.html",
  styleUrls: ["./lane-page.css", "./lane-folder.css"],
})
export class LaneFolder {
  protected readonly store = inject(FolderStore);
  protected readonly mail = inject(MailStore);
  protected readonly compose = inject(ComposeStore);
  protected readonly sending = inject(SendUndo);
  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;
  private readonly keys = new RowKeys(this.host, this.store.selection);

  private readonly title = viewChild<ElementRef<HTMLElement>>("title");
  private readonly reader = viewChild(LaneReader);
  private readonly actionBar = viewChild(LaneMailActions);

  protected readonly hints = HINTS;

  protected readonly folderList = computed(() =>
    this.mail.folders.hasValue() ? this.mail.folders.value() : [],
  );
  /** Bei Treffern steht an jeder Zeile, in welchem Ordner sie liegt. */
  protected readonly folderNames = computed(() =>
    this.mail.searching() ? new Map(this.folderList().map((f) => [f.id, f.name])) : null,
  );
  protected readonly heading = computed(() =>
    this.mail.searching() ? `Suche: „${this.mail.query()}“` : (this.mail.selectedFolder()?.name ?? "Mail"),
  );
  protected readonly status = computed(() => {
    const search = this.mail.searchStatus();
    if (!search) {
      return null;
    }
    if (!search.done) {
      return "Lokale Treffer; suche auch beim Anbieter …";
    }
    return search.serverError
      ? `Nur lokal gesucht: ${describeError(search.serverError)}`
      : `${this.store.entries()?.length ?? 0} Treffer in allen Ordnern`;
  });
  protected readonly empty = computed(() =>
    emptyListView(this.mail.selectedFolder(), this.mail.searching()),
  );

  private readonly inline = inlineDrafts();
  /** Neue Mail oder ein Entwurf; das Formular nimmt die ganze Fläche. */
  protected readonly fullDrafts = computed(() =>
    this.inline().length > 0 ? [] : this.compose.open(),
  );
  private readonly reading = computed(
    () => this.mail.selectedKey() !== null || this.compose.draft() !== null,
  );
  /** Worauf die Aktionen wirken: die offene Mail oder die ausgewählten. */
  protected readonly opened = computed(() => {
    const entry = this.mail.selectedEntry();
    return entry ? [entry] : [];
  });
  protected readonly selected = computed(() =>
    this.reading() ? [] : this.store.selection.entries(),
  );

  constructor() {
    registerShortcuts({
      ...this.keys.handlers(),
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
      mailPrint: () => this.reader()?.print() ?? false,
      mailNext: () => this.store.openAdjacent(1),
      mailPrevious: () => this.store.openAdjacent(-1),
      mailSync: () => void this.mail.syncAll(),
      mailArchive: () => this.applyToTargets(() => ({ action: "archive" })),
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
      mailClearSelection: () => this.stepBack(),
      mailUndo: () =>
        this.sending.undoLatest(this.store.undoStep() && (() => this.store.undo())),
    });
    // Eine Mail und ein anderer Ordner beginnen oben, auch wenn die Liste gescrollt war.
    effect(() => {
      this.mail.selectedFolderId();
      if (this.mail.selectedKey() || this.fullDrafts().length > 0 || this.mail.query()) {
        untracked(() => (this.host.scrollTop = 0));
      }
    });
    rescueFocus(
      () => [
        this.mail.selectedFolderId(),
        this.mail.selectedKey(),
        this.mail.query(),
        this.compose.open().length,
        this.store.moves(),
        this.store.undoStep(),
        this.sending.step(),
        this.store.deleteQuestion(),
        this.selected().length > 0,
      ],
      () => this.restoreFocus(),
      () => true,
    );
  }

  protected selectionText(count: number): string {
    return count === 1 ? "1 Mail ausgewählt" : `${count} Mails ausgewählt`;
  }

  /** Esc: erst die Rückfrage, dann die Mail, die Auswahl und zuletzt die Suche schließen. */
  private stepBack(): boolean {
    if (this.compose.draft()) {
      return false;
    }
    if (this.store.deleteQuestion()) {
      this.store.cancelDelete();
    } else if (this.mail.selectedKey()) {
      this.store.close();
    } else if (this.store.selection.checked().size > 0) {
      this.store.selection.clear();
    } else if (this.mail.searching()) {
      this.mail.clearSearch();
    } else {
      return false;
    }
    return true;
  }

  private reply(kind: Exclude<ComposeKind, "new">): boolean {
    const message = this.compose.draft() ? null : this.mail.threadMessages()?.at(-1);
    if (!message || !this.mail.selectedKey()) {
      return false;
    }
    void this.compose.openForMessage(kind, message);
    return true;
  }

  /** Ein Kürzel wirkt auf die offene Mail, sonst die Auswahl, sonst die Zeile mit dem Fokus. */
  private applyToTargets(action: (entries: MailListEntry[]) => MailAction): boolean {
    let entries: MailListEntry[] = [];
    if (this.mail.selectedKey()) {
      entries = this.opened();
    } else if (this.selected().length > 0) {
      entries = this.selected();
    } else {
      const key = this.keys.focusedKey();
      entries = this.store.rows().filter((e) => e.key === key);
    }
    if (this.compose.draft() || entries.length === 0) {
      return false;
    }
    void this.store.apply(entries, action(entries));
    return true;
  }

  private restoreFocus(): void {
    if (this.compose.draft()) {
      return;
    }
    const reader = this.reader();
    if (reader) {
      reader.focus();
    } else if (!this.keys.focus(this.store.selection.active())) {
      this.title()?.nativeElement.focus({ preventScroll: true });
    }
  }
}
