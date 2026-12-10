import { Service, computed, inject, resource, signal } from "@angular/core";

import { CommandError, toCommandError } from "../../shared/command-error";
import { AccountApi } from "./account-api";

type Busy = "idle" | "signingIn" | "signingOut";

/** Anmeldestand für die Oberfläche. */
@Service()
export class SessionStore {
  private readonly api = inject(AccountApi);

  readonly status = resource({ loader: () => this.api.authStatus() });

  readonly account = computed(() =>
    this.status.hasValue() ? this.status.value().account : null,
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
      await this.api.signOut();
      this.status.reload();
    });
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
