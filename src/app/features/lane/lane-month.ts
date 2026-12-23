import { Component, computed, input, output } from "@angular/core";

import { Icon } from "../../shared/icons/icon";
import { SKY } from "./lane-colors";
import { HourWindow, LaneDay, LaneSlip, clockLabel, percentAt } from "./lane-layout";
import { describe } from "./lane-track";

/** So viele Zeilen hat ein Tag; ist mehr los, sagt die letzte, wie viel fehlt. */
const LINES = 3;

const WEEKDAY = new Intl.DateTimeFormat("de-DE", { weekday: "long" });

/** Ein Tag des Monats, wie `LaneCalendar` ihn aufbereitet. */
export interface MonthDay {
  layout: LaneDay;
  isToday: boolean;
  isPast: boolean;
  slips: readonly LaneSlip[];
  /** Vollständiges Datum. */
  label: string;
}

/**
 * Der Monat als Raster: je Tag eine kleine Zeitspur mit den Terminen als
 * Blöcken, darunter Termine und eingeplante Mails als Zeilen. Der Tag selbst
 * ist ein Knopf und öffnet seine große Spur.
 */
@Component({
  selector: "app-lane-month",
  imports: [Icon],
  template: `
    <div class="weekdays" aria-hidden="true">
      @for (name of weekdays(); track name) {
        <span>{{ name.slice(0, 2) }}</span>
      }
    </div>
    <div class="days">
      @for (cell of cells(); track cell.key) {
        <div
          class="day"
          role="group"
          [attr.aria-label]="cell.label"
          [class.today]="cell.isToday"
          [class.past]="cell.isPast"
          [class.outside]="cell.isOutside"
        >
          <button
            type="button"
            class="date"
            title="Diesen Tag öffnen"
            [attr.aria-label]="cell.label + ', ' + cell.summary + ', öffnen'"
            (click)="dayPicked.emit(cell.date)"
          >
            <b>{{ cell.date.getDate() }}</b>
            <span class="strip" [style.background]="sky()">
              @for (block of cell.blocks; track block.id) {
                <i
                  [style.left.%]="block.left"
                  [style.width.%]="block.width"
                  [style.background]="block.fill"
                ></i>
              }
              @for (slip of cell.marks; track slip.id) {
                <i class="mark" [style.left.%]="slip.left"></i>
              }
            </span>
          </button>
          <ul>
            @for (line of cell.lines; track line.id) {
              <li>
                @if (line.mail) {
                  <button
                    type="button"
                    class="line"
                    [title]="line.label"
                    [attr.aria-label]="line.label"
                    (click)="mailPicked.emit(line.id)"
                  >
                    <dl-icon name="mail" [size]="13" />
                    <span>{{ line.title }}</span>
                  </button>
                } @else {
                  <button
                    type="button"
                    class="line {{ line.state }}"
                    [style.--fill]="line.fill"
                    [title]="line.label"
                    [attr.aria-label]="line.label"
                    [attr.aria-current]="line.id === selectedId() ? 'true' : null"
                    [attr.data-event-id]="line.id"
                    (click)="eventPicked.emit(line.id)"
                  >
                    <i></i>
                    <span>{{ line.title }}</span>
                  </button>
                }
              </li>
            }
          </ul>
          @if (cell.hidden > 0) {
            <button
              type="button"
              class="line rest"
              [attr.aria-label]="cell.hidden + ' weitere am ' + cell.label"
              (click)="dayPicked.emit(cell.date)"
            >
              +{{ cell.hidden }} weitere
            </button>
          }
        </div>
      }
    </div>
  `,
  styleUrl: "./lane-month.css",
})
export class LaneMonth {
  readonly days = input.required<readonly MonthDay[]>();
  /** Gezeigter Monat, 0 bis 11; Tage davor und danach treten zurück. */
  readonly month = input.required<number>();
  readonly window = input.required<HourWindow>();
  readonly selectedId = input<string | null>(null);

  readonly dayPicked = output<Date>();
  readonly eventPicked = output<string>();
  readonly mailPicked = output<string>();

  protected readonly weekdays = computed(() =>
    this.days()
      .slice(0, 7)
      .map((day) => WEEKDAY.format(day.layout.date)),
  );

  protected readonly sky = computed(() => {
    const { from, to } = this.window();
    const colors = SKY.slice(from, to).map((c) => `light-dark(${c}, color-mix(in srgb, ${c} 32%, var(--bg)))`);
    return `linear-gradient(to right, ${colors.join(", ")})`;
  });

  protected readonly cells = computed(() => {
    const window = this.window();
    return this.days().map(({ layout, slips, ...day }) => {
      const events = [...layout.allDay, ...layout.timed].map((item) => ({
        ...describe(item),
        mail: false,
        minute: "start" in item ? (item.start as number) : -1,
      }));
      const mails = slips.map((slip) => ({
        id: slip.id,
        mail: true,
        minute: slip.minute,
        title: slip.subject,
        label: `Mail von ${slip.from}: ${slip.subject}, eingeplant für ${clockLabel(slip.minute)} Uhr`,
        fill: "",
        state: "",
      }));
      const all = [...events, ...mails].sort((a, b) => a.minute - b.minute);
      const lines = all.length > LINES ? all.slice(0, LINES - 1) : all;
      return {
        ...day,
        key: layout.key,
        date: layout.date,
        isOutside: layout.date.getMonth() !== this.month(),
        summary: summarize(events.length, mails.length),
        blocks: layout.timed.map((item) => {
          const left = percentAt(item.start, window);
          const { id, fill } = describe(item);
          return { id, fill, left, width: percentAt(item.end, window) - left };
        }),
        marks: slips.map((slip) => ({ id: slip.id, left: percentAt(slip.minute, window) })),
        lines,
        hidden: all.length - lines.length,
      };
    });
  });
}

/** „2 Termine, 1 eingeplante Mail“ oder „nichts geplant“. */
function summarize(events: number, mails: number): string {
  return (
    [
      events > 0 ? `${events} ${events === 1 ? "Termin" : "Termine"}` : "",
      mails > 0 ? `${mails} eingeplante ${mails === 1 ? "Mail" : "Mails"}` : "",
    ]
      .filter(Boolean)
      .join(", ") || "nichts geplant"
  );
}
