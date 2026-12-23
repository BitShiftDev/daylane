import { computed, inject, linkedSignal } from "@angular/core";

import type { CommandError } from "../../shared/command-error";
import { onAccountEvent, onAnyAccountEvent } from "../account/account-events";
import type { ShownAccount } from "../account/own-account";
import { AccountErrors, PerAccount } from "../account/per-account";
import { SessionStore } from "../account/session-store";

/** Was den Abgleich eines Bereichs von dem der anderen unterscheidet. */
export interface AreaSyncOptions<S extends object> {
  /** Gleicht ein Konto sofort ab. */
  run: (accountId: string) => Promise<S>;
  /** Liest nach `run` neu, was der Bereich zeigt. */
  reload: () => void;
  /** Dasselbe nach einem Abgleich im Hintergrund; oft hat sich dabei nichts geändert. */
  reloadChanged: (summary: S) => void;
  /** Ereignisse des Rust-Kerns nach einem Abgleich im Hintergrund. */
  syncedEvent: string;
  failedEvent: string;
}

/**
 * Abgleich eines Bereichs mit dem Anbieter: auf Wunsch und im Hintergrund, ob
 * gerade einer läuft, sein letztes Ergebnis und seine Fehler je Konto.
 * Anlegen im Injection-Kontext.
 */
export class AreaSync<S extends object> {
  private readonly running: PerAccount<number>;
  /** Ein Abgleich eines gezeigten Kontos läuft. */
  readonly syncing = computed(() => this.session.shownIds().some((id) => this.running.of(id) > 0));

  /** Ergebnis des letzten Abgleichs; ein Kontowechsel setzt es zurück. */
  readonly lastSync = linkedSignal<string | undefined, S | null>({
    source: () => this.session.view(),
    computation: () => null,
  });

  /** Stehen über dem Bereich, bis der nächste Abgleich klappt oder jemand sie schließt. */
  readonly errors: AccountErrors;

  constructor(
    private readonly options: AreaSyncOptions<S>,
    private readonly session: ShownAccount = inject(SessionStore),
  ) {
    this.running = new PerAccount(0, session);
    this.errors = new AccountErrors(session);
    onAccountEvent<S>(
      options.syncedEvent,
      (summary) => {
        this.lastSync.set(summary);
        options.reloadChanged(summary);
      },
      session,
    );
    onAnyAccountEvent<CommandError>(options.failedEvent, (error, accountId) =>
      this.errors.noteSyncFailed(accountId, error),
    );
  }

  /** Gleicht alle gezeigten Konten ab; scheitert eines, geht es bei den anderen weiter. */
  async syncAll(): Promise<void> {
    const ids = this.session.shownIds();
    await Promise.all(ids.length > 0 ? ids.map((id) => this.sync(id)) : [this.sync(undefined)]);
  }

  private async sync(account: string | undefined): Promise<void> {
    this.running.update(account, (n) => n + 1);
    await this.errors.attempt(async (accountId) => {
      const summary = await this.options.run(accountId);
      if (this.session.shows(accountId)) {
        this.lastSync.set(summary);
        this.options.reload();
      }
    }, account);
    this.running.update(account, (n) => n - 1);
  }
}
