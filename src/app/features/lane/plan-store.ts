import { Service, computed, inject, linkedSignal, resource } from "@angular/core";

import { Clock } from "../../shared/clock";
import { texts } from "../../texts/texts";
import { Owned, OwnedId, loadOwned } from "../account/owned";
import { SessionStore } from "../account/session-store";
import { MailActionsStore } from "../mail/mail-actions-store";
import { MailStore } from "../mail/mail-store";
import { conversationSubject } from "../mail/subject";
import { LaneSlip, dayKey, minuteOfDay } from "./lane-layout";
import { MailPlan, PlanApi, planTime } from "./plan-api";

/** Ein Platz im Tag und das Konto der Mail. */
export type OwnedPlan = MailPlan & Owned;

interface Loaded {
  accounts: readonly string[];
  /** `null`, bis die Plätze zum ersten Mal gelesen sind. */
  plans: OwnedPlan[] | null;
}

/**
 * Welche Mail wann im Tag liegt. Ein Platz gilt bis zum Ende seines Tags; was
 * dann nicht erledigt ist, steht wieder unter „Angekommen“.
 */
@Service()
export class PlanStore {
  private readonly api = inject(PlanApi);
  private readonly mail = inject(MailStore);
  private readonly actions = inject(MailActionsStore);
  private readonly session = inject(SessionStore);
  private readonly clock = inject(Clock);

  /** Liest neu, sobald sich an den Mails etwas geändert hat. */
  private readonly plans = resource({
    params: () => {
      const ids = this.session.shownIds();
      return ids.length > 0 ? { ids, revision: this.mail.revision() } : undefined;
    },
    loader: ({ params: { ids } }) => loadOwned(ids, (id) => this.api.plans(id)),
  });

  /** Bleibt beim Neulesen stehen und nimmt eigene Änderungen sofort auf. */
  private readonly loaded = linkedSignal<Loaded, Loaded>({
    source: () => ({
      accounts: this.session.shownIds(),
      plans: this.plans.hasValue() ? this.plans.value() : this.plans.error() ? [] : null,
    }),
    computation: (current, previous) =>
      current.plans === null && previous && previous.value.accounts === current.accounts
        ? previous.value
        : current,
  });

  /** Die Plätze sind gelesen (oder lassen sich nicht lesen). */
  readonly ready = computed(() => this.loaded().plans !== null);

  private readonly todayKey = computed(() => dayKey(this.clock.now()));

  /** Woran `active` und die Zettel auf der Spur eine Mail erkennen. */
  keyOf({ accountId, id }: OwnedId): string {
    return this.session.keyOf(accountId, id);
  }

  /** Geltende Plätze je Mail (`keyOf`), früheste zuerst. */
  readonly active = computed<ReadonlyMap<string, OwnedPlan>>(() => {
    const today = this.todayKey();
    return new Map(
      (this.loaded().plans ?? [])
        .filter((p) => dayKey(new Date(p.start)) >= today)
        .sort((a, b) => a.start.localeCompare(b.start))
        .map((p) => [this.keyOfPlan(p), p]),
    );
  });

  private readonly byDay = computed(() => {
    const days = new Map<string, LaneSlip[]>();
    for (const plan of this.active().values()) {
      const start = new Date(plan.start);
      const key = dayKey(start);
      const slip = {
        id: this.keyOfPlan(plan),
        minute: minuteOfDay(start),
        from: plan.fromName || plan.fromAddress || texts.mail.unknownSender,
        subject: conversationSubject(plan.subject) || texts.common.noSubject,
      };
      days.set(key, [...(days.get(key) ?? []), slip]);
    }
    return days;
  });

  /** Eingeplante Mails des Tags `key` (`YYYY-MM-DD`), früheste zuerst. */
  onDay(key: string): readonly LaneSlip[] {
    return this.byDay().get(key) ?? NONE;
  }

  /** Zeigt eine Mail sofort an ihrem Platz; gespeichert wird extra. */
  put(plan: OwnedPlan): void {
    const key = this.keyOfPlan(plan);
    this.patch((plans) => [...plans.filter((p) => this.keyOfPlan(p) !== key), plan]);
  }

  /** Nimmt Mails sofort von der Spur; gespeichert wird extra. */
  remove(messages: readonly OwnedId[]): void {
    const keys = new Set(messages.map((m) => this.keyOf(m)));
    this.patch((plans) => plans.filter((p) => !keys.has(this.keyOfPlan(p))));
  }

  /** Verlegt die eingeplante Mail mit dem Schlüssel `key`. */
  async move(key: string, start: Date): Promise<void> {
    const plan = this.active().get(key);
    if (plan) {
      const { accountId, messageId } = plan;
      this.put({ ...plan, start: planTime(start) });
      await this.actions.change(
        () => this.api.plan(accountId, messageId, planTime(start)),
        accountId,
      );
    }
  }

  private keyOfPlan({ accountId, messageId }: OwnedPlan): string {
    return this.session.keyOf(accountId, messageId);
  }

  private patch(change: (plans: OwnedPlan[]) => OwnedPlan[]): void {
    this.loaded.update((l) => (l.plans ? { ...l, plans: change(l.plans) } : l));
  }
}

const NONE: readonly LaneSlip[] = [];
