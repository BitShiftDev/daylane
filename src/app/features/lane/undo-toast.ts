import { Component, input, output } from "@angular/core";

import { Icon } from "../../shared/icons/icon";
import { ariaShortcuts, withShortcut } from "../../shared/shortcuts/shortcut-catalog";
import type { UndoStep } from "./mail-undo";

/** Was zuletzt geschah, mit „Rückgängig“; ohne `step` leer. */
@Component({
  selector: "app-undo-toast",
  imports: [Icon],
  template: `
    @if (step(); as step) {
      <div class="card">
        <p>{{ step.text }}</p>
        <button type="button" [title]="title" [attr.aria-keyshortcuts]="keys" (click)="undone.emit()">
          <dl-icon name="undo" [size]="18" />
          Rückgängig
        </button>
        <button type="button" class="symbol" (click)="dismissed.emit()">
          <dl-icon name="close" [size]="18" label="Meldung schließen" />
        </button>
      </div>
    }
  `,
  styleUrl: "./undo-toast.css",
  host: { role: "status" },
})
export class UndoToast {
  readonly step = input<Pick<UndoStep, "text"> | null>(null);

  readonly undone = output<void>();
  readonly dismissed = output<void>();

  protected readonly title = withShortcut("Rückgängig", "mailUndo");
  protected readonly keys = ariaShortcuts("mailUndo");
}
