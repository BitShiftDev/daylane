import { Component, ElementRef, computed, input, output, viewChild } from "@angular/core";

import { Icon } from "../../shared/icons/icon";
import { ariaShortcuts, withShortcut } from "../../shared/shortcuts/shortcut-catalog";
import { moveTargets } from "../mail/folder-tree";
import { FolderSummary, MailAction } from "../mail/mail-api";
import { MailListEntry } from "../mail/mail-store";

/**
 * Aktionen für die offene Mail (als Karte daneben) oder die ausgewählten
 * (als Leiste unten): „Erledigt“ zuerst, dazu Löschen, Verschieben, Gelesen,
 * Kennzeichnen und die Gruppe des Absenders. Die Tastenkürzel hängen an
 * `Arrived`, weil sie auch für die Zeile mit dem Fokus gelten.
 */
@Component({
  selector: "app-lane-mail-actions",
  imports: [Icon],
  template: `
    <button
      type="button"
      class="primary"
      [title]="doneTitle"
      [attr.aria-keyshortcuts]="keys('mailArchive')"
      (click)="done.emit()"
    >
      <dl-icon name="check" [size]="18" />
      Erledigt
    </button>
    <button
      type="button"
      [title]="title('Löschen', 'mailDelete')"
      [attr.aria-keyshortcuts]="keys('mailDelete')"
      (click)="acted.emit({ action: 'delete' })"
    >
      <dl-icon name="trash" [size]="18" />
      Löschen
    </button>
    <button
      type="button"
      [title]="unread() ? title('Als gelesen markieren', 'mailRead') : title('Als ungelesen markieren', 'mailUnread')"
      [attr.aria-keyshortcuts]="keys(unread() ? 'mailRead' : 'mailUnread')"
      (click)="acted.emit({ action: unread() ? 'markRead' : 'markUnread' })"
    >
      <dl-icon [name]="unread() ? 'mail-open' : 'mail'" [size]="18" />
      {{ unread() ? "Gelesen" : "Ungelesen" }}
    </button>
    <button
      type="button"
      [title]="title('Kennzeichnen', 'mailFlag')"
      [attr.aria-keyshortcuts]="keys('mailFlag')"
      [attr.aria-pressed]="flagged()"
      (click)="acted.emit({ action: flagged() ? 'unflag' : 'flag' })"
    >
      <dl-icon name="flag" [size]="18" />
      Kennzeichnen
    </button>
    <label [title]="title('Verschieben', 'mailMove')">
      <dl-icon name="folder-move" [size]="18" />
      <select
        #target
        aria-label="Verschieben nach"
        [attr.aria-keyshortcuts]="keys('mailMove')"
        (change)="move(target)"
      >
        <option value="" selected>Verschieben …</option>
        @for (t of targets(); track t.id) {
          <option [value]="t.id">{{ t.label }}</option>
        }
      </select>
    </label>
    @if (sortable()) {
      <button type="button" class="group" (click)="regrouped.emit(!person())">
        Absender zu {{ person() ? "„Automatisch“" : "„Von Menschen“" }}
      </button>
    }
  `,
  styleUrl: "./lane-mail-actions.css",
})
export class LaneMailActions {
  readonly entries = input.required<readonly MailListEntry[]>();
  readonly folders = input<readonly FolderSummary[]>([]);
  /** Alle Absender stehen unter „Von Menschen“. */
  readonly person = input(true);

  readonly done = output<void>();
  readonly acted = output<MailAction>();
  /** `true`: Absender zu „Von Menschen“. */
  readonly regrouped = output<boolean>();

  private readonly target = viewChild.required<ElementRef<HTMLSelectElement>>("target");

  protected readonly title = withShortcut;
  protected readonly keys = ariaShortcuts;
  protected readonly doneTitle = withShortcut("Erledigt: ins Archiv", "mailArchive");

  protected readonly unread = computed(() => this.entries().some((e) => e.unreadCount > 0));
  protected readonly flagged = computed(() => this.entries().every((e) => e.isFlagged));
  protected readonly targets = computed(() =>
    moveTargets(this.folders(), this.entries()[0]?.latest.folderId ?? null),
  );
  /** Ohne Adresse lässt sich ein Absender nicht merken. */
  protected readonly sortable = computed(() => this.entries().some((e) => e.latest.fromAddress));

  /** V: Fokus auf die Ordnerauswahl und, wo der Browser es kann, gleich aufklappen. */
  openMove(): void {
    const select = this.target().nativeElement;
    select.focus();
    try {
      select.showPicker?.();
    } catch {
      // Ohne Nutzergeste oder ohne Unterstützung bleibt es beim Fokus.
    }
  }

  protected move(select: HTMLSelectElement): void {
    const folderId = select.value;
    select.value = "";
    if (folderId) {
      this.acted.emit({ action: "move", folderId });
    }
  }
}
