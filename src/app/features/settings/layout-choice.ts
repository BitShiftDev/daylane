import { Component, input, output } from "@angular/core";

import { texts } from "../../texts/texts";
import type { Layout } from "./settings-api";

/** Wahl der Oberfläche, jede mit einem kleinen Bild ihres Aufbaus. */
@Component({
  selector: "app-layout-choice",
  template: `
    <fieldset>
      <legend>{{ legend }}</legend>
      @for (option of layouts; track option.value) {
        <label>
          <input
            type="radio"
            name="settings-layout"
            [value]="option.value"
            [checked]="option.value === layout()"
            [attr.aria-labelledby]="'settings-layout-' + option.value"
            [attr.aria-describedby]="'settings-layout-hint-' + option.value"
            (change)="picked.emit(option.value)"
          />
          <span class="picture" [class]="option.value" aria-hidden="true">
            <i></i><i></i><i></i>
          </span>
          <span class="name" [id]="'settings-layout-' + option.value">{{ option.label }}</span>
          <span class="hint" [id]="'settings-layout-hint-' + option.value">
            {{ option.hint }}
          </span>
        </label>
      }
    </fieldset>
  `,
  styles: `
    fieldset {
      display: grid;
      grid-template-columns: repeat(2, minmax(0, 17rem));
      gap: 0.9rem;
      margin: 0.3rem 0 0;
      padding: 0;
      border: 0;
    }
    legend {
      margin-bottom: 0.5rem;
      padding: 0;
      color: var(--muted);
    }
    label {
      display: grid;
      grid-template-columns: auto minmax(0, 1fr);
      gap: 0.2rem 0.55rem;
      align-items: center;
      padding: 0.7rem;
      border: 1px solid var(--line);
      border-radius: 12px;
      cursor: pointer;
    }
    label:hover {
      border-color: var(--muted);
    }
    label:has(:checked) {
      border-color: var(--accent);
      box-shadow: 0 0 0 1px var(--accent);
    }
    label:has(:focus-visible) {
      outline: 2px solid var(--accent);
      outline-offset: 3px;
    }
    input {
      order: 1;
      width: 1rem;
      height: 1rem;
      margin: 0;
      outline: none;
      accent-color: var(--accent);
    }
    .name {
      order: 2;
      font-weight: 600;
    }
    .hint {
      order: 3;
      grid-column: 1 / -1;
      color: var(--muted);
      font-size: 0.92em;
      line-height: 1.4;
    }
    .picture {
      display: grid;
      grid-column: 1 / -1;
      gap: 4px;
      height: 5.2rem;
      margin-bottom: 0.4rem;
      padding: 6px;
      border-radius: 7px;
      background: var(--surface);
    }
    .picture i {
      border-radius: 4px;
      background: var(--bg);
    }
    .picture.lane {
      grid-template: 1.7rem minmax(0, 1fr) / 1.9fr 1fr;
    }
    .picture.lane i:first-child {
      grid-column: 1 / -1;
      background: linear-gradient(90deg, var(--sky-8), var(--sky-12) 40%, var(--sky-16) 75%, var(--sky-18));
    }
    .picture.classic {
      grid-template-columns: 1fr 1.6fr 2.6fr;
    }
  `,
})
export class LayoutChoice {
  readonly layout = input.required<Layout>();
  readonly picked = output<Layout>();

  protected readonly legend = texts.settings.general.layout;
  private readonly t = texts.settings.general.layouts;
  protected readonly layouts: readonly { value: Layout; label: string; hint: string }[] = [
    { value: "lane", label: this.t.lane, hint: this.t.laneHint },
    { value: "classic", label: this.t.classic, hint: this.t.classicHint },
  ];
}
