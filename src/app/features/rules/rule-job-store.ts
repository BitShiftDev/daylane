import { Service, computed, inject, linkedSignal, resource, signal } from "@angular/core";

import { CommandError, toCommandError } from "../../shared/command-error";
import { onAccountEvent } from "../account/account-events";
import { SessionStore } from "../account/session-store";
import { RULE_JOB_EVENT, RuleJob, RulesApi } from "./rules-api";

/** Der Lauf der Regeln über vorhandene Mails; er läuft weiter, wenn man die Einstellungen verlässt. */
@Service()
export class RuleJobStore {
  private readonly api = inject(RulesApi);
  private readonly session = inject(SessionStore);

  /** Beim ersten Öffnen kann schon einer laufen. */
  private readonly stored = resource({
    params: () => this.session.account()?.id,
    loader: ({ params: accountId }) => this.api.job(accountId),
  });

  /** Aus Ereignissen; gilt vor dem gelesenen Stand. `null`: Meldung geschlossen. */
  private readonly live = linkedSignal<unknown, RuleJob | null | undefined>({
    source: () => this.session.account()?.id,
    computation: () => undefined,
  });

  readonly job = computed<RuleJob | null>(() => {
    if (!this.session.account()) {
      return null;
    }
    const live = this.live();
    return live !== undefined ? live : this.stored.hasValue() ? this.stored.value() : null;
  });

  readonly active = computed(() => {
    const status = this.job()?.status;
    return status === "running" || status === "waiting";
  });

  private readonly errorState = signal<CommandError | null>(null);
  /** Warum sich ein Lauf nicht starten ließ. */
  readonly error = this.errorState.asReadonly();

  constructor() {
    onAccountEvent<RuleJob>(RULE_JOB_EVENT, (job) => this.live.set(job));
  }

  /** `false`, wenn der Lauf nicht beginnen konnte; den Grund nennt `error`. */
  start(ruleId: string | null, folderId: string): Promise<boolean> {
    return this.begin("sort", (accountId) => this.api.startRun(accountId, ruleId, folderId));
  }

  undo(runId: string): Promise<boolean> {
    return this.begin("undo", (accountId) => this.api.undoRun(accountId, runId));
  }

  loadTexts(ruleId: string | null, folderId: string): Promise<boolean> {
    return this.begin("load", (accountId) => this.api.loadTexts(accountId, ruleId, folderId));
  }

  async cancel(): Promise<void> {
    try {
      await this.api.cancelJob(this.session.requireAccountId());
    } catch (error) {
      this.errorState.set(toCommandError(error));
    }
  }

  /** Schließt die Meldung zu einem beendeten Lauf. */
  dismiss(): void {
    this.live.set(null);
  }

  dismissError(): void {
    this.errorState.set(null);
  }

  private async begin(
    kind: RuleJob["kind"],
    send: (accountId: string) => Promise<RuleJob>,
  ): Promise<boolean> {
    this.errorState.set(null);
    try {
      const job = await send(this.session.requireAccountId());
      // Ein kurzer Lauf kann schon gemeldet haben, dass er fertig ist.
      const live = this.live();
      if (live?.runId !== job.runId || live.kind !== kind) {
        this.live.set(job);
      }
      return true;
    } catch (error) {
      this.errorState.set(toCommandError(error));
      return false;
    }
  }
}
