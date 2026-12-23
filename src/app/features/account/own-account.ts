import { Service, Signal, computed, inject } from "@angular/core";

import type { SignedInAccount } from "./account-api";
import { SessionStore } from "./session-store";

/** Welches Konto eine Ansicht zeigt. */
export type ShownAccount = Pick<
  SessionStore,
  "accountIds" | "shows" | "requireAccountId" | "signIns"
> & { readonly account: Signal<SignedInAccount | null> };

/**
 * Das eigene Konto zu dem, was die Oberfläche zeigt. Ein geteiltes Postfach
 * hat nur Mail; Kalender, Kontakte und Abwesenheitsnotiz sind dann die des
 * Kontos, über das es läuft.
 */
@Service()
export class OwnAccount implements ShownAccount {
  private readonly session = inject(SessionStore);

  readonly accountIds = this.session.accountIds;
  readonly account = computed(() => {
    const shown = this.session.account();
    const ownerId = shown?.mailbox?.ownerId;
    return ownerId ? (this.session.byAge().find((a) => a.id === ownerId) ?? null) : shown;
  });

  /** Wie `SessionStore.requireAccountId`. */
  requireAccountId(): string {
    return this.session.ownerOf(this.session.requireAccountId());
  }

  shows(accountId: string): boolean {
    return this.account()?.id === accountId;
  }

  signIns(accountId: string | undefined): number {
    return this.session.signIns(accountId);
  }
}
