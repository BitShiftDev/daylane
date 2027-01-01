import { Menu, MenuItem, MenuTrigger } from "@angular/aria/menu";
import {
  Component,
  ElementRef,
  afterRenderEffect,
  computed,
  inject,
  input,
  output,
  viewChild,
} from "@angular/core";

import { Icon } from "../../shared/icons/icon";
import { hideMenu, showMenu } from "../../shared/menu-popover";
import { texts } from "../../texts/texts";
import { SignatureStore, signatureName } from "../settings/signature-store";
import { WorkspaceStore } from "../workspace/workspace-store";
import type { PlacedSignature, TextSignature } from "./signature-mark";

/** Werte der Einträge, die keine Signatur sind; deren IDs sehen anders aus. */
const NONE = "none";
const MANAGE = "manage";

/** Menü „Signatur“ in der Werkzeugleiste einer Mail; erst ab einer Signatur mit Text zu sehen. */
@Component({
  selector: "app-signature-menu",
  imports: [Icon, Menu, MenuItem, MenuTrigger],
  template: `
    @if (store.usable().length > 0) {
      <button #button type="button" class="quiet" ngMenuTrigger [menu]="menu">
        {{ t.label }}
        <dl-icon name="chevron-down" [size]="16" />
      </button>
      <!-- Als Popover, sonst schnitte die gescrollte Umgebung es ab. -->
      <div
        ngMenu
        #menu="ngMenu"
        popover="manual"
        class="menu"
        [class.open]="menu.visible()"
        [attr.aria-label]="t.label"
        (itemSelected)="choose($event)"
      >
        @for (entry of entries(); track entry.value) {
          <div ngMenuItem [value]="entry.value" [searchTerm]="entry.name" [title]="entry.name">
            <span class="check">
              @if (entry.value === current()) {
                <dl-icon name="check" [size]="16" [label]="t.chosen" />
              }
            </span>
            <span class="name">{{ entry.name }}</span>
          </div>
        }
        <div class="manage" ngMenuItem [value]="manage" [searchTerm]="t.manage">
          <span class="check"></span>
          {{ t.manage }}
        </div>
      </div>
    }
  `,
  styleUrl: "./signature-menu.css",
})
export class SignatureMenu {
  protected readonly t = texts.compose.signature;
  protected readonly store = inject(SignatureStore);
  private readonly workspace = inject(WorkspaceStore);

  /** Was gerade im Text steht. */
  readonly signature = input.required<TextSignature | null>();
  /** Die gewählte Signatur, `null` bei „Keine“. */
  readonly chosen = output<PlacedSignature | null>();

  private readonly button = viewChild<ElementRef<HTMLElement>>("button");
  private readonly menu = viewChild(Menu);

  protected readonly manage = MANAGE;
  protected readonly entries = computed(() => [
    ...this.store.usable().map((s) => ({ value: s.id, name: signatureName(s) })),
    { value: NONE, name: texts.settings.signatures.none },
  ]);
  /** Der markierte Eintrag; eine von Hand geänderte Signatur ist keiner davon. */
  protected readonly current = computed(() => {
    const signature = this.signature();
    return signature?.placed?.id ?? (signature?.changed ? null : NONE);
  });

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

  protected choose(value: string | undefined): void {
    if (value === MANAGE) {
      this.workspace.openSettings("settings-mail");
      return;
    }
    const signature = this.store.usable().find(({ id }) => id === value);
    if (signature || value === NONE) {
      this.chosen.emit(signature ?? null);
    }
  }
}
