import { DestroyRef, Service, computed, inject, resource, signal } from "@angular/core";
import { listen } from "@tauri-apps/api/event";

import { CommandError, toCommandError } from "../../shared/command-error";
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
    loader: () => this.api.job(),
  });

  /** Aus Ereignissen; gilt vor dem gelesenen Stand. `null`: Meldung geschlossen. */
  private readonly live = signal<RuleJob | null | undefined>(undefined);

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
    const unlisten = listen<RuleJob>(RULE_JOB_EVENT, (event) => this.live.set(event.payload));
    inject(DestroyRef).onDestroy(() => {
      void unlisten.then((stop) => stop()).catch(() => undefined);
    });
  }

  /** `false`, wenn der Lauf nicht beginnen konnte; den Grund nennt `error`. */
  start(ruleId: string | null, folderId: string): Promise<boolean> {
    return this.begin("sort", () => this.api.startRun(ruleId, folderId));
  }

  undo(runId: string): Promise<boolean> {
    return this.begin("undo", () => this.api.undoRun(runId));
  }

  loadTexts(ruleId: string | null, folderId: string): Promise<boolean> {
    return this.begin("load", () => this.api.loadTexts(ruleId, folderId));
  }

  async cancel(): Promise<void> {
    try {
      await this.api.cancelJob();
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

  private async begin(kind: RuleJob["kind"], send: () => Promise<RuleJob>): Promise<boolean> {
    this.errorState.set(null);
    try {
      const job = await send();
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
