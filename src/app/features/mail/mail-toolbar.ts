import {
  Component,
  ElementRef,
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
import { ShortcutId, ariaShortcuts, withShortcut } from "../../shared/shortcuts/shortcut-catalog";
import { registerShortcuts } from "../../shared/shortcuts/shortcut-service";
import { folderRows } from "./folder-tree";
import { FolderSummary, MailAction } from "./mail-api";
import { MailListEntry } from "./mail-store";

/** In diese Ordner verschiebt man keine empfangenen Mails. */
const NO_TARGET_ROLES = new Set(["drafts", "outbox"]);

/** `title` und `aria-keyshortcuts` eines Knopfs, der auch ein Kürzel hat. */
function hint(label: string, id: ShortcutId) {
  return { title: withShortcut(label, id), keys: ariaShortcuts(id) };
}

const HINTS = {
  archive: hint("Archivieren", "mailArchive"),
  delete: hint("Löschen", "mailDelete"),
  move: hint("Verschieben", "mailMove"),
  read: hint("Als gelesen markieren", "mailRead"),
  unread: hint("Als ungelesen markieren", "mailUnread"),
  flag: hint("Kennzeichnen", "mailFlag"),
};

/**
 * Aktionen für die gewählten Zeilen über dem Lesebereich: Archivieren,
 * Löschen, Verschieben, Gelesen/Ungelesen und Kennzeichnen, für eine Zeile
 * oder eine Mehrfachauswahl, auch per Tastenkürzel. In „Gelöschte Elemente“
 * wird endgültig gelöscht, erst nach einer Rückfrage.
 */
@Component({
  selector: "app-mail-toolbar",
  imports: [Icon],
  template: `
    <div class="toolbar" role="toolbar" [attr.aria-label]="label()">
      @if (archive()) {
        <button
          type="button"
          class="quiet"
          [title]="hints.archive.title"
          [attr.aria-keyshortcuts]="hints.archive.keys"
          (click)="acted.emit({ action: 'archive' })"
        >
          <dl-icon name="archive" [size]="16" />
          Archivieren
        </button>
      }
      @if (!inTrash()) {
        <button
          type="button"
          class="quiet"
          [title]="hints.delete.title"
          [attr.aria-keyshortcuts]="hints.delete.keys"
          (click)="acted.emit({ action: 'delete' })"
        >
          <dl-icon name="trash" [size]="16" />
          Löschen
        </button>
      } @else if (!confirming()) {
        <button
          type="button"
          class="quiet"
          [title]="hints.delete.title"
          [attr.aria-keyshortcuts]="hints.delete.keys"
          (click)="confirming.set(true)"
        >
          <dl-icon name="trash" [size]="16" />
          Endgültig löschen
        </button>
      }
      <label class="move" [title]="hints.move.title">
        <dl-icon name="folder-move" [size]="16" />
        <select
          #target
          aria-label="Verschieben nach"
          [attr.aria-keyshortcuts]="hints.move.keys"
          (change)="move(target)"
        >
          <option value="" selected>Verschieben …</option>
          @for (t of targets(); track t.id) {
            <option [value]="t.id">{{ t.label }}</option>
          }
        </select>
      </label>
      @let readHint = unread() ? hints.read : hints.unread;
      <button
        type="button"
        class="quiet"
        [title]="readHint.title"
        [attr.aria-keyshortcuts]="readHint.keys"
        (click)="toggleRead()"
      >
        <dl-icon [name]="unread() ? 'mail-open' : 'mail'" [size]="16" />
        {{ unread() ? "Als gelesen markieren" : "Als ungelesen markieren" }}
      </button>
      <button
        type="button"
        class="quiet"
        [title]="hints.flag.title"
        [attr.aria-keyshortcuts]="hints.flag.keys"
        [attr.aria-pressed]="flagged()"
        (click)="toggleFlag()"
      >
        <dl-icon name="flag" [size]="16" />
        {{ flagged() ? "Kennzeichnung entfernen" : "Kennzeichnen" }}
      </button>
    </div>
    @if (confirming()) {
      <div class="confirm" role="group" aria-label="Endgültig löschen bestätigen">
        <p>{{ confirmText() }} Das lässt sich in Daylane nicht rückgängig machen.</p>
        <button #confirmButton type="button" class="danger" (click)="confirmDelete()">
          Endgültig löschen
        </button>
        <button type="button" class="quiet" (click)="confirming.set(false)">Abbrechen</button>
      </div>
    }
  `,
  styleUrl: "./mail-toolbar.css",
})
export class MailToolbar {
  private readonly injector = inject(Injector);

  /** Gewählte Zeilen der Mailliste, mindestens eine. */
  readonly entries = input.required<MailListEntry[]>();
  readonly folders = input<FolderSummary[]>([]);
  readonly acted = output<MailAction>();

  private readonly target = viewChild.required<ElementRef<HTMLSelectElement>>("target");
  private readonly confirmButton = viewChild<ElementRef<HTMLButtonElement>>("confirmButton");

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

  /** Ordner der Zeilen; Suchtreffer können in verschiedenen liegen. */
  private readonly folderIds = computed(() => new Set(this.entries().map((e) => e.latest.folderId)));

  private readonly roles = computed(() => {
    const roles = new Map(this.folders().map((f) => [f.id, f.role]));
    return [...this.folderIds()].map((id) => roles.get(id) ?? null);
  });

  /** Mindestens eine Zeile liegt in „Gelöschte Elemente“: Löschen ist dann endgültig. */
  protected readonly inTrash = computed(() => this.roles().includes("deleteditems"));

  /** Archivordner, sofern es einen gibt und nicht alle Zeilen schon darin stehen. */
  protected readonly archive = computed(() => {
    const archive = this.folders().find((f) => f.role === "archive");
    const ids = this.folderIds();
    return archive && !(ids.size === 1 && ids.has(archive.id)) ? archive : null;
  });

  protected readonly unread = computed(() => this.entries().some((e) => e.unreadCount > 0));
  protected readonly flagged = computed(() => this.entries().every((e) => e.isFlagged));

  /** Zielordner als Baum, eingerückt nach Tiefe; ohne den Ordner, in dem alle Zeilen stehen. */
  protected readonly targets = computed(() => {
    const ids = this.folderIds();
    const own = ids.size === 1 ? [...ids][0] : null;
    return folderRows(this.folders(), new Set())
      .filter(
        (r) =>
          r.folder.id !== own && !(r.folder.role && NO_TARGET_ROLES.has(r.folder.role)),
      )
      .map((r) => ({ id: r.folder.id, label: "  ".repeat(r.depth) + r.folder.name }));
  });

  protected readonly confirmText = computed(() => {
    const entries = this.entries();
    if (entries.length > 1) {
      const mixed = this.roles().some((r) => r !== "deleteditems");
      return mixed
        ? `Von den ${entries.length} gewählten Einträgen werden die in „Gelöschte Elemente“ endgültig gelöscht, die übrigen dorthin verschoben.`
        : `Die ${entries.length} gewählten Einträge endgültig löschen?`;
    }
    return entries[0]?.messageCount > 1
      ? "Die Mails dieser Konversation in „Gelöschte Elemente“ endgültig löschen?"
      : "Diese Mail endgültig löschen?";
  });

  constructor() {
    registerShortcuts({
      mailArchive: () => {
        if (!this.archive()) {
          return false;
        }
        this.acted.emit({ action: "archive" });
        return true;
      },
      mailDelete: () => this.delete(),
      mailMove: () => this.openMove(),
      mailRead: () => {
        if (this.unread()) {
          this.acted.emit({ action: "markRead" });
        }
      },
      mailUnread: () => this.acted.emit({ action: "markUnread" }),
      mailFlag: () => this.toggleFlag(),
    });
  }

  protected toggleRead(): void {
    this.acted.emit({ action: this.unread() ? "markRead" : "markUnread" });
  }

  protected toggleFlag(): void {
    this.acted.emit({ action: this.flagged() ? "unflag" : "flag" });
  }

  protected move(select: HTMLSelectElement): void {
    const folderId = select.value;
    select.value = "";
    if (folderId) {
      this.acted.emit({ action: "move", folderId });
    }
  }

  protected confirmDelete(): void {
    this.confirming.set(false);
    this.acted.emit({ action: "delete" });
  }

  /** Entf: löscht, in „Gelöschte Elemente“ erst nach der Rückfrage (Enter bestätigt). */
  private delete(): void {
    if (!this.inTrash()) {
      this.acted.emit({ action: "delete" });
      return;
    }
    this.confirming.set(true);
    afterNextRender(() => this.confirmButton()?.nativeElement.focus(), {
      injector: this.injector,
    });
  }

  /** V: Fokus auf die Ordnerauswahl und, wo der Browser es kann, gleich aufklappen. */
  private openMove(): void {
    const select = this.target().nativeElement;
    select.focus();
    try {
      select.showPicker?.();
    } catch {
      // Ohne Nutzergeste oder ohne Unterstützung bleibt es beim Fokus.
    }
  }
}
