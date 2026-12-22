import {
  Component,
  ElementRef,
  Injector,
  afterNextRender,
  inject,
  input,
  model,
} from "@angular/core";

import { Icon } from "../../shared/icons/icon";
import { RuleTest, isComplete, isTextField, newTest } from "./rule-draft";
import { ADDRESSINGS, ATTACHMENTS, FIELDS, IMPORTANCES, matchingsFor } from "./rule-text";
import { TextValues } from "./text-values";

/** Zeilen für Bedingungen oder Ausnahmen: Feld, Vergleich und Text. */
@Component({
  selector: "app-rule-tests",
  imports: [Icon, TextValues],
  template: `
    <div class="tests">
      @for (test of tests(); track test.key; let i = $index, first = $first) {
        <div class="test" role="group" [attr.aria-label]="noun() + ' ' + (i + 1)">
          <span class="link" aria-hidden="true">{{ first ? "" : link() }}</span>
          <select
            #field
            aria-label="Was geprüft wird"
            (change)="setField(test, field.value)"
          >
            @for (option of fields; track option.value) {
              <option [value]="option.value" [selected]="option.value === test.field">
                {{ option.label }}
              </option>
            }
          </select>
          <select #choice aria-label="Vergleich" (change)="setChoice(test, choice.selectedIndex)">
            @for (option of choices(test); track option.value) {
              <option [selected]="option.value === current(test)">{{ option.label }}</option>
            }
          </select>
          <button type="button" class="quiet remove" (click)="remove(test)">
            <dl-icon name="close" [size]="16" [label]="noun() + ' ' + (i + 1) + ' entfernen'" />
          </button>
          @if (isTextField(test.field)) {
            <app-text-values
              label="Text"
              [placeholder]="placeholder(test)"
              [invalid]="showMissing() && !isComplete(test)"
              [values]="test.values"
              (valuesChange)="patch(test, { values: $event })"
              [pending]="test.pending"
              (pendingChange)="patch(test, { pending: $event })"
            />
          }
        </div>
      }
    </div>
    <button type="button" class="quiet add" (click)="add()">
      <dl-icon name="plus" [size]="16" />
      {{ noun() }}
    </button>
  `,
  styles: `
    .tests {
      display: flex;
      flex-direction: column;
      gap: 0.75rem;
    }
    .test {
      display: grid;
      grid-template-columns: 2.4rem minmax(0, 1fr) minmax(0, 1fr) auto;
      gap: 0.4rem 0.5rem;
      align-items: center;
    }
    .link {
      color: var(--muted);
    }
    select {
      min-width: 0;
      padding: 0.35rem 0.55rem;
      border: 1px solid var(--line);
      border-radius: 8px;
      background: var(--bg);
      color: inherit;
      font: inherit;
    }
    select:focus-visible {
      outline: 2px solid var(--accent);
      outline-offset: 2px;
    }
    app-text-values {
      grid-column: 2 / 4;
    }
    .remove {
      display: inline-flex;
      padding: 0.45rem;
    }
    .add {
      display: inline-flex;
      align-items: center;
      gap: 0.35rem;
      margin: 0.35rem 0 0 2rem;
      padding-inline: 0.7rem;
      color: var(--accent);
    }
    .tests:empty + .add {
      margin-top: 0;
    }
    :host-context([data-layout="lane"]) select {
      min-height: 2.75rem;
      border-radius: 10px;
    }
  `,
})
export class RuleTests {
  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;
  private readonly injector = inject(Injector);

  readonly tests = model.required<RuleTest[]>();
  /** „Bedingung“ oder „Ausnahme“. */
  readonly noun = input.required<string>();
  /** Wort zwischen den Zeilen: „und“ oder „oder“. */
  readonly link = input.required<string>();
  /** Fehlende Texte hervorheben, etwa nach einem Versuch zu speichern. */
  readonly showMissing = input(false);

  protected readonly fields = FIELDS;
  protected readonly isTextField = isTextField;
  protected readonly isComplete = isComplete;

  protected choices(test: RuleTest): readonly { value: string | boolean; label: string }[] {
    switch (test.field) {
      case "addressed":
        return ADDRESSINGS;
      case "attachments":
        return ATTACHMENTS;
      case "importance":
        return IMPORTANCES;
      default:
        return matchingsFor(test.field);
    }
  }

  protected current(test: RuleTest): string | boolean {
    return isTextField(test.field) ? test.matching : test[test.field];
  }

  protected placeholder(test: RuleTest): string {
    if (test.field === "subject") {
      return "Text im Betreff";
    }
    return test.matching === "domain" ? "firma.de" : "Name oder Adresse";
  }

  protected setField(test: RuleTest, value: string): void {
    const field = FIELDS.find((f) => f.value === value)?.value;
    if (field) {
      const domain = field === "subject" && test.matching === "domain";
      this.patch(test, { field, matching: domain ? "contains" : test.matching });
    }
  }

  protected setChoice(test: RuleTest, index: number): void {
    const value = this.choices(test)[index]?.value;
    if (value !== undefined) {
      this.patch(test, { [isTextField(test.field) ? "matching" : test.field]: value });
    }
  }

  protected patch(test: RuleTest, change: Partial<RuleTest>): void {
    this.tests.update((tests) => tests.map((t) => (t.key === test.key ? { ...t, ...change } : t)));
  }

  protected add(): void {
    this.tests.update((tests) => [...tests, newTest()]);
    this.focusAfterRender(".test:last-child select");
  }

  protected remove(test: RuleTest): void {
    this.tests.update((tests) => tests.filter((t) => t.key !== test.key));
    this.focusAfterRender(".add");
  }

  private focusAfterRender(selector: string): void {
    afterNextRender(() => this.host.querySelector<HTMLElement>(selector)?.focus(), {
      injector: this.injector,
    });
  }
}
