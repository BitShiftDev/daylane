import { Menu, MenuItem, MenuTrigger } from "@angular/aria/menu";
import {
  Component,
  Injector,
  afterNextRender,
  computed,
  inject,
  input,
  linkedSignal,
  output,
  viewChild,
} from "@angular/core";

import { Icon } from "../../shared/icons/icon";
import { IconName } from "../../shared/icons/icons";
import { StepFocus } from "../../shared/step-focus";
import { ShortcutId, ariaShortcuts, shortcutLabel, withShortcut } from "../../shared/shortcuts/shortcut-catalog";
import { texts } from "../../texts/texts";
import { RuleStarter } from "../rules/rule-starter";
import { trashName } from "./folder-names";
import { LabelPicker } from "./label-picker";
import { MailActionsStore } from "./mail-actions-store";
import { ComposeKind, MailAction } from "./mail-api";
import type { PrintMode } from "./mail-printer";
import { MailListEntry, MailStore } from "./mail-store";

/** `title` und `aria-keyshortcuts` eines Knopfs, der auch ein Kürzel hat. */
function hint(label: string, id: ShortcutId) {
  return { title: withShortcut(label, id), keys: ariaShortcuts(id) };
}

export type ReplyKind = Exclude<ComposeKind, "new">;

/** Unterscheidet im Menü Zielordner und Labels von den übrigen Einträgen. */
const FOLDER_PREFIX = "folder:";

/** Eintrag im Menü „Mehr“. */
type MenuChoice = "replyAll" | "forward" | "move" | "labels" | "read" | "flag" | "rule" | "print" | "pdf";

interface MenuEntry {
  id: MenuChoice;
  label: string;
  icon: IconName;
  key?: ShortcutId;
}

/**
 * Die eine Aktionsleiste über dem Lesebereich: Antworten, Archivieren und
 * Löschen, alles Seltenere unter „Mehr“, für eine Zeile oder eine
 * Mehrfachauswahl (dann ohne Antworten). Sie bietet nur an, was dort geht. In „Gelöschte Elemente“ wird endgültig
 * gelöscht, erst nach einer Rückfrage, ebenso Entwürfe, für die es keinen Papierkorb gibt. Die Tastenkürzel hängen an `MailShell`,
 * weil sie auch für die Zeile mit dem Fokus gelten.
 */
@Component({
  selector: "app-mail-toolbar",
  imports: [Icon, LabelPicker, StepFocus, Menu, MenuItem, MenuTrigger],
  templateUrl: "./mail-toolbar.html",
  styleUrl: "./mail-toolbar.css",
})
export class MailToolbar {
  protected readonly t = texts.mail.actions;
  protected readonly question = texts.mail.deleteForever;
  protected readonly labelTexts = texts.mail.labels;
  protected readonly cancel = texts.common.cancel;
  protected readonly hints = {
    reply: hint(this.t.reply, "mailReply"),
    archive: hint(this.t.archive, "mailArchive"),
    delete: hint(this.t.delete, "mailDelete"),
  };

  private readonly injector = inject(Injector);
  private readonly rules = inject(RuleStarter);
  private readonly mail = inject(MailStore);
  private readonly actions = inject(MailActionsStore);

  /** Gewählte Zeilen der Mailliste, mindestens eine. */
  readonly entries = input.required<MailListEntry[]>();
  /** Die Zeilen lassen sich ändern (`MailActionsStore.canChange`). */
  readonly changeable = input(true);
  /** Es gibt eine Mail, auf die man antworten kann. */
  readonly replyable = input(false);
  /** Es gibt eine Mail, deren Text sich drucken lässt. */
  readonly printable = input(false);
  readonly acted = output<MailAction>();
  readonly replied = output<ReplyKind>();
  readonly printed = output<PrintMode>();

  private readonly trigger = viewChild(MenuTrigger);
  private readonly menu = viewChild(Menu);

  /** Nach einem Abruf sind es neue Objekte, aber dieselben Zeilen. */
  private readonly rowKeys = computed(() => this.entries().map((e) => e.key).join("\n"));

  /** Rückfrage vor dem endgültigen Löschen; eine andere Auswahl hebt sie auf. */
  protected readonly confirming = linkedSignal({
    source: this.rowKeys,
    computation: () => false,
  });

  protected readonly label = computed(() => this.t.forSelection(this.entries().length));

  /** „Löschen“ löscht mindestens eine Zeile endgültig. */
  protected readonly forever = computed(() => this.actions.deletesForever(this.entries()));
  protected readonly archive = computed(
    () => this.changeable() && this.actions.canArchive(this.entries()),
  );
  protected readonly deletable = computed(() => this.actions.canDelete(this.entries()));

  protected readonly unread = computed(() => this.entries().some((e) => e.unreadCount > 0));
  protected readonly flagged = computed(() => this.entries().every((e) => e.isFlagged));

  /** Zielordner als Baum, eingerückt nach Tiefe; `null`, wenn sich hier nichts verschieben lässt. */
  protected readonly targets = computed(() =>
    this.changeable() ? this.actions.moveTargets(this.entries()) : null,
  );

  /** Labels darunter, in die sich verschieben lässt; leer, wo es keine gibt. */
  protected readonly labelTargets = computed(() => this.actions.labelTargets(this.entries()));
  private readonly takesLabels = computed(
    () => this.changeable() && this.actions.labelAccount(this.entries()) !== null,
  );
  /** Die Auswahl der Labels ist offen; andere Zeilen schließen sie. */
  protected readonly choosingLabels = linkedSignal({
    source: this.rowKeys,
    computation: () => false,
  });

  protected readonly confirmText = computed(() =>
    questionFor(this.mail, this.actions.concerned(this.entries(), { action: "delete" })),
  );

  /** Statt „Mehr“ stehen im Menü die Zielordner; nach dem Schließen gilt wieder „Mehr“. */
  protected readonly choosingFolder = linkedSignal<boolean, boolean>({
    source: () => this.trigger()?.expanded() ?? false,
    computation: (expanded, previous) => expanded && (previous?.value ?? false),
  });

  private readonly markEntries = computed<MenuEntry[]>(() => [
    this.unread()
      ? { id: "read", label: this.t.markRead, icon: "mail-open", key: "mailRead" }
      : { id: "read", label: this.t.markUnread, icon: "mail", key: "mailUnread" },
    {
      id: "flag",
      label: this.flagged() ? this.t.unflag : this.t.flag,
      icon: "flag",
      key: "mailFlag",
    },
  ]);

  protected readonly menuEntries = computed<MenuEntry[]>(() => [
    ...(this.replyable()
      ? ([
          { id: "replyAll", label: this.t.replyAll, icon: "reply-all", key: "mailReplyAll" },
          { id: "forward", label: this.t.forward, icon: "forward", key: "mailForward" },
        ] as const)
      : []),
    ...(this.targets()
      ? ([
          { id: "move", label: this.t.move, icon: "folder-move", key: "mailMove" },
        ] as const)
      : []),
    ...(this.takesLabels()
      ? ([{ id: "labels", label: this.t.labels, icon: "label", key: "mailLabel" }] as const)
      : []),
    ...(this.changeable() ? this.markEntries() : []),
    ...(this.ruleSource()
      ? ([{ id: "rule", label: this.t.rule, icon: "settings" }] as const)
      : []),
    ...(this.printable()
      ? ([
          { id: "print", label: this.t.printDialog, icon: "print", key: "mailPrint" },
          { id: "pdf", label: this.t.savePdf, icon: "pdf" },
        ] as const)
      : []),
  ]);

  /** Die eine Mail, aus der sich eine Regel machen lässt. */
  private readonly ruleSource = computed(() => {
    const [entry, ...more] = this.entries();
    return entry && more.length === 0 && this.rules.offeredFor(entry.latest) ? entry.latest : null;
  });

  protected readonly keyLabel = shortcutLabel;

  /** `false`, wenn es hier nichts zu archivieren gibt. */
  archiveSelected(): boolean {
    if (!this.archive()) {
      return false;
    }
    this.acted.emit({ action: "archive" });
    return true;
  }

  /** Löscht, endgültig erst nach der Rückfrage; ihren Fokus setzt `dlStep`. `false`, wo es nicht geht. */
  deleteSelected(): boolean {
    if (!this.deletable()) {
      return false;
    }
    if (this.forever()) {
      this.confirming.set(true);
      return true;
    }
    return this.act({ action: "delete" });
  }

  markRead(): boolean {
    if (this.unread()) {
      return this.act({ action: "markRead" });
    }
    return this.changeable();
  }

  markUnread(): boolean {
    return this.act({ action: "markUnread" });
  }

  toggleFlag(): boolean {
    return this.act({ action: this.flagged() ? "unflag" : "flag" });
  }

  /** `false`, wenn sich hier nichts ändern lässt. */
  private act(action: MailAction): boolean {
    if (!this.changeable()) {
      return false;
    }
    this.acted.emit(action);
    return true;
  }

  /** Öffnet das Menü mit den Zielordnern. */
  openMove(): boolean {
    if (!this.targets()) {
      return false;
    }
    this.choosingFolder.set(true);
    // Erst müssen die Ordner im Menü stehen; es fokussiert beim Öffnen den ersten.
    afterNextRender(
      () => {
        this.trigger()?.open();
        this.ignoreRestingPointer();
      },
      { injector: this.injector },
    );
    return true;
  }

  /** Öffnet die Auswahl der Labels; `false`, wo es keine geben kann. */
  openLabels(): boolean {
    if (!this.takesLabels()) {
      return false;
    }
    // Ein eben geschlossenes Menü gibt erst noch den Fokus an seinen Knopf zurück.
    afterNextRender(() => this.choosingLabels.set(true), { injector: this.injector });
    return true;
  }

  /**
   * Geht das Menü unter dem ruhenden Mauszeiger auf, nähme es sonst den Ordner
   * darunter statt des ersten, und Enter verschöbe dorthin.
   */
  private ignoreRestingPointer(): void {
    const element = this.menu()?.element;
    if (!element) {
      return;
    }
    element.style.pointerEvents = "none";
    element.ownerDocument.addEventListener(
      "pointermove",
      () => (element.style.pointerEvents = ""),
      { once: true },
    );
  }

  protected choose(value: string | undefined): void {
    if (value?.startsWith(FOLDER_PREFIX)) {
      const target = value.slice(FOLDER_PREFIX.length);
      this.acted.emit(this.actions.moveTo(this.entries(), target));
      return;
    }
    switch (value as MenuChoice | undefined) {
      case "replyAll":
        this.replied.emit("replyAll");
        break;
      case "forward":
        this.replied.emit("forward");
        break;
      case "move":
        this.openMove();
        break;
      case "labels":
        this.openLabels();
        break;
      case "read":
        this.acted.emit({ action: this.unread() ? "markRead" : "markUnread" });
        break;
      case "flag":
        this.toggleFlag();
        break;
      case "print":
        this.printed.emit("paper");
        break;
      case "pdf":
        this.printed.emit("pdf");
        break;
      case "rule": {
        const message = this.ruleSource();
        if (message) {
          void this.rules.fromMail(message);
        }
        break;
      }
    }
  }

  protected folderValue(id: string): string {
    return FOLDER_PREFIX + id;
  }

  protected confirmDelete(): void {
    this.confirming.set(false);
    this.acted.emit({ action: "delete" });
  }
}

/** Rückfrage vor dem endgültigen Löschen von `entries`. */
export function questionFor(mail: MailStore, entries: readonly MailListEntry[]): string {
  if (entries.length === 1 && mail.onlyDeletes(entries[0].latest)) {
    return texts.mail.deleteForever.draft;
  }
  return deleteQuestion(
    entries,
    entries.some((e) => mail.canTrash(e.latest)),
    trashName(mail.foldersFor(entries)),
  );
}

/**
 * Die Frage zu Mails; `mixed`, wenn nicht alle Zeilen in „Gelöschte Elemente“ stehen, und
 * `trash`, wie der Ordner dort heißt (`trashName`).
 */
export function deleteQuestion(
  entries: readonly MailListEntry[],
  mixed: boolean,
  trash: string,
): string {
  const t = texts.mail.deleteForever;
  if (entries.length > 1) {
    return mixed ? t.mixed(entries.length, trash) : t.entries(entries.length);
  }
  return entries[0]?.messageCount > 1 ? t.conversation(trash) : t.message;
}
