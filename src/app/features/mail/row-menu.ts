import { Menu, MenuItem, MenuTrigger } from "@angular/aria/menu";
import { Component, ElementRef, afterRenderEffect, input, output, viewChild } from "@angular/core";

import { Icon } from "../../shared/icons/icon";
import { IconName } from "../../shared/icons/icons";
import { hideMenu, showMenu } from "../../shared/menu-popover";

export interface RowMenuEntry<Choice extends string = string> {
  id: Choice;
  label: string;
  icon: IconName;
}

/** Menü „…“ einer Zeile in der Ordnerleiste; ohne Einträge steht dort nichts. */
@Component({
  selector: "app-row-menu",
  imports: [Icon, Menu, MenuItem, MenuTrigger],
  template: `
    @if (entries().length > 0) {
      <button #button type="button" ngMenuTrigger [menu]="menu">
        <dl-icon name="more" [size]="16" [label]="label()" />
      </button>
      <!-- Als Popover, sonst schnitte die gescrollte Leiste es ab. -->
      <div
        ngMenu
        #menu="ngMenu"
        popover="manual"
        class="menu"
        [class.open]="menu.visible()"
        [attr.aria-label]="label()"
        (itemSelected)="choose($event)"
      >
        @for (entry of entries(); track entry.id) {
          <div ngMenuItem [value]="entry.id" [searchTerm]="entry.label">
            <dl-icon [name]="entry.icon" [size]="16" />
            {{ entry.label }}
          </div>
        }
      </div>
    }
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
export class RowMenu<Choice extends string> {
  /** Wofür die Aktionen gelten, für Screenreader. */
  readonly label = input.required<string>();
  readonly entries = input.required<readonly RowMenuEntry<Choice>[]>();
  readonly chosen = output<Choice>();

  private readonly trigger = viewChild(MenuTrigger);
  private readonly button = viewChild<ElementRef<HTMLElement>>("button");
  private readonly menu = viewChild(Menu);

  constructor() {
    // Erst nach dem Zeichnen hat das Menü seine Größe.
    afterRenderEffect(() => {
      const menu = this.menu();
      const button = this.button()?.nativeElement;
      if (!menu || !button) {
        return;
      }
      if (menu.visible()) {
        showMenu(menu.element, button);
      } else {
        hideMenu(menu.element);
      }
    });
  }

  open(): void {
    this.trigger()?.open();
  }

  protected choose(value: string): void {
    const entry = this.entries().find(({ id }) => id === value);
    if (entry) {
      this.chosen.emit(entry.id);
    }
  }
}
