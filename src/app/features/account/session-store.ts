import { Service, computed, inject, resource, signal } from "@angular/core";

import { CommandError, toCommandError } from "../../shared/command-error";
import { Account, AccountApi } from "./account-api";

type Busy = "idle" | "signingIn" | "signingOut";

/** Anmeldestand für die Oberfläche. */
@Service()
export class SessionStore {
  private readonly api = inject(AccountApi);

  readonly status = resource({ loader: () => this.api.authStatus() });

  /** Das Konto, das die Oberfläche zeigt: das zuerst angemeldete. */
  readonly account = computed<Account | null>(() =>
    this.status.hasValue() ? (this.status.value().accounts[0] ?? null) : null,
  );

  private readonly busyState = signal<Busy>("idle");
  readonly busy = this.busyState.asReadonly();

  private readonly errorState = signal<CommandError | null>(null);
  readonly error = this.errorState.asReadonly();

  async signIn(): Promise<void> {
    await this.run("signingIn", async () => {
      await this.api.signIn();
      this.status.reload();
    });
  }

  async cancelSignIn(): Promise<void> {
    await this.api.cancelSignIn();
  }

  async signOut(): Promise<void> {
    await this.run("signingOut", async () => {
      await this.api.signOut(this.requireAccountId());
      this.status.reload();
    });
  }

  /**
   * ID des gezeigten Kontos für eine Aktion; wirft wie der Rust-Kern, wenn
   * keines angemeldet ist. Aktionen mit mehreren Schritten und „Rückgängig“
   * fragen am Anfang einmal, damit alles beim selben Konto bleibt.
   */
  requireAccountId(): string {
    const account = this.account();
    if (!account) {
      throw { kind: "signedOut", message: "Nicht angemeldet" } satisfies CommandError;
    }
    return account.id;
  }

  /** Ob die Oberfläche dieses Konto noch zeigt; für Antworten, auf die eine Aktion gewartet hat. */
  shows(accountId: string): boolean {
    return this.account()?.id === accountId;
  }

  dismissError(): void {
    this.errorState.set(null);
  }

  private async run(busy: Busy, action: () => Promise<void>): Promise<void> {
    this.busyState.set(busy);
    this.errorState.set(null);
    try {
      await action();
    } catch (error) {
      const commandError = toCommandError(error);
      // Abbrechen ist eine Entscheidung, kein Fehler.
      if (commandError.kind !== "cancelled") {
        this.errorState.set(commandError);
      }
    } finally {
      this.busyState.set("idle");
    }
  }
}
