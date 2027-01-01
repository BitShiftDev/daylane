import {
  Component,
  computed,
  inject,
  input,
  linkedSignal,
  output,
  signal,
  untracked,
  viewChildren,
} from "@angular/core";

import { Icon } from "../../shared/icons/icon";
import { texts } from "../../texts/texts";
import { SessionStore } from "../account/session-store";
import { DropRows } from "./drop-rows";
import { LabelChanges } from "./label-changes";
import { allLabelRows, hiddenCount, labelRows, labelsAbove } from "./label-tree";
import type { MailLabel } from "./mail-label-store";
import { RowMenu, RowMenuEntry } from "./row-menu";

type LabelChoice = "create" | "edit" | "hide" | "show" | "delete";

function entriesOf(shown: boolean): readonly RowMenuEntry<LabelChoice>[] {
  const own = texts.mail.labels;
  return [
    { id: "create", label: own.newSublabel, icon: "plus" },
    { id: "edit", label: own.edit, icon: "draft" },
    shown
      ? { id: "hide", label: own.hide, icon: "eye-off" }
      : { id: "show", label: own.show, icon: "eye" },
    { id: "delete", label: own.delete, icon: "trash" },
  ];
}

/**
 * Die eigenen Labels unter den Ordnern, als Baum mit ihren Farben und den ungelesenen Mails.
 * Gezogene Mails nehmen sie an wie ein Ordner. Jede Zeile hat ein Menü, auch per Rechtsklick;
 * das Fenster dazu ist `LabelDialog`. Ausgeblendete zeigt „Alle Labels“ am Ende. Bei Konten ohne
 * Labels steht hier nichts.
 */
@Component({
  selector: "app-label-list",
  imports: [Icon, RowMenu],
  template: `
    @if (changes.possible()) {
      <div class="head">
        <h3 id="labels-title">{{ own.title }}</h3>
        <button type="button" [title]="own.newLabel" (click)="create(null)">
          <dl-icon name="plus" [size]="16" [label]="own.newLabel" />
        </button>
      </div>
      <ul aria-labelledby="labels-title">
        @for (row of rows(); track row.label.id) {
          @let isOpen = marksOpen() && row.label.id === openId();
          <li
            [style.--depth]="row.depth"
            [class.hidden-label]="row.label.sidebar === 'hide'"
            (contextmenu)="openMenu($event, row.label.id)"
          >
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
            <app-row-menu
              class="row-menu"
              [label]="own.actionsFor(row.label.name)"
              [entries]="entriesFor(row.label)"
              (chosen)="choose($event, row.label)"
            />
          </li>
        }
      </ul>
      @if (showsAll() || hidden() > 0) {
        <button
          type="button"
          class="below"
          [attr.aria-expanded]="showsAll()"
          (click)="showsAll.set(!showsAll())"
        >
          <dl-icon [name]="showsAll() ? 'chevron-down' : 'chevron-right'" [size]="18" />
          {{ showsAll() ? own.showFewer : own.showAll }}
        </button>
      }
    }
  `,
  styleUrl: "./folder-list.css",
  styles: `
    .head {
      display: flex;
      align-items: center;
      justify-content: space-between;
      margin: 0.9rem 0 0.25rem;
      padding: 0 0.25rem 0 1.6rem;
    }
    .head button {
      display: block;
      padding: 0.3rem;
      border: none;
      border-radius: 6px;
      background: none;
      color: var(--muted);
    }
    .head button:hover {
      background: color-mix(in srgb, var(--text) 10%, transparent);
      color: var(--text);
    }
    /* Innen, sonst schneidet der Rand der Leiste ihn ab. */
    .head button:focus-visible {
      outline-offset: -2px;
    }
    .hidden-label .folder:not(.selected) {
      color: var(--muted);
    }
    h3 {
      margin: 0;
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
  protected readonly own = texts.mail.labels;

  protected readonly changes = inject(LabelChanges);
  private readonly session = inject(SessionStore);
  private readonly shownEntries = entriesOf(true);
  private readonly hiddenEntries = entriesOf(false);
  private readonly menus = viewChildren<RowMenu<LabelChoice>>(RowMenu);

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

  /** „Alle Labels“: auch ausgeblendete stehen da. */
  protected readonly showsAll = signal(false);
  protected readonly hidden = computed(() => hiddenCount(this.labels(), this.openId()));

  /** Zugeklappte Labels; ein eben geöffnetes oder angelegtes soll man sehen. */
  private readonly collapsed = linkedSignal<
    { openId: string | null; filled: { id: string } | null },
    ReadonlySet<string>
  >({
    source: () => ({ openId: this.openId(), filled: this.changes.filled() }),
    computation: ({ openId, filled }, previous) => {
      const before = previous?.value ?? new Set<string>();
      if (before.size === 0) {
        return before;
      }
      const isNew = filled !== previous?.source.filled && filled !== null;
      const [labels, all] = untracked(() => [this.labels(), this.showsAll()] as const);
      const above = isNew
        ? [filled.id, ...labelsAbove(labels, filled.id, all)]
        : labelsAbove(labels, openId, all);
      return above.length > 0 ? new Set([...before].filter((id) => !above.includes(id))) : before;
    },
  });

  protected readonly rows = computed(() =>
    this.showsAll()
      ? allLabelRows(this.labels(), this.collapsed())
      : labelRows(this.labels(), this.openId(), this.collapsed()),
  );

  protected create(parentId: string | null): void {
    const accountId = this.session.requireAccountId();
    this.changes.start({ kind: "create", accountId, parentId, name: "" });
  }

  protected entriesFor({ sidebar }: MailLabel): readonly RowMenuEntry<LabelChoice>[] {
    return sidebar === "hide" ? this.hiddenEntries : this.shownEntries;
  }

  protected choose(choice: LabelChoice, label: MailLabel): void {
    const accountId = this.session.requireAccountId();
    switch (choice) {
      case "create":
        return this.create(label.id);
      case "edit":
      case "delete":
        return this.changes.start({ kind: choice, accountId, label });
      case "hide":
      case "show":
        void this.changes.setShown(accountId, label, choice === "show");
    }
  }

  /** Rechtsklick oder Menütaste auf einer Zeile. */
  protected openMenu(event: Event, labelId: string): void {
    const index = this.rows().findIndex(({ label }) => label.id === labelId);
    event.preventDefault();
    this.menus()[index]?.open();
  }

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
