import { Service, computed, inject, resource, signal } from "@angular/core";

import {
  AccountApi,
  CommandError,
  SyncSummary,
  toCommandError,
} from "./account-api";

type Busy = "idle" | "signingIn" | "syncing" | "signingOut";

const INBOX_LIMIT = 50;

/** Anmeldestand und Posteingang für die Oberfläche. */
@Service()
export class SessionStore {
  private readonly api = inject(AccountApi);

  readonly status = resource({ loader: () => this.api.authStatus() });

  readonly account = computed(() =>
    this.status.hasValue() ? this.status.value().account : null,
  );

  readonly inbox = resource({
    params: () => this.account()?.id,
    loader: () => this.api.inboxMessages(INBOX_LIMIT),
  });

  private readonly busyState = signal<Busy>("idle");
  readonly busy = this.busyState.asReadonly();

  private readonly errorState = signal<CommandError | null>(null);
  readonly error = this.errorState.asReadonly();

  private readonly lastSyncState = signal<SyncSummary | null>(null);
  readonly lastSync = this.lastSyncState.asReadonly();

  async signIn(): Promise<void> {
    await this.run("signingIn", async () => {
      await this.api.signIn();
      this.lastSyncState.set(null);
      this.status.reload();
    });
  }

  async cancelSignIn(): Promise<void> {
    await this.api.cancelSignIn();
  }

  async signOut(): Promise<void> {
    await this.run("signingOut", async () => {
      await this.api.signOut();
      this.lastSyncState.set(null);
      this.status.reload();
    });
  }

  async syncInbox(): Promise<void> {
    await this.run("syncing", async () => {
      this.lastSyncState.set(await this.api.syncInbox());
      this.inbox.reload();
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
