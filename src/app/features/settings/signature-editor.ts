import { Component, DestroyRef, computed, effect, inject, input, linkedSignal, untracked } from "@angular/core";

import { texts } from "../../texts/texts";
import { MailEditor } from "../mail/mail-editor";
import { SignatureStore } from "./signature-store";

/** So lange nach der letzten Eingabe wird die Signatur gespeichert. */
export const SIGNATURE_SAVE_DELAY_MS = 600;

/** Editor für die Signatur eines Kontos; speichert von selbst, spätestens beim Verlassen. */
@Component({
  selector: "app-signature-editor",
  imports: [MailEditor],
  template: `<app-mail-editor [label]="label" [(value)]="text" (focusout)="save()" />`,
  styles: `
    app-mail-editor {
      --editor-min-height: 7rem;
      max-height: 20rem;
    }
  `,
})
export class SignatureEditor {
  protected readonly label = texts.settings.mail.signature;
  private readonly store = inject(SignatureStore);

  readonly accountId = input.required<string>();

  private readonly stored = computed(() => this.store.of(this.accountId()));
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
    this.store.set(this.accountId(), this.text());
  }
}
