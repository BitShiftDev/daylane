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
import { EmptyState, EmptyView } from "../../shared/empty-state";
import { rescueFocus } from "../../shared/focus-rescue";
import { Icon } from "../../shared/icons/icon";
import { registerShortcuts } from "../../shared/shortcuts/shortcut-service";
import { StepFocus } from "../../shared/step-focus";
import { texts } from "../../texts/texts";
import { SessionStore } from "../account/session-store";
import { syncOnOpen } from "../account/sync-on-open";
import { ComposeForm } from "../mail/compose-form";
import { ComposeStore } from "../mail/compose-store";
import { moveTargets } from "../mail/folder-tree";
import { ComposeKind, MailAction } from "../mail/mail-api";
import { UNREADABLE_LIST, emptyListOf } from "../mail/mail-empty";
import { MailActionsStore, removalOf } from "../mail/mail-actions-store";
import { MailListEntry, MailStore } from "../mail/mail-store";
import { SendUndo } from "../mail/send-undo";
import { SettingsStore } from "../settings/settings-store";
import { emptyArrivedView } from "./arrived-empty";
import { ArrivedGroup } from "./arrived-group";
import { ArrivedStore } from "./arrived-store";
import { LaneIntro } from "./lane-intro";
import { LaneMailActions } from "./lane-mail-actions";
import { FolderStore } from "./folder-store";
import { FreeSlots } from "./free-slots";
import { LaneNavigator } from "./lane-navigator";
import { LaneNotices } from "./lane-notices";
import { LaneReader, inlineDrafts } from "./lane-reader";
import { LaneToday } from "./lane-today";
import { mailHints } from "./mail-hints";
import { PlanPanel } from "./plan-panel";
import { PlanStore } from "./plan-store";
import { RowKeys } from "./row-keys";
import { UndoToast } from "./undo-toast";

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
    EmptyState,
    Icon,
    LaneIntro,
    LaneMailActions,
    LaneNotices,
    LaneReader,
    LaneToday,
    PlanPanel,
    StepFocus,
    UndoToast,
  ],
  templateUrl: "./arrived.html",
  styleUrls: ["./lane-page.css", "./arrived.css"],
  host: { "[class.reading]": "reading()" },
})
export class Arrived {
  protected readonly t = texts.lane.arrived;
  protected readonly goneText = texts.lane.reader.goneFromInbox;
  protected readonly mailTexts = texts.mail;
  protected readonly common = texts.common;

  private readonly navigator = inject(LaneNavigator);
  private readonly session = inject(SessionStore);
  protected readonly store = inject(ArrivedStore);
  protected readonly mail = inject(MailStore);
  protected readonly actions = inject(MailActionsStore);
  protected readonly compose = inject(ComposeStore);
  protected readonly sending = inject(SendUndo);
  protected readonly slots = inject(FreeSlots);
  protected readonly folders = inject(FolderStore);
  private readonly settings = inject(SettingsStore);
  private readonly plans = inject(PlanStore);
  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;
  private readonly keys = new RowKeys(this.host, this.store.selection);

  private readonly title = viewChild<ElementRef<HTMLElement>>("title");
  private readonly reader = viewChild(LaneReader);
  private readonly actionBar = viewChild(LaneMailActions);

  protected readonly hints = mailHints();
  /** Entfernt ein Label von der offenen Mail. */
  protected readonly removal = removalOf;
  protected readonly describeError = describeError;

  /** Wohin Erledigtes im Konto ohne Archivordner kann. */
  protected readonly doneTargets = computed(() => {
    const pending = this.store.pendingDone();
    return pending
      ? moveTargets(this.mail.foldersOf(pending.accountId), pending.entries[0].latest.folderId)
      : [];
  });
  /** Name des Kontos, nach dessen Ordner gefragt wird; `null`, solange nur eines zu sehen ist. */
  protected readonly pendingAccount = computed(() => {
    const pending = this.store.pendingDone();
    return pending && this.session.shownName(pending.accountId);
  });
  protected readonly unreadable = UNREADABLE_LIST;
  protected readonly showIntro = computed(() => !this.settings.settings().general.introSeen);
  protected readonly emptyView = computed<EmptyView>(() => {
    const waiting = this.store.incomplete() && this.mail.error() === null;
    const state = waiting ? "loading" : this.mail.syncState();
    const view = emptyArrivedView(state, this.plans.active().size);
    // In der Einführung darüber winkt Dayli schon.
    return this.showIntro() ? { ...view, pose: undefined } : view;
  });

  /** Vor dem ersten Abruf gibt es keinen Posteingang, den „Angekommen“ zeigen könnte. */
  protected readonly beforeMail = computed(() => emptyListOf(this.mail));

  /** Ausgewählte Mails, die sich ändern lassen. */
  protected readonly changeable = computed(() =>
    this.actions.changeable(this.store.selection.entries()),
  );

  protected planKey(entry: MailListEntry): string {
    return this.plans.keyOf(entry.latest);
  }

  /** Die offene Mail als Liste mit höchstens einem Eintrag, für die Aktionen. */
  protected readonly opened = computed(() => {
    const entry = this.mail.selectedEntry();
    return entry ? [entry] : [];
  });

  private readonly inlineDrafts = inlineDrafts();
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
    () => this.store.selection.entries().length > 0 && !this.reading(),
  );
  constructor() {
    syncOnOpen(this.mail);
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
      mailPrint: () => this.reader()?.print() ?? false,
      mailNext: () => this.store.openAdjacent(1),
      mailPrevious: () => this.store.openAdjacent(-1),
      mailSync: () => void this.mail.syncAll(),
      mailArchive: () => this.withTargets((entries) => this.store.done(entries)),
      mailDelete: () => this.applyToTargets(() => ({ action: "delete" })),
      mailRead: () => this.applyToTargets(() => ({ action: "markRead" })),
      mailUnread: () => this.applyToTargets(() => ({ action: "markUnread" })),
      mailFlag: () =>
        this.applyToTargets((entries) => ({
          action: entries.every((e) => e.isFlagged) ? "unflag" : "flag",
        })),
      mailMove: () => this.actionBar()?.openMove() ?? false,
      mailLabel: () => this.actionBar()?.openLabels() ?? false,
      ...this.keys.handlers(),
      mailClearSelection: () => {
        // Ein Formular schließt man mit seinem eigenen Knopf.
        if (this.compose.draft()) {
          return false;
        }
        if (this.mail.selectedKey()) {
          this.store.close();
          return true;
        }
        if (this.store.selection.checked().size === 0) {
          return false;
        }
        this.store.selection.clear();
        return true;
      },
      mailUndo: () =>
        this.sending.undoLatest(this.store.undoStep() && (() => this.store.undo())),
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
        this.sending.step(),
        this.selecting(),
        this.settings.settings().general.introSeen,
      ],
      () => this.restoreFocus(),
      () => this.navigator.takeReturn() || this.mail.selectedKey() !== null,
    );
  }

  protected find(key: string): MailListEntry[] {
    return this.store.order().filter((e) => e.key === key);
  }

  protected isPersons(entries: readonly MailListEntry[]): boolean {
    return entries.every((e) => this.store.isPerson(e));
  }

  protected allDone(entries: MailListEntry[]): void {
    void this.store.done(entries);
  }

  /** Die Antwort ist unterwegs; mit „erledigen“ räumt sie auch die Mail weg. */
  protected async replySent(done: boolean): Promise<void> {
    const entries = this.opened();
    if (done && entries.length > 0) {
      this.compose.close();
      // In der Bedenkzeit steht zum Senden eine eigene Meldung da.
      const waiting = this.sending.step() !== null;
      await this.store.done(entries, waiting ? null : this.t.replySent);
      this.sending.reclaimShortcut();
    }
  }

  private reply(kind: Exclude<ComposeKind, "new">): boolean {
    const message = this.compose.draft() ? null : this.mail.threadMessages()?.at(-1);
    if (!message || !this.mail.selectedKey() || !this.compose.canAnswer(message)) {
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
    const selected = this.store.selection.entries();
    return selected.length > 0 ? selected : this.find(this.keys.focusedKey() ?? "");
  }

  private withTargets(run: (entries: MailListEntry[]) => Promise<void>): boolean {
    const entries = this.actions.changeable(this.targets());
    if (entries.length === 0) {
      return false;
    }
    void run(entries);
    return true;
  }

  private applyToTargets(action: (entries: MailListEntry[]) => MailAction): boolean {
    return this.withTargets((entries) => this.store.apply(entries, action(entries)));
  }

  /** Nach dem Schließen einer eingeplanten Mail zurück zu ihrem Zettel. */
  private focusSlip(): boolean {
    const id = this.store.plannedId(this.store.selection.active());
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
    const reader = this.reader();
    if (reader) {
      reader.focus();
    } else if (!this.keys.focus(this.store.selection.active()) && !this.focusSlip()) {
      this.title()?.nativeElement.focus({ preventScroll: true });
    }
  }
}
