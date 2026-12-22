import { Component, inject } from "@angular/core";

import { calendarColor } from "./calendar-format";
import { CalendarStore } from "./calendar-store";

/** Kalender des Kontos zum Ein- und Ausblenden. */
@Component({
  selector: "app-calendar-list",
  template: `
    <section aria-labelledby="calendars-title">
      <h2 id="calendars-title">Meine Kalender</h2>
      @if (store.calendars.hasValue()) {
        <ul>
          @for (calendar of store.calendars.value(); track calendar.id) {
            <li>
              <label [style.--calendar-color]="calendarColor(calendar)">
                <input
                  type="checkbox"
                  [checked]="!store.hidden().has(calendar.id)"
                  (change)="store.toggleCalendar(calendar.id)"
                />
                <span>{{ calendar.name || "(Ohne Namen)" }}</span>
              </label>
            </li>
          } @empty {
            <li class="muted">Noch keine Kalender abgeglichen.</li>
          }
        </ul>
      }
    </section>
  `,
  styleUrl: "./calendar-list.css",
})
export class CalendarList {
  protected readonly store = inject(CalendarStore);
  protected readonly calendarColor = calendarColor;
}
