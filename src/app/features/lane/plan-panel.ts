import { Component, computed, inject, input, output, signal } from "@angular/core";

import { Clock } from "../../shared/clock";
import { registerShortcuts } from "../../shared/shortcuts/shortcut-service";
import { ComposeStore } from "../mail/compose-store";
import { FreeSlots, slotStart } from "./free-slots";
import { clockLabel, dayKey, minuteOfDay, shiftDays, startOfDay } from "./lane-layout";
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
    <h3 id="plan-title">{{ planned() ? "Hat einen Platz" : "Wann kümmerst du dich darum?" }}</h3>
    @if (planned(); as planned) {
      <p class="planned">Liegt {{ planned }}.</p>
      <button type="button" class="back" (click)="unplanned.emit()">Zurück zu „Angekommen“</button>
      <p class="sub">Verlegen auf</p>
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
                <small>{{ c.context }}, {{ c.length }} frei</small>
              </span>
              <kbd aria-hidden="true">{{ c.key }}</kbd>
            </button>
          </li>
        } @empty {
          <li class="none">In den nächsten Tagen ist zwischen 8 und 18 Uhr nichts frei.</li>
        }
      </ul>
    } @else {
      <p class="none" role="status">
        {{ slots.failed() ? "Der Kalender ließ sich nicht lesen." : "Kalender wird gelesen …" }}
      </p>
    }
    <details>
      <summary>Andere Zeit</summary>
      <form (submit)="choose($event, date.value, time.value)">
        <input #date type="date" aria-label="Tag" required [value]="other().date" [min]="today()" />
        <input #time type="time" aria-label="Uhrzeit" required [value]="other().time" />
        <button type="submit">Einplanen</button>
        @if (problem(); as problem) {
          <p role="alert">{{ problem }}</p>
        }
      </form>
    </details>
  `,
  styleUrl: "./plan-panel.css",
})
export class PlanPanel {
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
      return { date: dayKey(at), time: clockLabel(minuteOfDay(at)) };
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
      this.problem.set("Bitte Tag und Uhrzeit angeben.");
    } else if (start < new Date()) {
      this.problem.set("Dieser Zeitpunkt ist schon vorbei.");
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
