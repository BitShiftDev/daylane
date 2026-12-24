import { Component, computed, inject, input } from "@angular/core";

import { texts } from "../../texts/texts";
import { AccountMark } from "./account-mark";
import { SessionStore } from "./session-store";

/**
 * Kleine Marke an einer Zeile, die unter „Alle Konten“ sagt, zu welchem Konto
 * sie gehört. Solange nur eines zu sehen ist, bleibt sie leer.
 */
@Component({
  selector: "app-account-tag",
  imports: [AccountMark],
  template: `
    @if (account(); as account) {
      <app-account-mark [account]="account" [title]="account.email" />
      <span class="visually-hidden">{{ label(account.email) }}</span>
    }
  `,
  styles: `
    :host {
      display: inline-flex;
      flex: none;
      vertical-align: middle;
    }
    :host:empty {
      display: none;
    }
    app-account-mark {
      width: 1.35rem;
      height: 1.35rem;
      font-size: 0.6rem;
    }
  `,
})
export class AccountTag {
  protected readonly label = texts.common.account;
  private readonly session = inject(SessionStore);

  readonly accountId = input.required<string>();

  protected readonly account = computed(() =>
    this.session.joint() ? this.session.find(this.accountId()) : undefined,
  );
}
