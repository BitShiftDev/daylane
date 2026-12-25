import { Component, computed, inject, input, output, signal } from "@angular/core";

import { Clock } from "../../shared/clock";
import { registerShortcuts } from "../../shared/shortcuts/shortcut-service";
import { texts } from "../../texts/texts";
import { ComposeStore } from "../mail/compose-store";
import { FIRST_HOUR, FreeSlots, LAST_HOUR, slotStart } from "./free-slots";
import { clockLabel, clockValue, dayKey, minuteOfDay, shiftDays, startOfDay } from "./lane-layout";
import { dayName, durationLabel, planLabel } from "./plan-format";
import { PlanStore } from "./plan-store";

/**
 * „Wann kümmerst du dich darum?“ neben der offenen Mail: freie Lücken aus dem
 * Kalender (Klick oder Zifferntaste) und jede andere Zeit über ein kleines
 * Formular, damit das Einplanen auch ohne Maus und ohne Lücke geht.
 */
@Component({
  selector: "app-plan-panel",
  template: `
    <h3 id="plan-title">{{ planned() ? t.planned : t.question }}</h3>
    @if (planned(); as planned) {
      <p class="planned">{{ t.plannedAt(planned) }}</p>
      <button type="button" class="back" (click)="unplanned.emit()">{{ t.back }}</button>
      <p class="sub">{{ t.moveTo }}</p>
    }
    @if (choices(); as choices) {
      <ul aria-labelledby="plan-title">
        @for (c of choices; track c.key) {
          <li>
            <button
              type="button"
              class="slot"
              [attr.aria-keyshortcuts]="c.key"
              (click)="picked.emit(c.start)"
            >
              <span>
                <b>{{ c.when }}</b>
                <small>{{ t.slot(c.context, c.length) }}</small>
              </span>
              <kbd aria-hidden="true">{{ c.key }}</kbd>
            </button>
          </li>
        } @empty {
          <li class="none">{{ noSlots }}</li>
        }
      </ul>
    } @else {
      <p class="none" role="status">
        {{ slots.failed() ? t.failed : t.loading }}
      </p>
    }
    <details>
      <summary>{{ t.otherTime }}</summary>
      <form (submit)="choose($event, date.value, time.value)">
        <input #date type="date" [attr.aria-label]="common.dateField" required [value]="other().date" [min]="today()" />
        <input #time type="time" [attr.aria-label]="common.timeField" required [value]="other().time" />
        <button type="submit">{{ t.submit }}</button>
        @if (problem(); as problem) {
          <p role="alert">{{ problem }}</p>
        }
      </form>
    </details>
  `,
  styleUrl: "./plan-panel.css",
})
export class PlanPanel {
  protected readonly t = texts.lane.plan;
  protected readonly common = texts.common;
  protected readonly noSlots = texts.lane.plan.noSlots(FIRST_HOUR, LAST_HOUR);

  protected readonly slots = inject(FreeSlots);
  private readonly plans = inject(PlanStore);
  private readonly compose = inject(ComposeStore);
  private readonly clock = inject(Clock);

  /** Schlüssel der offenen Mail (`PlanStore.keyOf`). */
  readonly mail = input.required<string>();

  readonly picked = output<Date>();
  /** Die Mail soll zurück zu „Angekommen“. */
  readonly unplanned = output<void>();

  protected readonly problem = signal<string | null>(null);
  protected readonly today = computed(() => dayKey(this.clock.now()));

  private readonly plannedAt = computed(() => {
    const plan = this.plans.active().get(this.mail());
    return plan ? new Date(plan.start) : null;
  });
  protected readonly planned = computed(() => {
    const at = this.plannedAt();
    return at && planLabel(at, this.clock.now());
  });

  /** Vorschläge mit ihrer Ziffer; `null`, solange der Kalender fehlt. */
  protected readonly choices = computed(() => {
    if (!this.slots.ready()) {
      return null;
    }
    const now = this.clock.now();
    const current = this.plannedAt()?.getTime();
    const others = this.slots
      .suggestionsFor(this.mail())
      .map((slot) => ({ slot, start: slotStart(slot) }))
      .filter(({ start }) => start.getTime() !== current);
    return others.map(({ slot, start }, i) => ({
      key: String(i + 1),
      start,
      when: `${dayName(slot.day, now)}, ${clockLabel(slot.start)}`,
      context: slot.context,
      length: durationLabel(slot.end - slot.start),
    }));
  });

  /** Vorgabe für „Andere Zeit“: der jetzige Platz, sonst der nächste Werktag um 9. */
  protected readonly other = computed(
    () => {
      const at = this.plannedAt() ?? nextWorkday(this.today());
      return { date: dayKey(at), time: clockValue(minuteOfDay(at)) };
    },
    { equal: (a, b) => a.date === b.date && a.time === b.time },
  );

  constructor() {
    registerShortcuts({
      mailPlan: (event) => {
        // Mit offenem Formular gehören Ziffern dem Text.
        const choice = this.compose.draft()
          ? undefined
          : this.choices()?.find((c) => c.key === event.key);
        if (!choice) {
          return false;
        }
        this.picked.emit(choice.start);
        return true;
      },
    });
  }

  protected choose(event: Event, date: string, time: string): void {
    event.preventDefault();
    const start = new Date(`${date}T${time}`);
    if (Number.isNaN(start.getTime())) {
      this.problem.set(texts.compose.later.missing);
    } else if (start < new Date()) {
      this.problem.set(texts.compose.later.past);
    } else {
      this.problem.set(null);
      this.picked.emit(start);
    }
  }
}

function nextWorkday(todayKey: string): Date {
  let day = shiftDays(startOfDay(new Date(`${todayKey}T00:00`)), 1);
  while (day.getDay() === 0 || day.getDay() === 6) {
    day = shiftDays(day, 1);
  }
  day.setHours(9);
  return day;
}
