import { Signal, computed, inject, linkedSignal } from "@angular/core";

import { CommandError, toCommandError } from "../../shared/command-error";
import { SessionStore } from "./session-store";

/**
 * Ein Wert, den jedes Konto für sich hat, etwa ein offenes Formular. Wer
 * umschaltet und zurückkommt, findet ihn unverändert vor; mit dem Abmelden
 * geht er verloren. Anlegen im Injection-Kontext.
 */
export class PerAccount<T> {
  private readonly session = inject(SessionStore);

  private readonly values = linkedSignal<readonly string[], ReadonlyMap<string | undefined, T>>({
    source: this.session.accountIds,
    computation: (ids, previous) =>
      new Map([...(previous?.value ?? [])].filter(([id]) => id === undefined || ids.includes(id))),
  });

  /** Wert des gezeigten Kontos. */
  readonly shown: Signal<T> = computed(() => this.of(this.session.account()?.id));

  constructor(private readonly initial: T) {}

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

/**
 * Letzter Fehler einer Ansicht, für jedes Konto einzeln. Eine abgelaufene
 * Anmeldung verschwindet, sobald sich das Konto wieder angemeldet hat.
 */
export class AccountErrors {
  private readonly session = inject(SessionStore);
  private readonly errors = new PerAccount<{ error: CommandError; signIns: number } | null>(null);

  /** Fehler des gezeigten Kontos. */
  readonly shown = computed(() => this.of(this.session.account()?.id));

  of(accountId: string | undefined): CommandError | null {
    const entry = this.errors.of(accountId);
    const renewed = entry !== null && entry.signIns < this.session.signIns(accountId);
    return entry && !(renewed && entry.error.kind === "reauthRequired") ? entry.error : null;
  }

  set(accountId: string | undefined, error: CommandError | null): void {
    this.errors.set(accountId, error && { error, signIns: this.session.signIns(accountId) });
  }

  /** Setzt den Fehler des gezeigten Kontos; ohne Angabe verschwindet er. */
  setShown(error: CommandError | null = null): void {
    this.set(this.session.account()?.id, error);
  }

  /** Netzfehler im Hintergrund bleiben still; nur eine abgelaufene Anmeldung zählt. */
  noteSyncFailed(accountId: string, error: CommandError): void {
    if (error.kind === "reauthRequired") {
      this.set(accountId, error);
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
