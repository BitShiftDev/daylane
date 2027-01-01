import { Component, DestroyRef, effect, inject, input, linkedSignal, untracked } from "@angular/core";

import { texts } from "../../texts/texts";
import { MailEditor } from "../mail/mail-editor";
import type { Signature } from "./settings-api";
import { SignatureStore } from "./signature-store";

/** So lange nach der letzten Eingabe wird die Signatur gespeichert. */
export const SIGNATURE_SAVE_DELAY_MS = 600;

const MAX_NAME_LENGTH = 100;

/**
 * Name und Text einer Signatur; speichert von selbst, spätestens beim Verlassen.
 * Für eine andere Signatur braucht es einen neuen Editor: Er liest nur den Anfangsstand.
 */
@Component({
  selector: "app-signature-editor",
  imports: [MailEditor],
  template: `
    <div class="name">
      <label for="signature-name">{{ t.name }}</label>
      <input
        #field
        id="signature-name"
        type="text"
        autocomplete="off"
        [maxLength]="maxLength"
        [value]="name()"
        (input)="name.set(field.value)"
      />
    </div>
    <app-mail-editor [label]="t.text" [(value)]="html" />
    <p class="hint">{{ t.textHint }}</p>
  `,
  styleUrl: "./signature-editor.css",
  host: { "(focusout)": "save()" },
})
export class SignatureEditor {
  protected readonly t = texts.settings.signatures;
  protected readonly maxLength = MAX_NAME_LENGTH;
  private readonly store = inject(SignatureStore);

  readonly signature = input.required<Signature>();

  private readonly id = linkedSignal(() => untracked(this.signature).id);
  protected readonly name = linkedSignal(() => untracked(this.signature).name);
  protected readonly html = linkedSignal(() => untracked(this.signature).html);
  private timer: ReturnType<typeof setTimeout> | undefined;

  constructor() {
    effect(() => {
      this.name();
      this.html();
      clearTimeout(this.timer);
      this.timer = setTimeout(() => this.save(), SIGNATURE_SAVE_DELAY_MS);
    });
    inject(DestroyRef).onDestroy(() => this.save());
  }

  protected save(): void {
    clearTimeout(this.timer);
    this.store.change(this.id(), { name: this.name(), html: this.html() });
  }
}
