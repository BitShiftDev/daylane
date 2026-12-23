import { Component, computed, inject, input } from "@angular/core";

import type { SignedInAccount } from "./account-api";
import { accountMarks } from "./account-marks";
import { SessionStore } from "./session-store";

/** Runde Marke mit Kürzel, an der ein Konto auf einen Blick zu erkennen ist. Schmuck neben Name oder Adresse. */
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
      background: hsl(var(--hue) 45% 36%);
      color: #ffffff;
      font-size: 0.8rem;
      font-weight: 700;
      letter-spacing: 0.02em;
    }
  `,
  host: { "aria-hidden": "true", "[style.--hue]": "mark()?.hue" },
})
export class AccountMark {
  private readonly session = inject(SessionStore);

  readonly account = input.required<SignedInAccount>();

  protected readonly mark = computed(() =>
    accountMarks(this.session.accounts()).get(this.account().id),
  );
}
