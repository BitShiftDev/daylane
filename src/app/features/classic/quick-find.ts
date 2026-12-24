import {
  ChangeDetectorRef,
  Component,
  DOCUMENT,
  ElementRef,
  inject,
  signal,
  viewChild,
} from "@angular/core";

import { matchesChord } from "../../shared/shortcuts/key-chord";
import { SHORTCUTS } from "../../shared/shortcuts/shortcut-catalog";
import { registerShortcuts } from "../../shared/shortcuts/shortcut-service";
import { texts } from "../../texts/texts";
import { Finder } from "../finder/finder";
import type { FinderItem } from "../finder/finder-items";
import { ClassicNavigator } from "./classic-navigator";

/**
 * Suchfeld für alles in der klassischen Oberfläche: Strg+K oder die Lupe in der
 * Leiste öffnen es als Dialog. Die Suchfelder über den Listen bleiben daneben.
 */
@Component({
  selector: "app-quick-find",
  imports: [Finder],
  template: `
    @if (opened()) {
      <dialog
        #dialog
        [attr.aria-label]="label"
        (cancel)="close()"
        (click)="closeOutside($event)"
        (keydown)="keepKeys($event)"
      >
        <app-finder
          [targets]="navigator"
          [framed]="true"
          (picked)="leave($event)"
          (dismissed)="close()"
        />
      </dialog>
    }
  `,
  styles: `
    :host {
      display: contents;
    }
    dialog {
      width: min(42rem, calc(100vw - 4rem));
      max-height: min(38rem, calc(100vh - 6rem));
      margin-top: min(12vh, 6rem);
      padding: 0;
      overflow: hidden;
      border: 1px solid var(--line);
      border-radius: 14px;
      background: var(--bg);
      color: var(--text);
      box-shadow: 0 16px 48px color-mix(in srgb, var(--shadow) 28%, transparent);
    }
    dialog[open] {
      display: flex;
      flex-direction: column;
    }
    dialog::backdrop {
      background: color-mix(in srgb, var(--scrim) 20%, transparent);
    }
  `,
})
export class QuickFind {
  protected readonly label = texts.workspace.search;
  protected readonly navigator = inject(ClassicNavigator);
  private readonly document = inject(DOCUMENT);
  private readonly changes = inject(ChangeDetectorRef);
  private readonly dialog = viewChild<ElementRef<HTMLDialogElement>>("dialog");
  private readonly finder = viewChild(Finder);

  protected readonly opened = signal(false);

  constructor() {
    registerShortcuts({ find: () => this.open() });
  }

  open(): void {
    if (this.opened()) {
      return;
    }
    this.opened.set(true);
    // Sofort statt beim nächsten Rendern: Was man gleich weitertippt, gehört schon ins Feld.
    this.changes.detectChanges();
    const dialog = this.dialog()?.nativeElement;
    // jsdom kennt `showModal` und `close` nicht; dort genügt das Attribut.
    if (typeof dialog?.showModal === "function") {
      dialog.showModal();
    } else {
      dialog?.setAttribute("open", "");
    }
    this.finder()?.focus();
  }

  /** Schließt den Dialog; der Browser gibt den Fokus dorthin zurück, wo er vorher war. */
  protected close(): void {
    this.dialog()?.nativeElement.close?.();
    this.opened.set(false);
  }

  /** Führt der Eintrag woandershin, soll das Ziel den Fokus übernehmen. */
  protected leave(item: FinderItem): void {
    this.close();
    if (!item.stays) {
      (this.document.activeElement as HTMLElement | null)?.blur();
      this.navigator.arrive("detail");
    }
  }

  protected closeOutside(event: Event): void {
    if (event.target === event.currentTarget) {
      this.close();
    }
  }

  /** Die Kürzel dahinter ruhen; Strg+K schließt wieder. */
  protected keepKeys(event: KeyboardEvent): void {
    event.stopPropagation();
    if (SHORTCUTS.find.keys.some((k) => matchesChord(event, k))) {
      event.preventDefault();
      this.close();
    }
  }
}
