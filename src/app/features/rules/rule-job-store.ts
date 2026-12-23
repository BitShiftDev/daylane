import { Service, computed, inject, resource } from "@angular/core";

import { onAnyAccountEvent } from "../account/account-events";
import { AccountErrors, PerAccount } from "../account/per-account";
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
  private readonly live = new PerAccount<RuleJob | null | undefined>(undefined);

  readonly job = computed<RuleJob | null>(() => {
    if (!this.session.account()) {
      return null;
    }
    const live = this.live.shown();
    return live !== undefined ? live : this.stored.hasValue() ? this.stored.value() : null;
  });

  readonly active = computed(() => {
    const status = this.job()?.status;
    return status === "running" || status === "waiting";
  });

  private readonly errors = new AccountErrors();
  /** Warum sich ein Lauf nicht starten ließ. */
  readonly error = this.errors.shown;

  constructor() {
    onAnyAccountEvent<RuleJob>(RULE_JOB_EVENT, (job, accountId) => this.live.set(accountId, job));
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
    await this.errors.attempt((accountId) => this.api.cancelJob(accountId));
  }

  /** Schließt die Meldung zu einem beendeten Lauf. */
  dismiss(): void {
    this.live.setShown(null);
  }

  dismissError(): void {
    this.errors.setShown();
  }

  private begin(
    kind: RuleJob["kind"],
    send: (accountId: string) => Promise<RuleJob>,
  ): Promise<boolean> {
    return this.errors.attempt(async (accountId) => {
      const job = await send(accountId);
      // Ein kurzer Lauf kann schon gemeldet haben, dass er fertig ist.
      const live = this.live.of(accountId);
      if (live?.runId !== job.runId || live.kind !== kind) {
        this.live.set(accountId, job);
      }
    });
  }
}
