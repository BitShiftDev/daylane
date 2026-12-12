import { Component, computed, input, linkedSignal, output } from "@angular/core";

import { Icon } from "../../shared/icons/icon";
import { folderRows } from "./folder-tree";
import { FolderSummary, MailAction } from "./mail-api";
import { MailListEntry } from "./mail-store";

/** In diese Ordner verschiebt man keine empfangenen Mails. */
const NO_TARGET_ROLES = new Set(["drafts", "outbox"]);

/**
 * Aktionen für die gewählte Zeile über dem Lesebereich: Archivieren,
 * Löschen, Verschieben, Gelesen/Ungelesen und Kennzeichnen. In „Gelöschte
 * Elemente“ wird endgültig gelöscht, erst nach einer Rückfrage.
 */
@Component({
  selector: "app-mail-toolbar",
  imports: [Icon],
  template: `
    <div class="toolbar" role="toolbar" aria-label="Aktionen zur gewählten Mail">
      @if (archive()) {
        <button type="button" class="quiet" (click)="acted.emit({ action: 'archive' })">
          <dl-icon name="archive" [size]="16" />
          Archivieren
        </button>
      }
      @if (!inTrash()) {
        <button type="button" class="quiet" (click)="acted.emit({ action: 'delete' })">
          <dl-icon name="trash" [size]="16" />
          Löschen
        </button>
      } @else if (!confirming()) {
        <button type="button" class="quiet" (click)="confirming.set(true)">
          <dl-icon name="trash" [size]="16" />
          Endgültig löschen
        </button>
      }
      <label class="move">
        <dl-icon name="folder-move" [size]="16" />
        <select #target aria-label="Verschieben nach" (change)="move(target)">
          <option value="" selected>Verschieben …</option>
          @for (t of targets(); track t.id) {
            <option [value]="t.id">{{ t.label }}</option>
          }
        </select>
      </label>
      <button type="button" class="quiet" (click)="toggleRead()">
        <dl-icon [name]="unread() ? 'mail-open' : 'mail'" [size]="16" />
        {{ unread() ? "Als gelesen markieren" : "Als ungelesen markieren" }}
      </button>
      <button
        type="button"
        class="quiet"
        [attr.aria-pressed]="entry().isFlagged"
        (click)="acted.emit({ action: entry().isFlagged ? 'unflag' : 'flag' })"
      >
        <dl-icon name="flag" [size]="16" />
        {{ entry().isFlagged ? "Kennzeichnung entfernen" : "Kennzeichnen" }}
      </button>
    </div>
    @if (confirming()) {
      <div class="confirm" role="group" aria-label="Endgültig löschen bestätigen">
        <p>
          {{
            entry().messageCount > 1
              ? "Die Mails dieser Konversation in „Gelöschte Elemente“ endgültig löschen?"
              : "Diese Mail endgültig löschen?"
          }}
          Das lässt sich in Daylane nicht rückgängig machen.
        </p>
        <button type="button" class="danger" (click)="confirmDelete()">Endgültig löschen</button>
        <button type="button" class="quiet" (click)="confirming.set(false)">Abbrechen</button>
      </div>
    }
  `,
  styleUrl: "./mail-toolbar.css",
})
export class MailToolbar {
  /** Gewählte Zeile der Mailliste. */
  readonly entry = input.required<MailListEntry>();
  /** Ordner, in dem die Zeile steht (bei Suchtreffern ihr eigener). */
  readonly folderId = input<string | null>(null);
  readonly folders = input<FolderSummary[]>([]);
  readonly acted = output<MailAction>();

  /** Rückfrage vor dem endgültigen Löschen; eine andere Zeile hebt sie auf. */
  protected readonly confirming = linkedSignal({
    source: () => this.entry().key,
    computation: () => false,
  });

  private readonly folder = computed(
    () => this.folders().find((f) => f.id === this.folderId()) ?? null,
  );

  protected readonly inTrash = computed(() => this.folder()?.role === "deleteditems");

  /** Archivordner, sofern es einen gibt und die Zeile nicht schon darin steht. */
  protected readonly archive = computed(() => {
    const archive = this.folders().find((f) => f.role === "archive");
    return archive && archive.id !== this.folderId() ? archive : null;
  });

  protected readonly unread = computed(() => this.entry().unreadCount > 0);

  /** Zielordner als Baum, eingerückt nach Tiefe; ohne den eigenen Ordner. */
  protected readonly targets = computed(() =>
    folderRows(this.folders(), new Set())
      .filter(
        (r) =>
          r.folder.id !== this.folderId() &&
          !(r.folder.role && NO_TARGET_ROLES.has(r.folder.role)),
      )
      .map((r) => ({ id: r.folder.id, label: "  ".repeat(r.depth) + r.folder.name })),
  );

  protected toggleRead(): void {
    this.acted.emit({ action: this.unread() ? "markRead" : "markUnread" });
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
}
