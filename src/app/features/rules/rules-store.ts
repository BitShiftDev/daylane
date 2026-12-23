import { Service, computed, inject, linkedSignal, resource } from "@angular/core";

import { toCommandError } from "../../shared/command-error";
import { AccountErrors } from "../account/per-account";
import { SessionStore } from "../account/session-store";
import { resourceError } from "../mail/mail-store";
import { MailRule, RuleDefinition, RuleToLoad, RulesApi } from "./rules-api";

/** Die Mail-Regeln des Kontos in ihrer Reihenfolge. */
@Service()
export class RulesStore {
  private readonly api = inject(RulesApi);
  private readonly session = inject(SessionStore);

  private readonly stored = resource({
    params: () => this.session.account()?.id,
    loader: ({ params: accountId }) => this.api.rules(accountId),
  });

  /** `null`, bis die Regeln gelesen sind. Umsortieren und Pausieren zeigen sich hier sofort. */
  private readonly list = linkedSignal<
    { accountId: string | undefined; rules: MailRule[] | null },
    MailRule[] | null
  >({
    source: () => ({
      accountId: this.session.account()?.id,
      rules: this.stored.hasValue() ? this.stored.value() : null,
    }),
    computation: ({ accountId, rules }, previous) =>
      rules ?? (previous && previous.source.accountId === accountId ? previous.value : null),
  });
  readonly rules = this.list.asReadonly();

  private readonly errors = new AccountErrors();
  /** Warum das Lesen oder die letzte Änderung fehlschlug. */
  readonly error = computed(() => this.errors.shown() ?? resourceError(this.stored.error()));

  /** Änderungen hintereinander, damit keine ältere eine neuere überholt. */
  private queue: Promise<void> = Promise.resolve();

  /** Speichert und gibt die ID zurück; ein Fehler geht an den Editor. */
  async save(id: string | null, name: string, definition: RuleDefinition): Promise<string> {
    const accountId = this.session.requireAccountId();
    await this.queue;
    const saved = await this.api.save(accountId, id, name, definition);
    // Erst mit der neuen Liste zurück, damit der Fokus auf ihre Zeile kann.
    await this.refresh();
    return saved;
  }

  /** Lädt Regeln aus einer Sicherung dazu und gibt ihre Zahl zurück; ein Fehler geht an den Aufrufer. */
  async import(rules: readonly RuleToLoad[]): Promise<number> {
    const accountId = this.session.requireAccountId();
    await this.queue;
    const count = await this.api.importRules(accountId, rules);
    await this.refresh();
    return count;
  }

  delete(id: string): Promise<void> {
    return this.change(
      (rules) => rules.filter((r) => r.id !== id),
      (accountId) => this.api.delete(accountId, id),
    );
  }

  enable(id: string, enabled: boolean): Promise<void> {
    return this.change(
      (rules) => rules.map((r) => (r.id === id ? { ...r, enabled } : r)),
      (accountId) => this.api.enable(accountId, id, enabled),
    );
  }

  /** Verschiebt eine Regel um `offset` Plätze; gibt ihren neuen Platz ab 0 zurück. */
  move(id: string, offset: number): number {
    const rules = this.list() ?? [];
    const from = rules.findIndex((r) => r.id === id);
    const to = from + offset;
    if (from === -1 || to < 0 || to >= rules.length) {
      return from;
    }
    const moved = rules.filter((r) => r.id !== id);
    moved.splice(to, 0, rules[from]);
    void this.change(
      () => moved,
      (accountId) =>
        this.api.order(
          accountId,
          moved.map((r) => r.id),
        ),
    );
    return to;
  }

  /** Liest die Regeln neu, etwa weil inzwischen ein Zielordner fehlen kann. */
  refresh(): Promise<void> {
    const accountId = this.session.account()?.id;
    if (accountId) {
      this.queue = this.queue.then(() => this.reload(accountId));
    }
    return this.queue;
  }

  dismissError(): void {
    this.errors.setShown();
  }

  /** Zeigt die Änderung sofort; schlägt sie fehl, gilt wieder der gespeicherte Stand. */
  private change(
    show: (rules: MailRule[]) => MailRule[],
    send: (accountId: string) => Promise<void>,
  ): Promise<void> {
    const accountId = this.session.account()?.id;
    if (!accountId) {
      return this.queue;
    }
    this.errors.set(accountId, null);
    this.list.update((rules) => rules && show(rules));
    this.queue = this.queue.then(async () => {
      try {
        await send(accountId);
      } catch (error) {
        this.errors.set(accountId, toCommandError(error));
        await this.reload(accountId);
      }
    });
    return this.queue;
  }

  private async reload(accountId: string): Promise<void> {
    try {
      const rules = await this.api.rules(accountId);
      if (this.session.shows(accountId)) {
        this.list.set(rules);
      }
    } catch (error) {
      this.errors.set(accountId, toCommandError(error));
    }
  }
}
