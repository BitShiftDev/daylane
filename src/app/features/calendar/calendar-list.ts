import { Component, computed, inject } from "@angular/core";

import { texts } from "../../texts/texts";
import { CalendarAccount } from "../account/own-account";
import { SessionStore } from "../account/session-store";
import { calendarColor } from "./calendar-format";
import { CalendarStore } from "./calendar-store";

/** Kalender zum Ein- und Ausblenden, unter „Alle Konten“ nach Konto. */
@Component({
  selector: "app-calendar-list",
  template: `
    <section aria-labelledby="calendars-title">
      <h2 id="calendars-title">{{ t.calendars }}</h2>
      @if (store.calendars.hasValue()) {
        @for (group of groups(); track group.account) {
          @if (group.account) {
            <h3>{{ group.account }}</h3>
          }
          <ul>
          @for (calendar of group.calendars; track calendar.id) {
            <li>
              <label [style.--calendar-color]="calendarColor(calendar)">
                <input
                  type="checkbox"
                  [checked]="!store.hidden().has(calendar.id)"
                  (change)="store.toggleCalendar(calendar.id)"
                />
                <span>{{ calendar.name || unnamed }}</span>
              </label>
            </li>
          } @empty {
            <li class="muted">{{ t.noCalendars }}</li>
          }
          </ul>
        }
      }
    </section>
  `,
  styleUrl: "./calendar-list.css",
})
export class CalendarList {
  protected readonly t = texts.calendar;
  protected readonly unnamed = texts.common.unnamed;
  protected readonly store = inject(CalendarStore);
  protected readonly calendarColor = calendarColor;
  private readonly own = inject(CalendarAccount);
  private readonly session = inject(SessionStore);

  protected readonly groups = computed(() => {
    const calendars = this.store.calendars.hasValue() ? this.store.calendars.value() : [];
    return this.own.shownIds().map((id) => ({
      account: this.session.shownName(id),
      calendars: calendars.filter((c) => c.accountId === id),
    }));
  });
}
