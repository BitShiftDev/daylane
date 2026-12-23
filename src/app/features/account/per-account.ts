import { Signal, computed, inject, linkedSignal } from "@angular/core";

import { CommandError, ErrorKind, toCommandError } from "../../shared/command-error";
import type { ShownAccount } from "./own-account";
import { SessionStore } from "./session-store";

/**
 * Ein Wert, den jedes Konto für sich hat, etwa ein offenes Formular. Wer
 * umschaltet und zurückkommt, findet ihn unverändert vor; mit dem Abmelden
 * geht er verloren. Anlegen im Injection-Kontext. `session` sagt, welches
 * Konto gezeigt wird; für Kalender und Kontakte ist es `OwnAccount`.
 */
export class PerAccount<T> {
  private readonly values = linkedSignal<readonly string[], ReadonlyMap<string | undefined, T>>({
    source: () => this.session.accountIds(),
    computation: (ids, previous) =>
      new Map([...(previous?.value ?? [])].filter(([id]) => id === undefined || ids.includes(id))),
  });

  /** Wert des gezeigten Kontos. */
  readonly shown: Signal<T> = computed(() => this.of(this.session.account()?.id));

  constructor(
    private readonly initial: T,
    private readonly session: ShownAccount = inject(SessionStore),
  ) {}

  /** `undefined` steht für den Zustand ohne Konto. */
  of(accountId: string | undefined): T {
    const values = this.values();
    return values.has(accountId) ? (values.get(accountId) as T) : this.initial;
  }

  set(accountId: string | undefined, value: T): void {
    if (this.of(accountId) !== value) {
      this.values.update((values) => new Map(values).set(accountId, value));
    }
  }

  update(accountId: string | undefined, change: (value: T) => T): void {
    this.set(accountId, change(this.of(accountId)));
  }

  /** Setzt den Wert des gezeigten Kontos. */
  setShown(value: T): void {
    this.set(this.session.account()?.id, value);
  }
}

const SOLVED_IN_BROWSER: ReadonlySet<ErrorKind> = new Set(["reauthRequired", "consentRequired"]);
/** Darauf zu warten hilft nicht. */
const NEEDS_SOMEONE: ReadonlySet<ErrorKind> = new Set([...SOLVED_IN_BROWSER, "noAccess"]);

/**
 * Letzter Fehler einer Ansicht, für jedes Konto einzeln. Eine abgelaufene
 * Anmeldung und eine fehlende Zustimmung verschwinden, sobald sich das Konto
 * wieder angemeldet oder zugestimmt hat.
 */
export class AccountErrors {
  private readonly errors: PerAccount<{ error: CommandError; signIns: number } | null>;

  /** Fehler des gezeigten Kontos. */
  readonly shown = computed(() => this.of(this.session.account()?.id));

  constructor(private readonly session: ShownAccount = inject(SessionStore)) {
    this.errors = new PerAccount<{ error: CommandError; signIns: number } | null>(null, session);
  }

  of(accountId: string | undefined): CommandError | null {
    const entry = this.errors.of(accountId);
    const renewed = entry !== null && entry.signIns < this.session.signIns(accountId);
    return entry && !(renewed && SOLVED_IN_BROWSER.has(entry.error.kind)) ? entry.error : null;
  }

  set(accountId: string | undefined, error: CommandError | null): void {
    this.errors.set(accountId, error && { error, signIns: this.session.signIns(accountId) });
  }

  /** Setzt den Fehler des gezeigten Kontos; ohne Angabe verschwindet er. */
  setShown(error: CommandError | null = null): void {
    this.set(this.session.account()?.id, error);
  }

  /** Netzfehler im Hintergrund bleiben still; nur was jemand beheben muss, zählt. */
  noteSyncFailed(accountId: string, error: CommandError): void {
    if (NEEDS_SOMEONE.has(error.kind)) {
      this.set(accountId, error);
    }
  }

  /** Der Abgleich klappt wieder; ein anderer Fehler der Ansicht bleibt stehen. */
  noteSynced(accountId: string): void {
    const kind = this.of(accountId)?.kind;
    if (kind && NEEDS_SOMEONE.has(kind)) {
      this.set(accountId, null);
    }
  }

  /**
   * Führt `action` für das gezeigte Konto aus und merkt sich bei ihm, woran es
   * scheiterte; `false`, wenn es scheiterte. Alles in `action` gehört zu dem
   * übergebenen Konto, auch wenn inzwischen jemand umschaltet.
   */
  async attempt(action: (accountId: string) => Promise<unknown>): Promise<boolean> {
    const shown = this.session.account()?.id;
    this.set(shown, null);
    try {
      await action(this.session.requireAccountId());
      return true;
    } catch (error) {
      this.set(shown, toCommandError(error));
      return false;
    }
  }
}
