import { Component, ElementRef, computed, input, linkedSignal, output, viewChild } from "@angular/core";

import { Icon } from "../../shared/icons/icon";
import { ColorRole, readColor } from "./color-roles";

/**
 * Eine Farbrolle mit Farbwähler und Hex-Eingabe. Der Farbwähler meldet schon
 * beim Ausprobieren (`tried`), übernommen wird erst die fertige Wahl.
 */
@Component({
  selector: "app-color-field",
  imports: [Icon],
  template: `
    <div class="text">
      <label [for]="id()">{{ role().label }}</label>
      @if (invalid()) {
        <p class="invalid" role="alert" [id]="id() + '-hint'">
          Das ist keine Farbe. Schreib sie als # mit sechs Stellen, etwa #35245c.
        </p>
      } @else if (role().hint) {
        <p class="hint" [id]="id() + '-hint'">{{ role().hint }}</p>
      }
    </div>
    @if (changed()) {
      <button type="button" class="quiet" title="Vorgabe wiederherstellen" (click)="reset()">
        <dl-icon name="undo" [size]="16" [label]="role().label + ': Vorgabe wiederherstellen'" />
      </button>
    }
    <input
      type="color"
      #picker
      [value]="color()"
      [attr.aria-label]="role().label + ', Farbwähler'"
      (input)="tried.emit(picker.value)"
      (change)="picked.emit(picker.value)"
    />
    <input
      #hex
      class="hex"
      type="text"
      spellcheck="false"
      autocomplete="off"
      [id]="id()"
      [value]="draft()"
      [attr.aria-invalid]="invalid() || null"
      [attr.aria-describedby]="invalid() || role().hint ? id() + '-hint' : null"
      (input)="draft.set(hex.value)"
      (change)="read()"
    />
  `,
  styles: `
    :host {
      display: flex;
      align-items: center;
      gap: 0.6rem;
      min-height: 3.4rem;
      padding: 0.6rem 1rem;
    }
    .text {
      display: flex;
      flex: 1;
      flex-direction: column;
      gap: 0.15rem;
      min-width: 0;
    }
    p {
      margin: 0;
      font-size: 0.92em;
      line-height: 1.45;
    }
    .hint {
      color: var(--muted);
    }
    .invalid {
      color: var(--error-fg);
    }
    button {
      flex: none;
      padding: 0.4rem;
      color: var(--muted);
      line-height: 0;
    }
    button:hover {
      color: var(--text);
    }
    input {
      flex: none;
      /* Die angeheftete Warnung soll das Feld mit dem Fokus nicht verdecken. */
      scroll-margin-block-end: 12rem;
      height: 2.2rem;
      border: 1px solid var(--muted);
      border-radius: 8px;
      background: var(--bg);
      color: inherit;
    }
    input[type="color"] {
      width: 3rem;
      padding: 3px;
      cursor: pointer;
    }
    .hex {
      width: 6.5rem;
      padding: 0 0.6rem;
      font: inherit;
      font-variant-numeric: tabular-nums;
    }
    .hex[aria-invalid] {
      border-color: var(--error-fg);
    }
    input:focus-visible {
      outline: 2px solid var(--accent);
      outline-offset: 2px;
    }
  `,
})
export class ColorField {
  readonly role = input.required<ColorRole>();
  /** Geltende Farbe als `#rrggbb`. */
  readonly color = input.required<string>();
  /** Es gilt eine eigene Farbe, nicht die Vorgabe. */
  readonly changed = input(false);

  readonly tried = output<string>();
  /** Fertige Wahl; `null` stellt die Vorgabe wieder her. */
  readonly picked = output<string | null>();

  protected readonly id = computed(() => `settings-color-${this.role().id}`);
  /** Text im Feld; eine neue Farbe ersetzt ihn. */
  protected readonly draft = linkedSignal(() => this.color());
  /** Die letzte Eingabe war keine Farbe; gilt, bis eine neue Farbe kommt oder jemand weiterschreibt. */
  protected readonly invalid = linkedSignal({ source: this.draft, computation: () => false });

  private readonly hex = viewChild.required<ElementRef<HTMLInputElement>>("hex");

  protected read(): void {
    const color = readColor(this.draft());
    if (!color) {
      this.invalid.set(true);
      return;
    }
    this.draft.set(color);
    this.picked.emit(color);
  }

  protected reset(): void {
    // Der Knopf verschwindet mit der eigenen Farbe.
    this.hex().nativeElement.focus();
    this.draft.set(this.color());
    this.picked.emit(null);
  }
}
