import { Component, computed, input } from "@angular/core";

import { ICONS, IconName, Shape } from "./icons";

/**
 * Zeichnet ein Icon aus dem Register.
 *
 * Ohne `label` gilt das Icon als Schmuck neben Text und ist für Screenreader
 * unsichtbar. Steht es allein (z. B. in einem Knopf ohne Text), braucht es ein
 * `label`. Die Formen kommen über Attribut-Bindungen, nie per `innerHTML`.
 */
@Component({
  selector: "dl-icon",
  template: `
    <svg
      viewBox="0 0 24 24"
      [attr.width]="size()"
      [attr.height]="size()"
      fill="none"
      stroke="currentColor"
      stroke-width="2"
      stroke-linecap="round"
      stroke-linejoin="round"
      focusable="false"
    >
      @for (s of shapes(); track $index) {
        @switch (s.el) {
          @case ("path") {
            <svg:path [attr.d]="s.d" />
          }
          @case ("line") {
            <svg:line [attr.x1]="s.x1" [attr.y1]="s.y1" [attr.x2]="s.x2" [attr.y2]="s.y2" />
          }
          @case ("circle") {
            <svg:circle [attr.cx]="s.cx" [attr.cy]="s.cy" [attr.r]="s.r" />
          }
          @case ("rect") {
            <svg:rect
              [attr.x]="s.x"
              [attr.y]="s.y"
              [attr.width]="s.width"
              [attr.height]="s.height"
              [attr.rx]="s.rx"
            />
          }
          @case ("polyline") {
            <svg:polyline [attr.points]="s.points" />
          }
          @default never(s);
        }
      }
    </svg>
  `,
  styles: `
    :host {
      display: inline-flex;
      flex: none;
      line-height: 0;
    }
  `,
  host: {
    "[attr.role]": "label() ? 'img' : null",
    "[attr.aria-label]": "label() ?? null",
    "[attr.aria-hidden]": "label() ? null : 'true'",
  },
})
export class Icon {
  readonly name = input.required<IconName>();
  /** Kantenlänge in Pixeln. */
  readonly size = input(20);
  /** Beschriftung für alleinstehende Icons. */
  readonly label = input<string>();

  protected readonly shapes = computed<readonly Shape[]>(() => ICONS[this.name()]);
}
