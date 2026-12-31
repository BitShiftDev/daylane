import { Menu, MenuItem, MenuTrigger } from "@angular/aria/menu";
import {
  Component,
  ElementRef,
  afterRenderEffect,
  computed,
  inject,
  input,
  viewChild,
} from "@angular/core";

import { Icon } from "../../shared/icons/icon";
import { IconName } from "../../shared/icons/icons";
import { hideMenu, showMenu } from "../../shared/menu-popover";
import { texts } from "../../texts/texts";
import { FolderChanges } from "./folder-changes";
import { FolderRole, FolderSummary } from "./mail-api";

type FolderChoice = "create" | "rename" | "delete" | "restore" | "deleteForever";

interface FolderEntry {
  id: FolderChoice;
  label: string;
  icon: IconName;
}

const ICONS: Record<FolderChoice, IconName> = {
  create: "plus",
  rename: "draft",
  delete: "trash",
  restore: "undo",
  deleteForever: "trash",
};
const OWN: readonly FolderChoice[] = ["create", "rename", "delete"];
const TRASHED: readonly FolderChoice[] = ["restore", "deleteForever"];

/** Standardordner, unter denen niemand eigene Ordner anlegt. */
const WITHOUT_SUBFOLDERS = new Set<FolderRole>(["drafts", "outbox", "junkemail", "deleteditems"]);

/** Menü „…“ einer Zeile der Ordnerliste; leer, wo sich nichts ändern lässt. */
@Component({
  selector: "app-folder-menu",
  imports: [Icon, Menu, MenuItem, MenuTrigger],
  template: `
    @if (entries().length > 0) {
      <button #button type="button" ngMenuTrigger [menu]="menu">
        <dl-icon name="more" [size]="16" [label]="t.actionsFor(folder().name)" />
      </button>
    }
    <!-- Als Popover, sonst schnitte die gescrollte Ordnerliste es ab. -->
    <div
      ngMenu
      #menu="ngMenu"
      popover="manual"
      class="menu"
      [class.open]="menu.visible()"
      [attr.aria-label]="t.actionsFor(folder().name)"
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
      box-shadow: 0 10px 30px var(--menu-shadow);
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
  protected readonly t = texts.mail.folders;
  private readonly labels: Record<FolderChoice, string> = {
    create: this.t.newSubfolder,
    rename: this.t.renameEntry,
    delete: this.t.deleteEntry,
    restore: this.t.restore,
    deleteForever: this.t.deleteForeverEntry,
  };

  private readonly changes = inject(FolderChanges);

  readonly folder = input.required<FolderSummary>();
  /** Der Ordner liegt in „Gelöschte Elemente“. */
  readonly trashed = input(false);

  private readonly trigger = viewChild(MenuTrigger);
  private readonly button = viewChild<ElementRef<HTMLElement>>("button");
  private readonly menu = viewChild.required(Menu);

  protected readonly entries = computed<readonly FolderEntry[]>(() =>
    this.choices().map((id) => ({ id, label: this.labels[id], icon: ICONS[id] })),
  );

  constructor() {
    // Erst nach dem Zeichnen hat das Menü seine Größe.
    afterRenderEffect(() => {
      const menu = this.menu();
      const button = this.button()?.nativeElement;
      if (menu.visible() && button) {
        showMenu(menu.element, button);
      } else {
        hideMenu(menu.element);
      }
    });
  }

  open(): void {
    this.trigger()?.open();
  }

  private choices(): readonly FolderChoice[] {
    if (!this.changes.possible()) {
      return [];
    }
    const { role } = this.folder();
    if (role !== null) {
      return WITHOUT_SUBFOLDERS.has(role) ? [] : ["create"];
    }
    return this.trashed() ? TRASHED : OWN;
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
