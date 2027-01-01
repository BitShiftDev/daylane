import { Component, ElementRef, computed, effect, inject, input, viewChild } from "@angular/core";

import { texts } from "../../texts/texts";
import { Icon } from "../icons/icon";
import { chordLabel } from "./key-chord";
import {
  SHORTCUTS,
  ShortcutDefinition,
  ShortcutGroup,
  ShortcutId,
  shortcutDescription,
} from "./shortcut-catalog";
import { ShortcutService } from "./shortcut-service";

const GROUP_ORDER: ShortcutGroup[] = ["general", "mail", "calendar", "contacts"];

/**
 * Übersicht aller Tastenkürzel als modaler Dialog; „?“ öffnet und schließt
 * sie, Esc schließt sie auch. Der offene Bereich steht gleich nach
 * „Allgemein“.
 */
@Component({
  selector: "app-shortcut-help",
  imports: [Icon],
  template: `
    <dialog #dialog aria-labelledby="shortcut-help-title" (close)="shortcuts.setHelpOpen(false)">
      <header>
        <h2 id="shortcut-help-title">{{ t.title }}</h2>
        <button type="button" class="quiet" (click)="shortcuts.setHelpOpen(false)">
          <dl-icon name="close" [size]="18" [label]="closeLabel" />
        </button>
      </header>
      <p class="muted">{{ t.hint }}</p>
      <div class="groups">
        @for (group of groups(); track group.id) {
          <section [attr.aria-labelledby]="'shortcut-group-' + group.id">
            <h3 [id]="'shortcut-group-' + group.id">{{ group.label }}</h3>
            <dl>
              @for (row of group.rows; track row.label) {
                <div class="row">
                  <dt>
                    {{ row.label }}
                    @if (row.inList) {
                      <span class="muted">{{ t.inList }}</span>
                    }
                  </dt>
                  <dd>
                    @for (chord of row.chords; track $index) {
                      @if (!$first) {
                        <span class="or">{{ t.or }}</span>
                      }
                      <span class="chord">
                        @for (part of chord; track $index) {
                          <kbd>{{ part }}</kbd>
                        }
                      </span>
                    }
                  </dd>
                </div>
              }
            </dl>
            @if (group.note) {
              <p class="muted note">{{ group.note }}</p>
            }
          </section>
        }
      </div>
    </dialog>
  `,
  styles: `
    /* Kein Kasten im Raster des Arbeitsbereichs; der offene Dialog liegt ohnehin obenauf. */
    :host {
      display: contents;
    }
    dialog {
      width: min(52rem, calc(100vw - 2rem));
      max-height: calc(100vh - 2rem);
      padding: 1rem 1.25rem 1.25rem;
      border: 1px solid var(--line);
      border-radius: 10px;
      background: var(--bg);
      color: var(--text);
    }
    dialog::backdrop {
      background: color-mix(in srgb, var(--scrim) 35%, transparent);
    }
    header {
      display: flex;
      align-items: center;
      justify-content: space-between;
    }
    h2 {
      margin: 0;
      font-size: 1.2rem;
    }
    header button {
      display: flex;
      padding: 0.35rem;
    }
    .muted {
      color: var(--muted);
    }
    .groups {
      display: grid;
      grid-template-columns: repeat(auto-fit, minmax(22rem, 1fr));
      gap: 0.5rem 2rem;
    }
    h3 {
      margin: 0.8rem 0 0.3rem;
      font-size: 1rem;
    }
    dl {
      margin: 0;
    }
    .row {
      display: flex;
      align-items: baseline;
      justify-content: space-between;
      gap: 1rem;
      padding: 0.3rem 0;
      border-bottom: 1px solid var(--line);
    }
    dt .muted {
      font-size: 0.9em;
    }
    dd {
      display: flex;
      flex-wrap: wrap;
      justify-content: flex-end;
      align-items: baseline;
      gap: 0.3rem;
      margin: 0;
      text-align: right;
    }
    .chord {
      display: inline-flex;
      gap: 0.15rem;
      white-space: nowrap;
    }
    .or {
      color: var(--muted);
      font-size: 0.85em;
    }
    kbd {
      min-width: 1.5em;
      padding: 0.05rem 0.4rem;
      border: 1px solid var(--line);
      border-bottom-width: 2px;
      border-radius: 4px;
      background: var(--surface);
      font: inherit;
      font-size: 0.9em;
      text-align: center;
    }
    .note {
      margin: 0.4rem 0 0;
      font-size: 0.9em;
    }
  `,
})
export class ShortcutHelp {
  protected readonly t = texts.shortcuts;
  protected readonly closeLabel = texts.common.close;
  protected readonly shortcuts = inject(ShortcutService);
  /** Bereich, dessen Kürzel gleich nach „Allgemein“ kommen. */
  readonly area = input<ShortcutGroup | null>(null);
  /** Kürzel, die mit keinem der Konten etwas bewirken; sie fehlen. */
  readonly idle = input<readonly ShortcutId[]>([]);

  private readonly dialog = viewChild.required<ElementRef<HTMLDialogElement>>("dialog");

  protected readonly groups = computed(() => {
    const area = this.area();
    const order = area
      ? ["general" as const, area, ...GROUP_ORDER.filter((g) => g !== "general" && g !== area)]
      : GROUP_ORDER;
    const definitions = Object.entries(SHORTCUTS) as [ShortcutId, ShortcutDefinition][];
    return order.map((id) => ({
      id,
      label: this.t.groups[id],
      note: id === "mail" ? this.t.mailNote : null,
      rows: definitions
        .filter(([shortcut, d]) => d.group === id && !this.idle().includes(shortcut))
        .map(([shortcut, d]) => ({
          label: shortcutDescription(shortcut),
          inList: !!d.inList,
          chords: d.keys.map(chordLabel),
        })),
    }));
  });

  constructor() {
    effect(() => {
      const dialog = this.dialog().nativeElement;
      const open = this.shortcuts.helpOpen();
      // jsdom kennt `showModal` und `close` nicht; dort genügt das Attribut.
      if (open && !dialog.open) {
        if (typeof dialog.showModal === "function") {
          dialog.showModal();
        } else {
          dialog.setAttribute("open", "");
        }
      } else if (!open && dialog.open) {
        if (typeof dialog.close === "function") {
          dialog.close();
        } else {
          dialog.removeAttribute("open");
        }
      }
    });
  }
}
