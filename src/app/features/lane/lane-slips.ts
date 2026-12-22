import { Component, computed, input, output } from "@angular/core";

import { Icon } from "../../shared/icons/icon";
import type { LaneSlip } from "./lane-layout";
import { startMailDrag } from "./mail-drag";

/** Ein Zettel mit seinem Platz; `left`, `at` und `width` in Prozent der Spur. */
export interface SlipView extends LaneSlip {
  left: number;
  width: number;
  row: number;
  /** Stelle der Uhrzeit; am rechten Rand rückt der Zettel nach links davon weg. */
  at: number;
  time: string;
  /** Die Zeit ist da oder schon vorbei. */
  due: boolean;
}

/** Eingeplante Mails unter den Terminen einer Spur, zum Öffnen und Verschieben. */
@Component({
  selector: "app-lane-slips",
  imports: [Icon],
  template: `
    @for (slip of views(); track slip.id) {
      <span
        class="stem"
        [class.due]="slip.due"
        [style.left.%]="slip.at"
        [style.--row]="slip.row"
      ></span>
      <div
        class="slip"
        draggable="true"
        [class.due]="slip.due"
        [style.left.%]="slip.left"
        [style.width]="compact() ? null : slip.width + '%'"
        [style.--row]="slip.row"
        (dragstart)="drag($event, slip.id)"
      >
        <button
          type="button"
          [title]="slip.label"
          [attr.aria-label]="slip.label"
          [attr.data-mail-id]="slip.id"
          (click)="picked.emit(slip.id)"
        >
          @if (compact()) {
            <dl-icon name="mail" [size]="14" />
          } @else {
            <b>{{ slip.time }} {{ slip.from }}</b>
            <span>{{ slip.subject }}</span>
          }
        </button>
      </div>
    }
  `,
  styleUrl: "./lane-slips.css",
  host: {
    role: "group",
    "aria-label": "Eingeplante Mails",
    "[class.compact]": "compact()",
    "[class.tight]": "tight()",
  },
})
export class LaneSlips {
  readonly slips = input.required<readonly SlipView[]>();
  /** Nur ein Symbol je Mail, für die Woche. */
  readonly compact = input(false);
  /** Einzeilig, wenn viele übereinander liegen. */
  readonly tight = input(false);

  readonly picked = output<string>();

  protected readonly views = computed(() =>
    this.slips().map((slip) => ({
      ...slip,
      label: `Mail von ${slip.from}: ${slip.subject}, eingeplant für ${slip.time} Uhr${slip.due ? ", fällig" : ""}`,
    })),
  );

  protected drag(event: DragEvent, messageId: string): void {
    startMailDrag(event, messageId);
  }
}
