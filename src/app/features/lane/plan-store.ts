import { Service, computed, inject, linkedSignal, resource } from "@angular/core";

import { Clock } from "../../shared/clock";
import { SessionStore } from "../account/session-store";
import { MailActionsStore } from "../mail/mail-actions-store";
import { MailStore } from "../mail/mail-store";
import { conversationSubject } from "../mail/subject";
import { LaneSlip, dayKey, minuteOfDay } from "./lane-layout";
import { MailPlan, PlanApi, planTime } from "./plan-api";

interface Loaded {
  account: string | undefined;
  /** `null`, bis die Plätze zum ersten Mal gelesen sind. */
  plans: MailPlan[] | null;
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

  private readonly accountId = computed(() => this.session.account()?.id);

  /** Liest neu, sobald sich an den Mails etwas geändert hat. */
  private readonly plans = resource({
    params: () => {
      const account = this.accountId();
      return account ? { account, revision: this.mail.revision() } : undefined;
    },
    loader: ({ params }) => this.api.plans(params.account),
  });

  /** Bleibt beim Neulesen stehen und nimmt eigene Änderungen sofort auf. */
  private readonly loaded = linkedSignal<Loaded, Loaded>({
    source: () => ({
      account: this.accountId(),
      plans: this.plans.hasValue() ? this.plans.value() : this.plans.error() ? [] : null,
    }),
    computation: (current, previous) =>
      current.plans === null && previous && previous.value.account === current.account
        ? previous.value
        : current,
  });

  /** Die Plätze sind gelesen (oder lassen sich nicht lesen). */
  readonly ready = computed(() => this.loaded().plans !== null);

  private readonly todayKey = computed(() => dayKey(this.clock.now()));

  /** Geltende Plätze je Mail-ID, früheste zuerst. */
  readonly active = computed<ReadonlyMap<string, MailPlan>>(() => {
    const today = this.todayKey();
    return new Map(
      (this.loaded().plans ?? [])
        .filter((p) => dayKey(new Date(p.start)) >= today)
        .sort((a, b) => a.start.localeCompare(b.start))
        .map((p) => [p.messageId, p]),
    );
  });

  private readonly byDay = computed(() => {
    const days = new Map<string, LaneSlip[]>();
    for (const plan of this.active().values()) {
      const start = new Date(plan.start);
      const key = dayKey(start);
      const slip = {
        id: plan.messageId,
        minute: minuteOfDay(start),
        from: plan.fromName || plan.fromAddress || "Unbekannter Absender",
        subject: conversationSubject(plan.subject) || "(kein Betreff)",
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
  put(plan: MailPlan): void {
    this.patch((plans) => [...plans.filter((p) => p.messageId !== plan.messageId), plan]);
  }

  /** Nimmt Mails sofort von der Spur; gespeichert wird extra. */
  remove(messageIds: readonly string[]): void {
    this.patch((plans) => plans.filter((p) => !messageIds.includes(p.messageId)));
  }

  /** Verlegt eine eingeplante Mail. */
  async move(messageId: string, start: Date): Promise<void> {
    const plan = this.active().get(messageId);
    if (plan) {
      this.put({ ...plan, start: planTime(start) });
      await this.actions.change(() =>
        this.api.plan(this.session.requireAccountId(), messageId, planTime(start)),
      );
    }
  }

  private patch(change: (plans: MailPlan[]) => MailPlan[]): void {
    this.loaded.update((l) => (l.plans ? { ...l, plans: change(l.plans) } : l));
  }
}

const NONE: readonly LaneSlip[] = [];
