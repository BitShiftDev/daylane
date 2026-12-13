import { Component, computed, input, linkedSignal, output } from "@angular/core";

import { Icon } from "../../shared/icons/icon";

/** Ein Tag im Raster des Mini-Kalenders; `null` füllt die Woche auf. */
interface Day {
  date: Date;
  label: number;
  today: boolean;
  inRange: boolean;
}

/** Kurznamen ab Sonntag, wie `Date.getDay()` zählt. */
const WEEKDAYS = ["So", "Mo", "Di", "Mi", "Do", "Fr", "Sa"];

/** Kurznamen der Wochentage ab `firstDay` (0 = Sonntag). */
export function weekdayLabels(firstDay: number): string[] {
  return WEEKDAYS.map((_, i) => WEEKDAYS[(firstDay + i) % 7]);
}

function startOfDay(d: Date): Date {
  return new Date(d.getFullYear(), d.getMonth(), d.getDate());
}

/**
 * Wochen eines Monats ab `firstDay` (0 = Sonntag, Vorgabe Montag); Tage
 * anderer Monate bleiben leer. `rangeStart` bis ausschließlich `rangeEnd`
 * wird hervorgehoben.
 */
export function monthGrid(
  month: Date,
  today: Date,
  rangeStart: Date | null,
  rangeEnd: Date | null,
  firstDay = 1,
): (Day | null)[][] {
  const first = new Date(month.getFullYear(), month.getMonth(), 1);
  const days = new Date(month.getFullYear(), month.getMonth() + 1, 0).getDate();
  const offset = (first.getDay() - firstDay + 7) % 7;
  const cells: (Day | null)[] = Array.from({ length: offset }, () => null);
  const todayKey = startOfDay(today).getTime();
  for (let n = 1; n <= days; n++) {
    const date = new Date(month.getFullYear(), month.getMonth(), n);
    cells.push({
      date,
      label: n,
      today: date.getTime() === todayKey,
      inRange: !!rangeStart && !!rangeEnd && date >= rangeStart && date < rangeEnd,
    });
  }
  while (cells.length % 7 !== 0) {
    cells.push(null);
  }
  const weeks: (Day | null)[][] = [];
  for (let i = 0; i < cells.length; i += 7) {
    weeks.push(cells.slice(i, i + 7));
  }
  return weeks;
}

/** Monatsübersicht in der Seitenleiste; ein Klick springt zum Tag. */
@Component({
  selector: "app-mini-month",
  imports: [Icon],
  template: `
    <header>
      <h2 id="mini-month-title">{{ title() }}</h2>
      <button type="button" class="quiet" (click)="shift(-1)">
        <dl-icon name="chevron-left" [size]="16" label="Voriger Monat" />
      </button>
      <button type="button" class="quiet" (click)="shift(1)">
        <dl-icon name="chevron-right" [size]="16" label="Nächster Monat" />
      </button>
    </header>
    <table aria-labelledby="mini-month-title">
      <thead>
        <tr>
          @for (day of weekdays(); track day) {
            <th scope="col">{{ day }}</th>
          }
        </tr>
      </thead>
      <tbody>
        @for (week of weeks(); track $index) {
          <tr>
            @for (day of week; track $index) {
              <td>
                @if (day) {
                  <button
                    type="button"
                    [class.today]="day.today"
                    [class.in-range]="day.inRange"
                    [attr.aria-current]="day.today ? 'date' : null"
                    [attr.aria-label]="ariaLabel(day.date)"
                    (click)="picked.emit(day.date)"
                  >
                    {{ day.label }}
                  </button>
                }
              </td>
            }
          </tr>
        }
      </tbody>
    </table>
  `,
  styleUrl: "./mini-month.css",
})
export class MiniMonth {
  /** Tag, dessen Monat gezeigt wird; folgt der Hauptansicht. */
  readonly anchor = input.required<Date>();
  readonly rangeStart = input<Date | null>(null);
  readonly rangeEnd = input<Date | null>(null);
  readonly today = input<Date>(new Date());
  /** Erster Tag der Woche, 0 = Sonntag. */
  readonly firstDay = input(1);
  readonly picked = output<Date>();

  protected readonly weekdays = computed(() => weekdayLabels(this.firstDay()));

  /** Gezeigter Monat; blättern geht unabhängig, bis die Hauptansicht wechselt. */
  protected readonly month = linkedSignal(() => {
    const a = this.anchor();
    return new Date(a.getFullYear(), a.getMonth(), 1);
  });

  protected readonly title = computed(() =>
    new Intl.DateTimeFormat("de-DE", { month: "long", year: "numeric" }).format(this.month()),
  );

  protected readonly weeks = computed(() =>
    monthGrid(this.month(), this.today(), this.rangeStart(), this.rangeEnd(), this.firstDay()),
  );

  protected shift(months: number): void {
    this.month.update((m) => new Date(m.getFullYear(), m.getMonth() + months, 1));
  }

  protected ariaLabel(date: Date): string {
    return new Intl.DateTimeFormat("de-DE", { dateStyle: "full" }).format(date);
  }
}
