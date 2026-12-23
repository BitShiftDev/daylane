import { Service, Signal, computed, inject } from "@angular/core";

import type { SignedInAccount } from "./account-api";
import type { OwnedId } from "./owned";
import { JOINT_VIEW, SessionStore } from "./session-store";

/** Welches Konto eine Ansicht zeigt oder welche. */
export type ShownAccount = Pick<
  SessionStore,
  "accountIds" | "shownIds" | "view" | "joint" | "shows" | "requireAccountId" | "signIns" | "keyOf" | "resolve"
> & { readonly account: Signal<SignedInAccount | null> };

/**
 * Das eigene Konto zu dem, was die Oberfläche zeigt. Ein geteiltes Postfach
 * hat nur Mail; Kalender, Kontakte und Abwesenheitsnotiz sind dann die des
 * Kontos, über das es läuft. Unter „Alle Konten“ sind es die aller eigenen.
 */
@Service()
export class OwnAccount implements ShownAccount {
  private readonly session = inject(SessionStore);

  readonly accountIds = this.session.accountIds;
  readonly joint = this.session.joint;
  readonly account = computed(() => {
    const shown = this.session.account();
    const ownerId = shown?.mailbox?.ownerId;
    return ownerId ? (this.session.byAge().find((a) => a.id === ownerId) ?? null) : shown;
  });

  readonly shownIds = computed<readonly string[]>(
    () => {
      const account = this.account();
      return this.session.joint()
        ? this.session.ownAccounts().map((a) => a.id)
        : account
          ? [account.id]
          : [];
    },
    { equal: (a, b) => a.join("\n") === b.join("\n") },
  );
  readonly view = computed(() => (this.session.joint() ? JOINT_VIEW : this.account()?.id));

  /** Wie `SessionStore.requireAccountId`. */
  requireAccountId(): string {
    return this.session.ownerOf(this.session.requireAccountId());
  }

  shows(accountId: string): boolean {
    return this.shownIds().includes(accountId);
  }

  signIns(accountId: string | undefined): number {
    return this.session.signIns(accountId);
  }

  keyOf(accountId: string, id: string): string {
    return this.session.keyOf(accountId, id);
  }

  /** Wie `SessionStore.resolve`; bei einem geteilten Postfach ist es das Konto dahinter. */
  resolve(key: string): OwnedId {
    const { accountId, id } = this.session.resolve(key);
    return { accountId: this.session.ownerOf(accountId), id };
  }
}
