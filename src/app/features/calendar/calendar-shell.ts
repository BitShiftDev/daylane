import {
  Component,
  DOCUMENT,
  ElementRef,
  Injector,
  OnInit,
  afterNextRender,
  computed,
  effect,
  inject,
  untracked,
  viewChild,
} from "@angular/core";
import { CalendarOptions, FullCalendarComponent, FullCalendarModule } from "@fullcalendar/angular";
import dayGridPlugin from "@fullcalendar/angular/daygrid";
import interactionPlugin from "@fullcalendar/angular/interaction";
import classicTheme from "@fullcalendar/angular/themes/classic";
import timeGridPlugin from "@fullcalendar/angular/timegrid";

import { focusLost, rescueFocus } from "../../shared/focus-rescue";
import { Icon } from "../../shared/icons/icon";
import { registerShortcuts } from "../../shared/shortcuts/shortcut-service";
import { axisOptions, clockOptions } from "../../texts/format";
import { calendarLocale, texts } from "../../texts/texts";
import { OwnAccount } from "../account/own-account";
import { syncOnOpen } from "../account/sync-on-open";
import { AreaNotices } from "../areas/area-notices";
import { onArrival } from "../classic/classic-navigator";
import { EventDesk } from "../classic/event-desk";
import { MoveQuestion } from "../classic/move-question";
import { PaneDivider } from "../classic/pane-divider";
import { PaneFrame } from "../classic/pane-frame";
import { PaneStore } from "../classic/pane-store";
import { UndoToast } from "../lane/undo-toast";
import { SettingsStore } from "../settings/settings-store";
import { timeZoneLabel } from "./calendar-format";
import { calendarHints, viewButtons } from "./calendar-hints";
import { CalendarList } from "./calendar-list";
import { CalendarPanel } from "./calendar-panel";
import { CalendarStore, CalendarView } from "./calendar-store";
import { nextFullHour } from "./event-form-model";
import { MiniMonth } from "./mini-month";

/**
 * Kalenderansicht: Seitenleiste mit Mini-Monat und Kalenderliste, Tag-,
 * Wochen- oder Monatsansicht (FullCalendar) und rechts die Details des
 * gewählten Termins oder das Formular für einen neuen bzw. geänderten.
 * Einen Zeitraum im Raster aufziehen legt dort einen Termin an; eigene Termine
 * lassen sich ziehen und an der Unterkante verlängern.
 */
@Component({
  selector: "app-calendar-shell",
  imports: [
    FullCalendarModule,
    Icon,
    MiniMonth,
    CalendarList,
    AreaNotices,
    CalendarPanel,
    MoveQuestion,
    PaneDivider,
    UndoToast,
  ],
  hostDirectives: [PaneFrame],
  templateUrl: "./calendar-shell.html",
  styleUrls: ["../classic/panes.css", "./calendar-shell.css"],
})
export class CalendarShell implements OnInit {
  protected readonly store = inject(CalendarStore);
  protected readonly panes = inject(PaneStore);
  protected readonly desk = inject(EventDesk);

  protected readonly t = texts.calendar;
  protected readonly common = texts.common;
  protected readonly viewButtons = viewButtons();
  protected readonly hints = calendarHints();
  protected readonly timeZone = timeZoneLabel();
  protected readonly today = new Date();

  /** Gilt für diese Ansicht; geändert wird auf der Einstellungsseite, also in einem anderen Bereich. */
  private readonly calendarSettings = inject(SettingsStore).settings().calendar;
  protected readonly firstDay = this.calendarSettings.firstDay;

  private readonly calendar = viewChild(FullCalendarComponent);
  private readonly rangeTitle = viewChild<ElementRef<HTMLElement>>("rangeTitle");
  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;
  private readonly document = inject(DOCUMENT);
  private readonly injector = inject(Injector);

  /** Was vor dem Öffnen von Details oder Formular den Fokus hatte. */
  private opener: HTMLElement | null = null;

  /** Einstellungen für FullCalendar; die Termine kommen getrennt über `[events]`. */
  protected readonly options: CalendarOptions = {
    plugins: [classicTheme, dayGridPlugin, timeGridPlugin, interactionPlugin],
    locale: calendarLocale(),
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
    // Kurze Termine bleiben eine Zeile hoch; der Titel steht vor der Uhrzeit (`calendar-theme.css`).
    slotMinHeight: 26,
    // FullCalendar zieht davon einen Pixel ab; zu sehen und zu treffen sind 24.
    eventMinHeight: 25,
    eventShortHeight: 36,
    // Ganztägige Termine und alle in der Monatsansicht.
    rowEventClass: "dl-event-row",
    listItemEventClass: "dl-event-row",
    eventTimeClass: "dl-event-time",
    eventTitleClass: "dl-event-title",
    columnEventInnerClass: (info) => (info.isShort ? "dl-event-short" : "dl-event-tall"),
    snapDuration: "00:15:00",
    eventTimeFormat: clockOptions(),
    slotHeaderFormat: axisOptions(),
    allDayText: texts.calendar.allDay,
    views: {
      timeGridDay: { titleFormat: { weekday: "long", day: "numeric", month: "long", year: "numeric" } },
      // `9:15a` statt `9:15AM`, damit in schmalen Tagen Platz für den Titel bleibt.
      timeGridWeek: {
        titleFormat: { day: "numeric", month: "long", year: "numeric" },
        eventTimeFormat: { ...clockOptions(), meridiem: "narrow" },
      },
      dayGridMonth: { eventTimeFormat: { ...clockOptions(), meridiem: "narrow" } },
    },
    selectable: true,
    selectMirror: true,
    // Nur leere Zeiträume aufziehen; ein Klick auf einen Termin wählt ihn.
    selectMinDistance: 4,
    select: (info) => {
      info.view.calendar.unselect();
      this.opener = null;
      if (this.store.editableCalendars().length > 0) {
        this.store.startCreate(info.start, info.end, info.allDay);
      }
    },
    eventClick: (info) => {
      info.jsEvent.preventDefault();
      this.opener = info.el;
      this.store.pick(info.event.id);
    },
    eventDrop: ({ event }) => void this.desk.move(event.id, event.start!, event.end, event.allDay),
    eventResize: ({ event }) => void this.desk.move(event.id, event.start!, event.end, event.allDay),
    // Damit der Fokus nach Formular oder Details zum Termin zurückfindet.
    eventDidMount: (info) => {
      info.el.dataset["eventId"] = info.event.id;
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

  constructor() {
    syncOnOpen(this.store.sync, inject(OwnAccount));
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
      calendarUndo: () => {
        if (!this.desk.undoStep()) {
          return false;
        }
        void this.desk.undo();
        return true;
      },
      calendarSync: () => void this.store.sync.syncAll(),
    });
    // Schließen sich Details oder Formular, ginge der Fokus verloren; er kehrt
    // zum gewählten Termin zurück, sonst dorthin, von wo aus geöffnet wurde.
    rescueFocus(
      () => [this.store.selectedEvent()?.id ?? null, this.store.editor()],
      () => this.restoreFocus(),
    );
    onArrival({
      // Ein Formular holt sich den Fokus selbst.
      focus: () => {
        if (!this.store.editor()) {
          this.restoreFocus();
        }
      },
    });
    // Die Ansicht wechselt auch das Suchfeld, ohne diese Komponente zu kennen.
    effect(() => {
      const view = this.store.view();
      const api = this.calendar()?.getApi();
      if (api && api.view.type !== view) {
        untracked(() => api.changeView(view));
      }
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
  }

  protected setView(view: CalendarView): void {
    this.store.setView(view);
  }

  /**
   * Gewählter Termin, sonst der Auslöser, sonst die Überschrift des Zeitraums.
   * Ein gelöschter Termin steht noch kurz im Raster; ob es ihn noch gibt, sagt
   * deshalb der Store, nicht das DOM.
   */
  private restoreFocus(): void {
    const selected = this.store.selectedEvent();
    const event = selected ? this.eventElement(selected.id) : null;
    const target = event ?? (this.opener && this.stillThere(this.opener) ? this.opener : null);
    if (target) {
      target.focus();
    } else {
      this.rangeTitle()?.nativeElement.focus();
    }
  }

  private eventElement(id: string): HTMLElement | null {
    return (
      [...this.host.querySelectorAll<HTMLElement>("[data-event-id]")].find(
        (el) => el.dataset["eventId"] === id,
      ) ?? null
    );
  }

  /** Noch im Dokument und, wenn es ein Termin ist, nicht gelöscht. */
  private stillThere(element: HTMLElement): boolean {
    const id = element.dataset["eventId"];
    return (
      element.isConnected && (id === undefined || this.store.entries().some((e) => e.id === id))
    );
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
    this.opener = activeElement(this.document);
    const start = nextFullHour();
    this.store.startCreate(start, new Date(start.getTime() + 3_600_000), false);
  }

  /** „Rückgängig“ oder „Schließen“ in der Meldung; mit ihr ginge der Fokus verloren. */
  protected async closeUndo(undo: boolean): Promise<void> {
    const id = this.desk.undoStep()?.key;
    if (undo) {
      await this.desk.undo();
    } else {
      this.desk.dismissUndo();
    }
    afterNextRender(
      () => {
        if (focusLost(this.document)) {
          const event = id ? this.eventElement(id) : null;
          (event ?? this.rangeTitle()?.nativeElement)?.focus();
        }
      },
      { injector: this.injector },
    );
  }

  /** Der gelöschte Termin steht noch kurz im Raster; der Fokus soll nicht auf ihm landen. */
  protected forgetOpener(): void {
    this.opener = null;
    this.desk.dismissUndo();
  }
}

/** Minuten nach Mitternacht als Uhrzeit für FullCalendar, etwa `07:30:00`. */
export function scrollTime(minutes: number): string {
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${pad(Math.floor(minutes / 60))}:${pad(minutes % 60)}:00`;
}

/** Element mit dem Fokus; `null` für `<body>`. */
function activeElement(document: Document): HTMLElement | null {
  const active = document.activeElement;
  return active instanceof HTMLElement && active !== document.body ? active : null;
}
