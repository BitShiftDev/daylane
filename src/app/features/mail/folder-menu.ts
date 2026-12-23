import { Menu, MenuItem, MenuTrigger } from "@angular/aria/menu";
import { Component, ElementRef, computed, effect, inject, input, viewChild } from "@angular/core";

import { Icon } from "../../shared/icons/icon";
import { IconName } from "../../shared/icons/icons";
import { FolderChanges } from "./folder-changes";
import { FolderRole, FolderSummary } from "./mail-api";

type FolderChoice = "create" | "rename" | "delete" | "restore" | "deleteForever";

interface FolderEntry {
  id: FolderChoice;
  label: string;
  icon: IconName;
}

const CREATE: FolderEntry = { id: "create", label: "Unterordner anlegen …", icon: "plus" };
const OWN: readonly FolderEntry[] = [
  CREATE,
  { id: "rename", label: "Umbenennen …", icon: "draft" },
  { id: "delete", label: "Löschen …", icon: "trash" },
];
const TRASHED: readonly FolderEntry[] = [
  { id: "restore", label: "Wiederherstellen", icon: "undo" },
  { id: "deleteForever", label: "Endgültig löschen …", icon: "trash" },
];

/** Standardordner, unter denen niemand eigene Ordner anlegt. */
const WITHOUT_SUBFOLDERS = new Set<FolderRole>(["drafts", "outbox", "junkemail", "deleteditems"]);

/** Abstand des Menüs zum Fensterrand, in Pixeln. */
const MARGIN = 8;

/** Menü „…“ einer Zeile der Ordnerliste; leer, wo sich nichts ändern lässt. */
@Component({
  selector: "app-folder-menu",
  imports: [Icon, Menu, MenuItem, MenuTrigger],
  template: `
    @if (entries().length > 0) {
      <button #button type="button" ngMenuTrigger [menu]="menu">
        <dl-icon name="more" [size]="16" [label]="'Aktionen für ' + folder().name" />
      </button>
    }
    <!-- Als Popover, sonst schnitte die gescrollte Ordnerliste es ab. -->
    <div
      ngMenu
      #menu="ngMenu"
      popover="manual"
      class="menu"
      [class.open]="menu.visible()"
      [attr.aria-label]="'Aktionen für ' + folder().name"
      (itemSelected)="choose($event)"
    >
      @for (entry of entries(); track entry.id) {
        <div ngMenuItem [value]="entry.id" [searchTerm]="entry.label">
          <dl-icon [name]="entry.icon" [size]="16" />
          {{ entry.label }}
        </div>
      }
    </div>
  `,
  styles: `
    button {
      display: block;
      padding: 0.3rem;
      border: none;
      border-radius: 6px;
      background: none;
      color: inherit;
    }
    button:hover,
    button[aria-expanded="true"] {
      background: color-mix(in srgb, var(--text) 10%, transparent);
    }
    /* Innen, sonst schneidet der Rand der Leiste ihn ab. */
    button:focus-visible {
      outline-offset: -2px;
    }
    .menu {
      position: fixed;
      inset: auto;
      display: none;
      width: max-content;
      margin: 0;
      padding: 0.35rem;
      border: 1px solid var(--line);
      border-radius: 12px;
      background: var(--bg);
      color: var(--text);
      box-shadow: 0 10px 30px light-dark(#18203329, #00000080);
    }
    .menu.open {
      display: block;
    }
    [role="menuitem"] {
      display: flex;
      align-items: center;
      gap: 0.65rem;
      padding: 0.5rem 0.7rem;
      border-radius: 8px;
      outline: none;
      cursor: pointer;
      white-space: nowrap;
    }
    [role="menuitem"]:focus,
    [role="menuitem"]:hover {
      background: var(--selected-bg);
      color: var(--selected-fg);
    }
    [role="menuitem"]:focus-visible {
      outline: 2px solid var(--accent);
      outline-offset: -2px;
    }
  `,
})
export class FolderMenu {
  private readonly changes = inject(FolderChanges);

  readonly folder = input.required<FolderSummary>();
  /** Der Ordner liegt in „Gelöschte Elemente“. */
  readonly trashed = input(false);

  private readonly trigger = viewChild(MenuTrigger);
  private readonly button = viewChild<ElementRef<HTMLElement>>("button");
  private readonly menu = viewChild.required(Menu);

  protected readonly entries = computed<readonly FolderEntry[]>(() => {
    const { role } = this.folder();
    if (role !== null) {
      return WITHOUT_SUBFOLDERS.has(role) ? [] : [CREATE];
    }
    return this.trashed() ? TRASHED : OWN;
  });

  constructor() {
    effect(() => {
      const menu = this.menu();
      const button = this.button()?.nativeElement;
      if (menu.visible() && button) {
        place(menu.element, button);
      } else if (isShown(menu.element)) {
        menu.element.hidePopover();
      }
    });
  }

  open(): void {
    this.trigger()?.open();
  }

  protected choose(value: string | undefined): void {
    const folder = this.folder();
    switch (value as FolderChoice | undefined) {
      case "create":
        this.changes.start({ kind: "create", parent: folder });
        break;
      case "rename":
        this.changes.start({ kind: "rename", folder });
        break;
      case "delete":
        this.changes.start({ kind: "delete", folder, forever: false });
        break;
      case "deleteForever":
        this.changes.start({ kind: "delete", folder, forever: true });
        break;
      case "restore":
        void this.changes.restore(folder);
        break;
    }
  }
}

/** Unter dem Knopf, unten im Fenster darüber. jsdom kennt keine Popover. */
function place(menu: HTMLElement, button: HTMLElement): void {
  if (typeof menu.showPopover === "function" && !isShown(menu)) {
    menu.showPopover();
  }
  const anchor = button.getBoundingClientRect();
  const { width, height } = menu.getBoundingClientRect();
  const below = anchor.bottom + height + MARGIN <= window.innerHeight;
  menu.style.top = `${below ? anchor.bottom : Math.max(MARGIN, anchor.top - height)}px`;
  menu.style.left = `${Math.min(anchor.left, window.innerWidth - width - MARGIN)}px`;
}

function isShown(menu: HTMLElement): boolean {
  return typeof menu.showPopover === "function" && menu.matches(":popover-open");
}
