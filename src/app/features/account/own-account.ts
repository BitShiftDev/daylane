import { Service, Signal, computed, inject } from "@angular/core";

import type { Capabilities, SignedInAccount } from "./account-api";
import type { OwnedId } from "./owned";
import { JOINT_VIEW, SessionStore } from "./session-store";

/** Welches Konto eine Ansicht zeigt oder welche. */
export type ShownAccount = Pick<
  SessionStore,
  "accountIds" | "shownIds" | "view" | "joint" | "shows" | "requireAccountId" | "signIns" | "keyOf" | "resolve"
> & { readonly account: Signal<SignedInAccount | null> };

/**
 * Das eigene Konto zu dem, was die Oberfläche zeigt, für einen Bereich, den
 * nicht jedes Konto hat. Ein geteiltes Postfach hat nur Mail; Kalender,
 * Kontakte und Abwesenheitsnotiz sind dann die des Kontos, über das es läuft.
 * Unter „Alle Konten“ sind es die aller eigenen, die den Bereich haben.
 */
export abstract class OwnAccount implements ShownAccount {
  private readonly session = inject(SessionStore);

  readonly accountIds = this.session.accountIds;
  readonly joint = this.session.joint;

  /** Alle eigenen Konten mit diesem Bereich, gezeigt oder nicht. */
  readonly accounts = computed(() =>
    this.session.ownAccounts().filter((a) => a.capabilities[this.ability]),
  );
  /** `null`, wenn das gezeigte Konto den Bereich nicht hat. */
  readonly account = computed(() => {
    const shown = this.session.account();
    const ownerId = shown && this.session.ownerOf(shown.id);
    const own = this.accounts().find((a) => a.id === ownerId);
    return own ?? (this.session.joint() ? this.accounts()[0] : null) ?? null;
  });

  readonly shownIds = computed<readonly string[]>(
    () => {
      const account = this.account();
      return this.session.joint()
        ? this.accounts().map((a) => a.id)
        : account
          ? [account.id]
          : [];
    },
    { equal: (a, b) => a.join("\n") === b.join("\n") },
  );
  /** Ob es den Bereich für das gibt, was die Oberfläche zeigt. */
  readonly available = computed(() => this.shownIds().length > 0);
  readonly view = computed(() =>
    this.available() ? (this.session.joint() ? JOINT_VIEW : this.account()?.id) : undefined,
  );

  constructor(private readonly ability: keyof Capabilities) {}

  /** Wie `SessionStore.requireAccountId`. */
  requireAccountId(): string {
    return this.account()?.id ?? this.session.ownerOf(this.session.requireAccountId());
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

/** Wessen Kalender zu sehen ist. */
@Service()
export class CalendarAccount extends OwnAccount {
  constructor() {
    super("calendar");
  }
}

/** Wessen Kontakte zu sehen sind. */
@Service()
export class ContactsAccount extends OwnAccount {
  constructor() {
    super("contacts");
  }
}

/** Wessen Abwesenheitsnotiz gemeint ist. */
@Service()
export class AutoReplyAccount extends OwnAccount {
  constructor() {
    super("autoReply");
  }
}
