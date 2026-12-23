import { Service, computed, effect, inject } from "@angular/core";

import { SessionStore } from "../account/session-store";
import { SettingsStore } from "./settings-store";

/** Signaturen als HTML, eine je Konto; leer, wenn ein Konto keine hat. */
@Service()
export class SignatureStore {
  private readonly session = inject(SessionStore);
  private readonly settings = inject(SettingsStore);

  /**
   * Signaturen samt der aus der Zeit mit nur einem Konto. Die gehört dem
   * ersten, solange es noch keine eigene hat.
   */
  private readonly all = computed<Readonly<Record<string, string>>>(() => {
    const { signature, signatures } = this.settings.settings().mail;
    const first = this.session.accountIds()[0];
    return signature && first !== undefined ? { [first]: signature, ...signatures } : signatures;
  });

  constructor() {
    // Die alte Einstellung einmalig umziehen, sobald feststeht, wem sie gehört.
    effect(() => {
      const signatures = this.all();
      if (this.settings.settings().mail.signature && this.session.accountIds().length > 0) {
        this.settings.update("mail", { signature: "", signatures });
      }
    });
  }

  of(accountId: string): string {
    return this.all()[accountId] ?? "";
  }

  set(accountId: string, html: string): void {
    if (html !== this.of(accountId)) {
      this.settings.update("mail", {
        signature: "",
        signatures: { ...this.all(), [accountId]: html },
      });
    }
  }
}
