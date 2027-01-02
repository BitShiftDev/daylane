import {
  Component,
  ElementRef,
  computed,
  effect,
  inject,
  untracked,
  viewChild,
} from "@angular/core";

import { EmptyState } from "../../shared/empty-state";
import { rescueFocus } from "../../shared/focus-rescue";
import { Icon } from "../../shared/icons/icon";
import { registerShortcuts } from "../../shared/shortcuts/shortcut-service";
import { StepFocus } from "../../shared/step-focus";
import { texts } from "../../texts/texts";
import { SessionStore } from "../account/session-store";
import { ComposeForm } from "../mail/compose-form";
import { ComposeStore } from "../mail/compose-store";
import { FolderList } from "../mail/folder-list";
import { JointFolders } from "../mail/joint-folders";
import { LabelList } from "../mail/label-list";
import { ComposeKind, MailAction } from "../mail/mail-api";
import { UNREADABLE_LIST, emptyListOf } from "../mail/mail-empty";
import { MailActionsStore, removalOf } from "../mail/mail-actions-store";
import { MailListEntry, MailStore, describeSearch } from "../mail/mail-store";
import { SendUndo } from "../mail/send-undo";
import { ArrivedGroup } from "./arrived-group";
import { FolderStore } from "./folder-store";
import { LaneMailActions } from "./lane-mail-actions";
import { LaneNotices } from "./lane-notices";
import { LaneReader, inlineDrafts } from "./lane-reader";
import { mailHints } from "./mail-hints";
import { RowKeys } from "./row-keys";
import { UndoToast } from "./undo-toast";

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
    JointFolders,
    LabelList,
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
  protected readonly t = texts.lane.arrived;
  protected readonly mailTexts = texts.mail;
  protected readonly common = texts.common;

  protected readonly store = inject(FolderStore);
  protected readonly mail = inject(MailStore);
  protected readonly actions = inject(MailActionsStore);
  protected readonly session = inject(SessionStore);
  protected readonly compose = inject(ComposeStore);
  protected readonly sending = inject(SendUndo);
  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;
  private readonly keys = new RowKeys(this.host, this.store.selection);

  private readonly title = viewChild<ElementRef<HTMLElement>>("title");
  private readonly reader = viewChild(LaneReader);
  private readonly actionBar = viewChild(LaneMailActions);

  protected readonly hints = mailHints();
  /** Entfernt ein Label von der offenen Mail. */
  protected readonly removal = removalOf;

  protected readonly heading = computed(() =>
    this.mail.searching()
      ? this.mailTexts.list.searchTitle(this.mail.query())
      : (this.mail.selectedFolder()?.name ?? this.mailTexts.title),
  );
  protected readonly status = computed(() => {
    const search = this.mail.searchStatus();
    if (!search) {
      return null;
    }
    if (!search.done) {
      return this.mailTexts.results.searching;
    }
    return describeSearch(search, this.store.entries()?.length ?? 0);
  });
  protected readonly empty = computed(() => emptyListOf(this.mail));
  protected readonly unreadable = UNREADABLE_LIST;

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
  /** Dasselbe ohne Mails, die sich nur ansehen lassen. */
  protected readonly openedActionable = computed(() => this.actions.actionable(this.opened()));
  protected readonly selectedActionable = computed(() => this.actions.actionable(this.selected()));
  protected readonly openedChangeable = computed(() => this.actions.changeable(this.opened()));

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
      mailMove: () => this.actionBar()?.openMove() ?? false,
      mailLabel: () => this.actionBar()?.openLabels() ?? false,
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

  /** Zeigt nur dieses Konto, gleich mit seinen Ordnern. */
  protected showAccount(accountId: string): void {
    this.session.show(accountId);
    this.store.show();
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
    const message = this.compose.draft() ? null : this.mail.answerable();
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
    entries = this.actions.actionable(entries);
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
