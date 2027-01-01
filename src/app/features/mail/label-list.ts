import { Component, computed, input, linkedSignal, output, untracked } from "@angular/core";

import { Icon } from "../../shared/icons/icon";
import { texts } from "../../texts/texts";
import { DropRows } from "./drop-rows";
import { labelRows, labelsAbove } from "./label-tree";
import type { MailLabel } from "./mail-label-store";

/**
 * Die eigenen Labels unter den Ordnern, als Baum mit ihren Farben und den ungelesenen Mails.
 * Gezogene Mails nehmen sie an wie ein Ordner; ein Menü haben sie nicht. Ohne sichtbares Label
 * steht hier nichts.
 */
@Component({
  selector: "app-label-list",
  imports: [Icon],
  template: `
    @if (rows().length > 0) {
      <h3 id="labels-title">{{ title }}</h3>
      <ul aria-labelledby="labels-title">
        @for (row of rows(); track row.label.id) {
          @let isOpen = marksOpen() && row.label.id === openId();
          <li [style.--depth]="row.depth">
            @if (row.hasChildren) {
              <button
                type="button"
                class="toggle"
                [attr.aria-expanded]="row.expanded"
                (click)="toggle(row.label.id)"
              >
                <dl-icon
                  [name]="row.expanded ? 'chevron-down' : 'chevron-right'"
                  [size]="14"
                  [label]="row.expanded ? t.collapse(row.name) : t.expand(row.name)"
                />
              </button>
            }
            <button
              type="button"
              class="folder"
              [class.selected]="isOpen"
              [class.no-target]="drops.refuses(row.label.id)"
              [class.over]="row.label.id === drops.over()"
              [attr.aria-current]="isOpen ? 'true' : null"
              [title]="row.label.name"
              (click)="selected.emit(row.label.id)"
              (dragover)="drops.dragOver($event, row.label.id)"
              (dragleave)="drops.leave(row.label.id)"
              (drop)="drops.drop($event, row.label.id)"
            >
              <span class="swatch" [style.background]="row.label.background"></span>
              <span class="name">{{ row.name }}</span>
              @if (row.label.unreadCount > 0) {
                <span class="unread">
                  {{ row.label.unreadCount }}
                  <span class="visually-hidden">{{ t.unreadAfter }}</span>
                </span>
              }
            </button>
          </li>
        }
      </ul>
    }
  `,
  styleUrl: "./folder-list.css",
  styles: `
    h3 {
      margin: 0.9rem 0 0.25rem;
      padding-left: 1.6rem;
      color: var(--muted);
      font-size: 0.85rem;
      font-weight: 600;
    }
    .swatch {
      flex: none;
      box-sizing: border-box;
      width: 12px;
      height: 12px;
      /* So breit wie die Symbole der Ordner darüber. */
      margin-inline: 3px;
      /* Manche Farben von Gmail sind fast so hell wie die Leiste. */
      border: 1px solid color-mix(in srgb, currentColor 40%, transparent);
      border-radius: 4px;
    }
  `,
})
export class LabelList {
  protected readonly t = texts.mail.folders;
  protected readonly title = texts.mail.labels.title;

  /** Die Labels des gezeigten Kontos, auch ausgeblendete. */
  readonly labels = input.required<readonly MailLabel[]>();
  /** Das geöffnete Label oder der geöffnete Ordner. */
  readonly openId = input<string | null>(null);
  /** Ohne steht in der Liste daneben gerade etwas anderes, etwa Treffer der Suche. */
  readonly marksOpen = input(true);
  /** Labels, auf denen sich die gerade gezogenen Mails ablegen lassen; `null`, solange nichts gezogen wird. */
  readonly dropTargets = input<ReadonlySet<string> | null>(null);
  readonly selected = output<string>();
  /** Gezogene Mails liegen jetzt auf diesem Label. */
  readonly dropped = output<string>();

  protected readonly drops = new DropRows(this.dropTargets, (id) => this.dropped.emit(id));

  /** Zugeklappte Labels; ein eben geöffnetes soll man sehen. */
  private readonly collapsed = linkedSignal<string | null, ReadonlySet<string>>({
    source: this.openId,
    computation: (openId, previous) => {
      const before = previous?.value ?? new Set<string>();
      const above = before.size > 0 ? labelsAbove(untracked(this.labels), openId) : [];
      return above.length > 0 ? new Set([...before].filter((id) => !above.includes(id))) : before;
    },
  });

  protected readonly rows = computed(() =>
    labelRows(this.labels(), this.openId(), this.collapsed()),
  );

  protected toggle(labelId: string): void {
    this.collapsed.update((current) => {
      const next = new Set(current);
      if (!next.delete(labelId)) {
        next.add(labelId);
      }
      return next;
    });
  }
}
