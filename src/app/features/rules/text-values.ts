import { Component, ElementRef, input, model, viewChild } from "@angular/core";

import { Icon } from "../../shared/icons/icon";
import { texts } from "../../texts/texts";

/**
 * Eingabe für einen oder mehrere Texte, verbunden mit „oder“ bzw. `link`. Enter macht
 * aus dem Getippten einen Eintrag; was noch im Feld steht, zählt trotzdem mit
 * (`pending`), damit niemand Enter kennen muss.
 */
@Component({
  selector: "app-text-values",
  imports: [Icon],
  template: `
    @for (value of values(); track value) {
      <span class="value">
        <span class="text">{{ value }}</span>
        <button type="button" class="quiet" (click)="remove(value)">
          <dl-icon name="close" [size]="16" [label]="t.removeValue(value)" />
        </button>
      </span>
      <span class="or">{{ link() }}</span>
    }
    <input
      #field
      type="text"
      autocomplete="off"
      spellcheck="false"
      [attr.maxlength]="maxLength()"
      [attr.aria-label]="label()"
      [attr.aria-invalid]="invalid() ? 'true' : null"
      [placeholder]="placeholder()"
      [value]="pending()"
      (input)="pending.set(field.value)"
      (keydown.enter)="$event.preventDefault(); add()"
      (keydown.backspace)="takeBack($event)"
    />
    @if (pending().trim()) {
      <button
        type="button"
        class="quiet add"
        [attr.aria-label]="t.addValue(link())"
        (click)="add()"
      >
        <dl-icon name="plus" [size]="16" />
        {{ link() }}
      </button>
    }
  `,
  styles: `
    :host {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      gap: 0.3rem 0.4rem;
      min-width: 0;
    }
    .value {
      display: inline-flex;
      align-items: center;
      gap: 0.1rem;
      max-width: 100%;
      padding-left: 0.6rem;
      border-radius: 8px;
      background: var(--selected-bg);
      color: var(--selected-fg);
    }
    .text {
      min-width: 0;
      padding-block: 0.3rem;
      overflow-wrap: anywhere;
    }
    .value button {
      display: inline-flex;
      padding: 0.35rem;
    }
    .or {
      color: var(--muted);
      font-size: 0.92em;
    }
    input {
      flex: 1 1 9rem;
      min-width: 0;
      padding: 0.35rem 0.55rem;
      border: 1px solid var(--line);
      border-radius: 8px;
      background: var(--bg);
      color: inherit;
      font: inherit;
    }
    input:focus-visible {
      outline: 2px solid var(--accent);
      outline-offset: 2px;
    }
    input[aria-invalid="true"] {
      border-color: var(--error-fg);
    }
    .add {
      display: inline-flex;
      align-items: center;
      gap: 0.25rem;
      padding-inline: 0.5rem;
      color: var(--muted);
    }
    :host-context([data-layout="lane"]) input {
      min-height: 2.75rem;
      border-radius: 10px;
    }
  `,
})
export class TextValues {
  protected readonly t = texts.rules.editor;

  readonly values = model.required<string[]>();
  /** Inhalt des Eingabefelds. */
  readonly pending = model.required<string>();
  readonly label = input.required<string>();
  /** Wort zwischen den Einträgen. */
  readonly link = input(texts.rules.editor.or);
  readonly maxLength = input(500);
  readonly placeholder = input("");
  readonly invalid = input(false);

  private readonly field = viewChild.required<ElementRef<HTMLInputElement>>("field");

  protected add(): void {
    const value = this.pending().trim();
    if (value && !this.values().includes(value)) {
      this.values.set([...this.values(), value]);
    }
    this.setPending("");
    this.field().nativeElement.focus();
  }

  protected remove(value: string): void {
    this.values.set(this.values().filter((v) => v !== value));
    this.field().nativeElement.focus();
  }

  /** Rücktaste im leeren Feld holt den letzten Eintrag zum Ändern zurück. */
  protected takeBack(event: Event): void {
    const last = this.values().at(-1);
    if (this.pending() || last === undefined) {
      return;
    }
    event.preventDefault();
    this.values.set(this.values().slice(0, -1));
    this.setPending(last);
  }

  /** Auch das Feld selbst sofort: Wer schnell weitertippt, ist sonst vor dem Rendern dran. */
  private setPending(text: string): void {
    this.pending.set(text);
    this.field().nativeElement.value = text;
  }
}
