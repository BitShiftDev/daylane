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
import { RuleStarter } from "../rules/rule-starter";
import { moveTargets } from "./folder-tree";
import { byPlace } from "./mail-actions-store";
import { ComposeKind, MailAction } from "./mail-api";
import type { PrintMode } from "./mail-printer";
import { MailListEntry, OwnedFolder } from "./mail-store";

/** `title` und `aria-keyshortcuts` eines Knopfs, der auch ein Kürzel hat. */
function hint(label: string, id: ShortcutId) {
  return { title: withShortcut(label, id), keys: ariaShortcuts(id) };
}

const HINTS = {
  reply: hint("Antworten", "mailReply"),
  archive: hint("Archivieren", "mailArchive"),
  delete: hint("Löschen", "mailDelete"),
};

export type ReplyKind = Exclude<ComposeKind, "new">;

/** Unterscheidet im Menü Zielordner von den übrigen Einträgen. */
const FOLDER_PREFIX = "folder:";

/** Eintrag im Menü „Mehr“. */
type MenuChoice = "replyAll" | "forward" | "move" | "read" | "flag" | "rule" | "print" | "pdf";

interface MenuEntry {
  id: MenuChoice;
  label: string;
  icon: IconName;
  key?: ShortcutId;
}

/**
 * Die eine Aktionsleiste über dem Lesebereich: Antworten, Archivieren und
 * Löschen, alles Seltenere unter „Mehr“, für eine Zeile oder eine
 * Mehrfachauswahl (dann ohne Antworten). In „Gelöschte Elemente“ wird endgültig
 * gelöscht, erst nach einer Rückfrage. Die Tastenkürzel hängen an `MailShell`,
 * weil sie auch für die Zeile mit dem Fokus gelten.
 */
@Component({
  selector: "app-mail-toolbar",
  imports: [Icon, StepFocus, Menu, MenuItem, MenuTrigger],
  templateUrl: "./mail-toolbar.html",
  styleUrl: "./mail-toolbar.css",
})
export class MailToolbar {
  private readonly injector = inject(Injector);
  private readonly rules = inject(RuleStarter);

  /** Gewählte Zeilen der Mailliste, mindestens eine. */
  readonly entries = input.required<MailListEntry[]>();
  /** Ordner der Konten, in denen die Zeilen liegen. */
  readonly folders = input<OwnedFolder[]>([]);
  /** Es gibt eine Mail, auf die man antworten kann. */
  readonly replyable = input(false);
  readonly acted = output<MailAction>();
  readonly replied = output<ReplyKind>();
  readonly printed = output<PrintMode>();

  private readonly trigger = viewChild(MenuTrigger);
  private readonly menu = viewChild(Menu);

  protected readonly hints = HINTS;

  /** Rückfrage vor dem endgültigen Löschen; eine andere Auswahl hebt sie auf. */
  protected readonly confirming = linkedSignal({
    source: () => this.entries().map((e) => e.key).join("\n"),
    computation: () => false,
  });

  protected readonly label = computed(() => {
    const count = this.entries().length;
    return count > 1 ? `Aktionen zu ${count} gewählten Einträgen` : "Aktionen zur gewählten Mail";
  });

  /** Je Ordner eine Zeile; Suchtreffer können in verschiedenen Ordnern und Konten liegen. */
  private readonly places = computed(() => byPlace(this.entries()));

  private readonly roles = computed(() =>
    this.places().map(
      ({ accountId, folderId }) =>
        this.folders().find((f) => f.id === folderId && f.accountId === accountId)?.role ?? null,
    ),
  );

  /** Mindestens eine Zeile liegt in „Gelöschte Elemente“: Löschen ist dann endgültig. */
  protected readonly inTrash = computed(() => this.roles().includes("deleteditems"));

  /** Jedes Konto der Zeilen hat ein Archiv, und nicht alle stehen schon darin. */
  protected readonly archive = computed(
    () =>
      this.places().every(({ accountId }) =>
        this.folders().some((f) => f.role === "archive" && f.accountId === accountId),
      ) && this.roles().some((role) => role !== "archive"),
  );

  protected readonly unread = computed(() => this.entries().some((e) => e.unreadCount > 0));
  protected readonly flagged = computed(() => this.entries().every((e) => e.isFlagged));

  /** Verschieben geht nur innerhalb eines Kontos. */
  private readonly movable = computed(
    () => new Set(this.places().map((p) => p.accountId)).size === 1,
  );

  /** Zielordner als Baum, eingerückt nach Tiefe; ohne den Ordner, in dem alle Zeilen stehen. */
  protected readonly targets = computed(() => {
    const places = this.places();
    return this.movable()
      ? moveTargets(this.folders(), places.length === 1 ? places[0].folderId : null)
      : [];
  });

  protected readonly confirmText = computed(() =>
    deleteQuestion(this.entries(), this.roles().some((r) => r !== "deleteditems")),
  );

  /** Statt „Mehr“ stehen im Menü die Zielordner; nach dem Schließen gilt wieder „Mehr“. */
  protected readonly choosingFolder = linkedSignal<boolean, boolean>({
    source: () => this.trigger()?.expanded() ?? false,
    computation: (expanded, previous) => expanded && (previous?.value ?? false),
  });

  protected readonly menuEntries = computed<MenuEntry[]>(() => [
    ...(this.replyable()
      ? ([
          { id: "replyAll", label: "Allen antworten", icon: "reply-all", key: "mailReplyAll" },
          { id: "forward", label: "Weiterleiten", icon: "forward", key: "mailForward" },
        ] as const)
      : []),
    ...(this.movable()
      ? ([
          { id: "move", label: "Verschieben …", icon: "folder-move", key: "mailMove" },
        ] as const)
      : []),
    this.unread()
      ? { id: "read", label: "Als gelesen markieren", icon: "mail-open", key: "mailRead" }
      : { id: "read", label: "Als ungelesen markieren", icon: "mail", key: "mailUnread" },
    {
      id: "flag",
      label: this.flagged() ? "Kennzeichnung entfernen" : "Kennzeichnen",
      icon: "flag",
      key: "mailFlag",
    },
    ...(this.ruleSource()
      ? ([{ id: "rule", label: "Regel aus dieser Mail …", icon: "settings" }] as const)
      : []),
    ...(this.replyable()
      ? ([
          { id: "print", label: "Drucken …", icon: "print", key: "mailPrint" },
          { id: "pdf", label: "Als PDF sichern", icon: "pdf" },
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

  /** Löscht, in „Gelöschte Elemente“ erst nach der Rückfrage; ihren Fokus setzt `dlStep`. */
  deleteSelected(): void {
    if (this.inTrash()) {
      this.confirming.set(true);
    } else {
      this.acted.emit({ action: "delete" });
    }
  }

  markRead(): void {
    if (this.unread()) {
      this.acted.emit({ action: "markRead" });
    }
  }

  markUnread(): void {
    this.acted.emit({ action: "markUnread" });
  }

  toggleFlag(): void {
    this.acted.emit({ action: this.flagged() ? "unflag" : "flag" });
  }

  /** Öffnet das Menü mit den Zielordnern. */
  openMove(): boolean {
    if (!this.movable()) {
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
      this.acted.emit({ action: "move", folderId: value.slice(FOLDER_PREFIX.length) });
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

/** Rückfrage vor dem endgültigen Löschen; `mixed`, wenn nicht alle Zeilen in „Gelöschte Elemente“ stehen. */
export function deleteQuestion(entries: readonly MailListEntry[], mixed: boolean): string {
  if (entries.length > 1) {
    return mixed
      ? `Von den ${entries.length} gewählten Einträgen werden die in „Gelöschte Elemente“ endgültig gelöscht, die übrigen dorthin verschoben.`
      : `Die ${entries.length} gewählten Einträge endgültig löschen?`;
  }
  return entries[0]?.messageCount > 1
    ? "Die Mails dieser Konversation in „Gelöschte Elemente“ endgültig löschen?"
    : "Diese Mail endgültig löschen?";
}
