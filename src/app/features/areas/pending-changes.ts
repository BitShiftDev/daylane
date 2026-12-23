import { computed, inject, resource } from "@angular/core";

import type { ShownAccount } from "../account/own-account";
import { Owned, OwnedId, loadOwned } from "../account/owned";
import { AccountErrors } from "../account/per-account";
import { SessionStore } from "../account/session-store";
import { ChangeArea, PendingChange, PendingChangesApi } from "./pending-changes-api";

/**
 * Eigene Änderungen eines Bereichs, die noch nicht beim Anbieter sind, für die
 * gezeigten Konten. Jeder Bereich legt sich eine an und lädt mit `reload` neu,
 * wenn sich etwas getan hat. Anlegen im Injection-Kontext.
 */
export class PendingChanges {
  private readonly api = inject(PendingChangesApi);

  private readonly list = resource({
    params: () => this.session.shownIds(),
    loader: ({ params: ids }) => loadOwned(ids, (id) => this.api.list(id, this.area)),
  });
  private readonly loaded = computed<(PendingChange & Owned)[]>(() =>
    this.list.hasValue() ? this.list.value() : [],
  );

  /** Vom Anbieter abgelehnt; sie warten auf „Erneut versuchen“ oder „Verwerfen“. */
  readonly failed = computed(() => this.loaded().filter((c) => c.status === "failed"));

  /**
   * Zahl der Änderungen, die schon vergeblich versucht wurden und auf die
   * Verbindung warten. Frische Änderungen zählen nicht; sie gehen gleich raus.
   */
  readonly deferred = computed(
    () => this.loaded().filter((c) => c.status === "queued" && c.attempts > 0).length,
  );

  /** Woran eine Aktion scheiterte; steht mit in der Meldungsleiste des Bereichs. */
  readonly errors: AccountErrors;

  /** `settled` lädt nach `retry` und `discard` neu, was der Bereich zeigt. */
  constructor(
    private readonly area: ChangeArea,
    private readonly settled: () => void,
    private readonly session: ShownAccount = inject(SessionStore),
  ) {
    this.errors = new AccountErrors(session);
  }

  reload(): void {
    this.list.reload();
  }

  async retry({ accountId, id }: OwnedId): Promise<void> {
    await this.settle(accountId, () => this.api.retry(accountId, id));
  }

  /** Verwirft eine Änderung; danach gilt wieder der Stand des Anbieters. */
  async discard({ accountId, id }: OwnedId): Promise<void> {
    await this.settle(accountId, () => this.api.discard(accountId, id));
  }

  private async settle(accountId: string, action: () => Promise<void>): Promise<void> {
    await this.errors.attempt(action, accountId);
    this.reload();
    this.settled();
  }
}
