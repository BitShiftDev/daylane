import {
  Component,
  ElementRef,
  Injector,
  afterNextRender,
  computed,
  inject,
  input,
  linkedSignal,
  output,
} from "@angular/core";

import { Icon } from "../../shared/icons/icon";
import { dateFormat } from "../../texts/format";
import { texts } from "../../texts/texts";

/** Ein Tag im Raster des Mini-Kalenders; `null` füllt die Woche auf. */
interface Day {
  date: Date;
  label: number;
  today: boolean;
  inRange: boolean;
}

/** Kurznamen der Wochentage ab `firstDay` (0 = Sonntag), je zwei Buchstaben. */
export function weekdayLabels(firstDay: number): string[] {
  const format = dateFormat({ weekday: "short" });
  // Der 1. Januar 2023 war ein Sonntag.
  return Array.from({ length: 7 }, (_, i) =>
    format.format(new Date(2023, 0, 1 + firstDay + i)).slice(0, 2),
  );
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

/** Tage, um die eine Pfeiltaste weitergeht. */
const STEPS: Record<string, number> = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -7, ArrowDown: 7 };

/**
 * Monatsübersicht in der Seitenleiste; ein Klick springt zum Tag. Tab erreicht
 * nur einen Tag, zu den anderen führen die Pfeiltasten, Bild ↑/↓ zum Monat davor
 * bzw. danach.
 */
@Component({
  selector: "app-mini-month",
  imports: [Icon],
  template: `
    <header>
      <h2 id="mini-month-title">{{ title() }}</h2>
      <button type="button" class="quiet" (click)="shift(-1)">
        <dl-icon name="chevron-left" [size]="16" [label]="t.previousMonth" />
      </button>
      <button type="button" class="quiet" (click)="shift(1)">
        <dl-icon name="chevron-right" [size]="16" [label]="t.nextMonth" />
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
      <tbody (keydown)="step($event)">
        @for (week of weeks(); track $index) {
          <tr>
            @for (day of week; track $index) {
              <td>
                @if (day) {
                  <button
                    type="button"
                    [class.today]="day.today"
                    [class.in-range]="day.inRange"
                    [attr.data-day]="day.label"
                    [attr.tabindex]="day.label === tabDay() ? 0 : -1"
                    (focus)="tabDay.set(day.label)"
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
  protected readonly t = texts.calendar;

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
    dateFormat({ month: "long", year: "numeric" }).format(this.month()),
  );

  protected readonly weeks = computed(() =>
    monthGrid(this.month(), this.today(), this.rangeStart(), this.rangeEnd(), this.firstDay()),
  );

  /** Der eine Tag, den Tab erreicht: heute, wenn es zu sehen ist, sonst der erste sichtbare. */
  protected readonly tabDay = linkedSignal(() => {
    const days = this.weeks()
      .flat()
      .filter((d) => d !== null);
    const visible = days.filter((d) => d.inRange);
    return (
      visible.find((d) => d.today) ?? visible[0] ?? days.find((d) => d.today) ?? days[0]
    ).label;
  });

  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;
  private readonly injector = inject(Injector);

  protected step(event: KeyboardEvent): void {
    if (event.ctrlKey || event.altKey || event.metaKey || event.shiftKey) {
      return;
    }
    const month = this.month();
    const [year, index, day] = [month.getFullYear(), month.getMonth(), this.tabDay()];
    let target: Date;
    if (event.key in STEPS) {
      target = new Date(year, index, day + STEPS[event.key]);
    } else if (event.key === "PageUp" || event.key === "PageDown") {
      const other = index + (event.key === "PageUp" ? -1 : 1);
      // Den 31. gibt es nicht in jedem Monat.
      target = new Date(year, other, Math.min(day, new Date(year, other + 1, 0).getDate()));
    } else {
      return;
    }
    event.preventDefault();
    if (target.getMonth() !== index) {
      this.month.set(new Date(target.getFullYear(), target.getMonth(), 1));
      // Erst den neuen Monat auswerten lassen; sonst höbe er die Wahl gleich wieder auf.
      this.tabDay();
    }
    this.tabDay.set(target.getDate());
    afterNextRender(
      () => this.host.querySelector<HTMLElement>(`[data-day="${target.getDate()}"]`)?.focus(),
      { injector: this.injector },
    );
  }

  protected shift(months: number): void {
    this.month.update((m) => new Date(m.getFullYear(), m.getMonth() + months, 1));
  }

  protected ariaLabel(date: Date): string {
    return dateFormat({ dateStyle: "full" }).format(date);
  }
}
