import { Component, OnInit, computed, effect, inject, untracked, viewChild } from "@angular/core";
import { CalendarOptions, FullCalendarComponent, FullCalendarModule } from "@fullcalendar/angular";
import dayGridPlugin from "@fullcalendar/angular/daygrid";
import interactionPlugin from "@fullcalendar/angular/interaction";
import classicTheme from "@fullcalendar/angular/themes/classic";
import timeGridPlugin from "@fullcalendar/angular/timegrid";
import deLocale from "fullcalendar/locales/de";

import { describeError } from "../../shared/command-error";
import { Icon } from "../../shared/icons/icon";
import { ShortcutId, ariaShortcuts, withShortcut } from "../../shared/shortcuts/shortcut-catalog";
import { registerShortcuts } from "../../shared/shortcuts/shortcut-service";
import { SessionStore } from "../account/session-store";
import { MailApi } from "../mail/mail-api";
import { SettingsStore } from "../settings/settings-store";
import { EditScope } from "./calendar-api";
import { calendarColor, timeZoneLabel } from "./calendar-format";
import { CalendarStore, CalendarView } from "./calendar-store";
import { EventDetailPanel, ResponseRequest } from "./event-detail";
import { EventForm } from "./event-form";
import { nextFullHour } from "./event-form-model";
import { MiniMonth } from "./mini-month";

function hint(label: string, id: ShortcutId) {
  return { title: withShortcut(label, id), keys: ariaShortcuts(id) };
}

/** Knöpfe zum Umschalten der Ansicht. */
const VIEW_BUTTONS: { view: CalendarView; label: string; hint: ReturnType<typeof hint> }[] = [
  { view: "timeGridDay", label: "Tag", hint: hint("Tagesansicht", "calendarDay") },
  { view: "timeGridWeek", label: "Woche", hint: hint("Wochenansicht", "calendarWeek") },
  { view: "dayGridMonth", label: "Monat", hint: hint("Monatsansicht", "calendarMonth") },
];

const HINTS = {
  new: hint("Neuer Termin", "calendarNew"),
  sync: hint("Abgleichen", "calendarSync"),
  today: hint("Heute", "calendarToday"),
  previous: hint("Zurück", "calendarPrevious"),
  next: hint("Weiter", "calendarNext"),
};

/** Beschriftung einer wartenden oder abgelehnten Änderung. */
const CHANGE_LABELS: Record<string, string> = {
  create: "Anlegen",
  update: "Ändern",
  delete: "Löschen",
  respond: "Antworten",
};

/**
 * Kalenderansicht: Seitenleiste mit Mini-Monat und Kalenderliste, Tag-,
 * Wochen- oder Monatsansicht (FullCalendar) und rechts die Details des
 * gewählten Termins oder das Formular für einen neuen bzw. geänderten.
 * Einen Zeitraum im Raster aufziehen legt dort einen Termin an.
 */
@Component({
  selector: "app-calendar-shell",
  imports: [FullCalendarModule, Icon, MiniMonth, EventDetailPanel, EventForm],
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
  protected readonly hints = HINTS;
  protected readonly timeZone = timeZoneLabel();
  protected readonly today = new Date();

  /** Gilt für diese Ansicht; geändert wird auf der Einstellungsseite, also in einem anderen Bereich. */
  private readonly calendarSettings = inject(SettingsStore).settings().calendar;
  protected readonly firstDay = this.calendarSettings.firstDay;

  private readonly calendar = viewChild(FullCalendarComponent);

  /** Einstellungen für FullCalendar; die Termine kommen getrennt über `[events]`. */
  protected readonly options: CalendarOptions = {
    plugins: [classicTheme, dayGridPlugin, timeGridPlugin, interactionPlugin],
    locale: deLocale,
    timeZone: "local",
    initialView: this.store.view(),
    // Aus einer Erinnerung geöffnet: gleich beim Tag des Termins beginnen.
    initialDate: this.store.focusDate() ?? undefined,
    headerToolbar: false,
    firstDay: this.firstDay,
    height: "100%",
    nowIndicator: true,
    scrollTime: scrollTime(this.calendarSettings.dayStartMinutes),
    dayMaxEvents: true,
    eventTimeFormat: { hour: "2-digit", minute: "2-digit" },
    slotHeaderFormat: { hour: "2-digit", minute: "2-digit" },
    views: {
      timeGridDay: { titleFormat: { weekday: "long", day: "numeric", month: "long", year: "numeric" } },
      timeGridWeek: { titleFormat: { day: "numeric", month: "long", year: "numeric" } },
    },
    selectable: true,
    selectMirror: true,
    // Nur leere Zeiträume aufziehen; ein Klick auf einen Termin wählt ihn.
    selectMinDistance: 4,
    select: (info) => {
      info.view.calendar.unselect();
      if (this.store.editableCalendars().length > 0) {
        this.store.startCreate(info.start, info.end, info.allDay);
      }
    },
    eventClick: (info) => {
      info.jsEvent.preventDefault();
      this.store.closeEditor();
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

  protected readonly changeLabels = CHANGE_LABELS;

  /** Eigene Termine in beschreibbaren Kalendern lassen sich ändern und löschen. */
  protected readonly canEdit = computed(() => {
    const event = this.store.selectedEvent();
    const calendar = this.store.selectedCalendar();
    return Boolean(event && calendar?.canEdit && event.isOrganizer && !event.isCancelled);
  });

  /** Auf Einladungen anderer lässt sich antworten, solange sie nicht abgesagt sind. */
  protected readonly canRespond = computed(() => {
    const event = this.store.selectedEvent();
    const calendar = this.store.selectedCalendar();
    return Boolean(event && calendar?.canEdit && !event.isOrganizer && !event.isCancelled);
  });

  constructor() {
    registerShortcuts({
      calendarNew: () => {
        // Ein offenes Formular bliebe sonst ungespeichert zurück.
        if (this.store.editor() || this.store.editableCalendars().length === 0) {
          return false;
        }
        this.newEvent();
        return true;
      },
      calendarToday: () => this.goToday(),
      calendarDay: () => this.setView("timeGridDay"),
      calendarWeek: () => this.setView("timeGridWeek"),
      calendarMonth: () => this.setView("dayGridMonth"),
      calendarPrevious: () => this.prev(),
      calendarNext: () => this.next(),
      calendarClose: () => {
        // Ein offenes Formular schließt Esc nur aus dem Formular heraus, damit nichts verloren geht.
        if (this.store.editor() || !this.store.selectedEventId()) {
          return false;
        }
        this.store.select(null);
        return true;
      },
      calendarSync: () => void this.store.syncAll(),
    });
    // Ist der Kalender schon offen, springt er zum Tag eines Termins aus einer
    // Erinnerung. Beim Öffnen übernimmt das `initialDate`.
    effect(() => {
      const date = this.store.focusDate();
      const api = this.calendar()?.getApi();
      if (date && api) {
        untracked(() => {
          api.gotoDate(date);
          this.store.focusReached();
        });
      }
    });
  }

  ngOnInit(): void {
    if (this.store.focusDate()) {
      this.store.focusReached();
    }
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

  /** Neuer Termin zur nächsten vollen Stunde, eine Stunde lang. */
  protected newEvent(): void {
    const start = nextFullHour();
    this.store.startCreate(start, new Date(start.getTime() + 3_600_000), false);
  }

  protected edit(scope: EditScope): void {
    this.store.startEdit(scope);
  }

  protected remove(scope: EditScope): void {
    const event = this.store.selectedEvent();
    if (event) {
      void this.store.deleteEvent(event.id, scope);
    }
  }

  protected respond(request: ResponseRequest): void {
    const event = this.store.selectedEvent();
    if (event) {
      void this.store.respond(
        event.id,
        request.scope,
        request.response,
        request.comment,
        request.sendResponse,
      );
    }
  }

  protected async openLink(url: string): Promise<void> {
    try {
      await this.mailApi.openLink(url);
    } catch {
      // Ungültige Links lehnt der Kern ab; nichts weiter zu tun.
    }
  }
}

/** Minuten nach Mitternacht als Uhrzeit für FullCalendar, etwa `07:30:00`. */
export function scrollTime(minutes: number): string {
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${pad(Math.floor(minutes / 60))}:${pad(minutes % 60)}:00`;
}
