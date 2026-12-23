import { Component, DestroyRef, computed, effect, inject, linkedSignal, untracked } from "@angular/core";

import { MailEditor } from "../mail/mail-editor";
import { SettingsStore } from "./settings-store";

/** So lange nach der letzten Eingabe wird die Signatur gespeichert. */
export const SIGNATURE_SAVE_DELAY_MS = 600;

/** Editor für die Signatur; speichert von selbst, spätestens beim Verlassen. */
@Component({
  selector: "app-signature-editor",
  imports: [MailEditor],
  template: `<app-mail-editor label="Signatur" [(value)]="text" (focusout)="save()" />`,
  styles: `
    app-mail-editor {
      --editor-min-height: 7rem;
      max-height: 20rem;
    }
  `,
})
export class SignatureEditor {
  private readonly store = inject(SettingsStore);

  private readonly stored = computed(() => this.store.settings().mail.signature);
  protected readonly text = linkedSignal(() => this.stored());
  private timer: ReturnType<typeof setTimeout> | undefined;

  constructor() {
    effect(() => {
      this.text();
      untracked(() => {
        clearTimeout(this.timer);
        this.timer = setTimeout(() => this.save(), SIGNATURE_SAVE_DELAY_MS);
      });
    });
    inject(DestroyRef).onDestroy(() => this.save());
  }

  protected save(): void {
    clearTimeout(this.timer);
    this.store.update("mail", { signature: this.text() });
  }
}
