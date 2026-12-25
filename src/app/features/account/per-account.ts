import { Signal, computed, inject, linkedSignal } from "@angular/core";

import { CommandError, ErrorKind, toCommandError } from "../../shared/command-error";
import type { ShownAccount } from "./own-account";
import { JOINT_VIEW, SessionStore } from "./session-store";

/**
 * Ein Wert, den jedes Konto für sich hat, etwa ein offenes Formular. Wer
 * umschaltet und zurückkommt, findet ihn unverändert vor; mit dem Abmelden
 * geht er verloren. Anlegen im Injection-Kontext. `session` sagt, welches
 * Konto gezeigt wird; für Kalender, Kontakte und Notiz
 * ist es ein `OwnAccount`.
 */
export class PerAccount<T> {
  private readonly values = linkedSignal<readonly string[], ReadonlyMap<string | undefined, T>>({
    source: () => this.session.accountIds(),
    computation: (ids, previous) =>
      new Map([...(previous?.value ?? [])].filter(([id]) => id === undefined || ids.includes(id))),
  });

  /** Wert des gezeigten Kontos. */
  readonly shown: Signal<T> = computed(() => this.of(this.session.account()?.id));
  /** Was bisher gesetzt wurde, für alle Konten. */
  readonly all: Signal<readonly T[]> = computed(() => [...this.values().values()]);

  constructor(
    private readonly initial: T,
    private readonly session: Pick<ShownAccount, "accountIds" | "account"> = inject(SessionStore),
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

/**
 * Wie `PerAccount`, nur hat auch „Alle Konten“ einen eigenen Wert: für
 * Formulare, die dort offen sind und zu irgendeinem Konto gehören können.
 */
export class PerView<T> {
  private readonly single: PerAccount<T>;
  /** Meldet sich ein Konto ab, könnte der Wert zu ihm gehören; dann geht er verloren. */
  private readonly joint = linkedSignal<readonly string[], T>({
    source: () => this.session.accountIds(),
    computation: (ids, previous) =>
      previous?.source.every((id) => ids.includes(id)) ? previous.value : this.initial,
  });

  readonly shown: Signal<T> = computed(() => this.of(this.session.view()));
  readonly all: Signal<readonly T[]> = computed(() => [...this.single.all(), this.joint()]);

  constructor(
    private readonly initial: T,
    private readonly session: ShownAccount = inject(SessionStore),
  ) {
    this.single = new PerAccount(initial, session);
  }

  of(view: string | undefined): T {
    return view === JOINT_VIEW ? this.joint() : this.single.of(view);
  }

  set(view: string | undefined, value: T): void {
    if (view === JOINT_VIEW) {
      this.joint.set(value);
    } else {
      this.single.set(view, value);
    }
  }

  setShown(value: T): void {
    this.set(this.session.view(), value);
  }
}

const SOLVED_IN_BROWSER: ReadonlySet<ErrorKind> = new Set(["reauthRequired", "consentRequired"]);
/** Darauf zu warten hilft nicht. */
const NEEDS_SOMEONE: ReadonlySet<ErrorKind> = new Set([...SOLVED_IN_BROWSER, "noAccess"]);

/** Ein Fehler und das Konto, bei dem er auftrat. */
export interface AccountError {
  /** `undefined` ohne Konto. */
  accountId: string | undefined;
  error: CommandError;
}

/**
 * Letzter Fehler einer Ansicht, für jedes Konto einzeln. Eine abgelaufene
 * Anmeldung und eine fehlende Zustimmung verschwinden, sobald sich das Konto
 * wieder angemeldet oder zugestimmt hat.
 */
export class AccountErrors {
  private readonly errors: PerAccount<{ error: CommandError; signIns: number } | null>;

  /** Fehler des gezeigten Kontos, unter „Alle Konten“ der des ersten, das einen hat. */
  readonly shownFrom = computed<AccountError | null>(() => {
    for (const accountId of this.shownIds()) {
      const error = this.of(accountId);
      if (error) {
        return { accountId, error };
      }
    }
    return null;
  });
  readonly shown = computed(() => this.shownFrom()?.error ?? null);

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

  /** Setzt den Fehler des gezeigten Kontos; ohne Angabe verschwindet, was zu sehen ist. */
  setShown(error: CommandError | null = null): void {
    if (error) {
      this.set(this.session.account()?.id, error);
    } else {
      this.set(this.shownFrom()?.accountId, null);
    }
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
   * Führt `action` für ein Konto aus, ohne Angabe für das gezeigte, und merkt
   * sich bei ihm, woran es scheiterte; `false`, wenn es scheiterte. Alles in
   * `action` gehört zu dem übergebenen Konto, auch wenn inzwischen jemand
   * umschaltet.
   */
  async attempt(
    action: (accountId: string) => Promise<unknown>,
    accountId = this.session.account()?.id,
  ): Promise<boolean> {
    this.set(accountId, null);
    try {
      await action(accountId ?? this.session.requireAccountId());
      return true;
    } catch (error) {
      this.set(accountId, toCommandError(error));
      return false;
    }
  }

  private shownIds(): readonly (string | undefined)[] {
    const ids = this.session.shownIds();
    return ids.length > 0 ? ids : [undefined];
  }
}
