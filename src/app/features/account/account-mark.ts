import { Component, computed, inject, input } from "@angular/core";

import type { SignedInAccount } from "./account-api";
import { accountMarks } from "./account-marks";
import { SessionStore } from "./session-store";

/**
 * Marke mit Kürzel, an der ein Konto auf einen Blick zu erkennen ist: rund,
 * bei einem geteilten Postfach eckig. Schmuck neben Name oder Adresse.
 */
@Component({
  selector: "app-account-mark",
  template: `{{ mark()?.initials }}`,
  styles: `
    :host {
      display: inline-grid;
      flex: none;
      place-items: center;
      width: 2rem;
      height: 2rem;
      border-radius: 50%;
      background: var(--account-bg);
      color: var(--account-fg);
      font-size: 0.8rem;
      font-weight: 700;
      letter-spacing: 0.02em;
    }
    :host(.shared) {
      border-radius: 28%;
    }
  `,
  host: {
    class: "dl-hue",
    "aria-hidden": "true",
    "[class.shared]": "account().mailbox !== null",
    "[style.--hue]": "mark()?.hue",
  },
})
export class AccountMark {
  private readonly session = inject(SessionStore);

  readonly account = input.required<SignedInAccount>();

  protected readonly mark = computed(() =>
    accountMarks(this.session.byAge()).get(this.account().id),
  );
}
