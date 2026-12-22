import { Service, computed, inject, linkedSignal, resource, signal } from "@angular/core";

import { CommandError, toCommandError } from "../../shared/command-error";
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
    loader: () => this.api.rules(),
  });

  /** `null`, bis die Regeln gelesen sind. Umsortieren und Pausieren zeigen sich hier sofort. */
  private readonly list = linkedSignal<MailRule[] | null, MailRule[] | null>({
    source: () => (this.stored.hasValue() ? this.stored.value() : null),
    computation: (rules, previous) =>
      rules ?? (this.session.account() ? (previous?.value ?? null) : null),
  });
  readonly rules = this.list.asReadonly();

  private readonly actionError = signal<CommandError | null>(null);
  /** Warum das Lesen oder die letzte Änderung fehlschlug. */
  readonly error = computed(() => this.actionError() ?? resourceError(this.stored.error()));

  /** Änderungen hintereinander, damit keine ältere eine neuere überholt. */
  private queue: Promise<void> = Promise.resolve();

  /** Speichert und gibt die ID zurück; ein Fehler geht an den Editor. */
  async save(id: string | null, name: string, definition: RuleDefinition): Promise<string> {
    await this.queue;
    const saved = await this.api.save(id, name, definition);
    // Erst mit der neuen Liste zurück, damit der Fokus auf ihre Zeile kann.
    await this.refresh();
    return saved;
  }

  /** Lädt Regeln aus einer Sicherung dazu und gibt ihre Zahl zurück; ein Fehler geht an den Aufrufer. */
  async import(rules: readonly RuleToLoad[]): Promise<number> {
    await this.queue;
    const count = await this.api.importRules(rules);
    await this.refresh();
    return count;
  }

  delete(id: string): Promise<void> {
    return this.change(
      (rules) => rules.filter((r) => r.id !== id),
      () => this.api.delete(id),
    );
  }

  enable(id: string, enabled: boolean): Promise<void> {
    return this.change(
      (rules) => rules.map((r) => (r.id === id ? { ...r, enabled } : r)),
      () => this.api.enable(id, enabled),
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
      () => this.api.order(moved.map((r) => r.id)),
    );
    return to;
  }

  /** Liest die Regeln neu, etwa weil inzwischen ein Zielordner fehlen kann. */
  refresh(): Promise<void> {
    this.queue = this.queue.then(() => this.reload());
    return this.queue;
  }

  dismissError(): void {
    this.actionError.set(null);
  }

  /** Zeigt die Änderung sofort; schlägt sie fehl, gilt wieder der gespeicherte Stand. */
  private change(
    show: (rules: MailRule[]) => MailRule[],
    send: () => Promise<void>,
  ): Promise<void> {
    this.actionError.set(null);
    this.list.update((rules) => rules && show(rules));
    this.queue = this.queue.then(async () => {
      try {
        await send();
      } catch (error) {
        this.actionError.set(toCommandError(error));
        await this.reload();
      }
    });
    return this.queue;
  }

  private async reload(): Promise<void> {
    try {
      this.list.set(await this.api.rules());
    } catch (error) {
      this.actionError.set(toCommandError(error));
    }
  }
}
