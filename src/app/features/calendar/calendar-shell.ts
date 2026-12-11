import { Component, OnInit, computed, inject, viewChild } from "@angular/core";
import { CalendarOptions, FullCalendarComponent, FullCalendarModule } from "@fullcalendar/angular";
import dayGridPlugin from "@fullcalendar/angular/daygrid";
import classicTheme from "@fullcalendar/angular/themes/classic";
import timeGridPlugin from "@fullcalendar/angular/timegrid";
import deLocale from "fullcalendar/locales/de";

import { describeError } from "../../shared/command-error";
import { Icon } from "../../shared/icons/icon";
import { SessionStore } from "../account/session-store";
import { MailApi } from "../mail/mail-api";
import { calendarColor, timeZoneLabel } from "./calendar-format";
import { CalendarStore, CalendarView } from "./calendar-store";
import { EventDetailPanel } from "./event-detail";
import { MiniMonth } from "./mini-month";

/** Knöpfe zum Umschalten der Ansicht. */
const VIEW_BUTTONS: { view: CalendarView; label: string }[] = [
  { view: "timeGridDay", label: "Tag" },
  { view: "timeGridWeek", label: "Woche" },
  { view: "dayGridMonth", label: "Monat" },
];

/**
 * Kalenderansicht: Seitenleiste mit Mini-Monat und Kalenderliste, Tag-,
 * Wochen- oder Monatsansicht (FullCalendar) und rechts die Details des
 * gewählten Termins. Nur lesend; Termine anlegen folgt.
 */
@Component({
  selector: "app-calendar-shell",
  imports: [FullCalendarModule, Icon, MiniMonth, EventDetailPanel],
  templateUrl: "./calendar-shell.html",
  styleUrl: "./calendar-shell.css",
})
export class CalendarShell implements OnInit {
  protected readonly store = inject(CalendarStore);
  protected readonly session = inject(SessionStore);
  private readonly mailApi = inject(MailApi);

  protected readonly describeError = describeError;
  protected readonly calendarColor = calendarColor;
  protected readonly viewButtons = VIEW_BUTTONS;
  protected readonly timeZone = timeZoneLabel();
  protected readonly today = new Date();

  private readonly calendar = viewChild(FullCalendarComponent);

  /** Einstellungen für FullCalendar; die Termine kommen getrennt über `[events]`. */
  protected readonly options: CalendarOptions = {
    plugins: [classicTheme, dayGridPlugin, timeGridPlugin],
    locale: deLocale,
    timeZone: "local",
    initialView: this.store.view(),
    headerToolbar: false,
    firstDay: 1,
    height: "100%",
    nowIndicator: true,
    scrollTime: "07:30:00",
    dayMaxEvents: true,
    eventTimeFormat: { hour: "2-digit", minute: "2-digit" },
    slotHeaderFormat: { hour: "2-digit", minute: "2-digit" },
    views: {
      timeGridDay: { titleFormat: { weekday: "long", day: "numeric", month: "long", year: "numeric" } },
      timeGridWeek: { titleFormat: { day: "numeric", month: "long", year: "numeric" } },
    },
    eventClick: (info) => {
      info.jsEvent.preventDefault();
      this.store.select(info.event.id);
    },
    datesSet: (info) =>
      this.store.setRange({
        start: info.start,
        end: info.end,
        title: info.view.title,
        anchor: info.view.currentStart,
      }),
  };

  /** Hervorgehobener Zeitraum im Mini-Monat: die sichtbaren Tage, ohne Monatsansicht. */
  protected readonly highlight = computed(() => {
    const range = this.store.range();
    return range && this.store.view() !== "dayGridMonth" ? range : null;
  });

  ngOnInit(): void {
    if (!this.store.lastSync()) {
      void this.store.syncAll();
    }
  }

  protected setView(view: CalendarView): void {
    this.store.setView(view);
    this.calendar()?.getApi().changeView(view);
  }

  protected goToday(): void {
    this.calendar()?.getApi().today();
  }

  protected prev(): void {
    this.calendar()?.getApi().prev();
  }

  protected next(): void {
    this.calendar()?.getApi().next();
  }

  protected goTo(date: Date): void {
    this.calendar()?.getApi().gotoDate(date);
  }

  protected async openLink(url: string): Promise<void> {
    try {
      await this.mailApi.openLink(url);
    } catch {
      // Ungültige Links lehnt der Kern ab; nichts weiter zu tun.
    }
  }
}
