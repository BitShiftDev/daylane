import {
  Component,
  DOCUMENT,
  ElementRef,
  OnInit,
  afterRenderEffect,
  computed,
  effect,
  inject,
  signal,
  untracked,
  viewChild,
} from "@angular/core";

import { Clock } from "../../shared/clock";
import { rescueFocus } from "../../shared/focus-rescue";
import { Icon } from "../../shared/icons/icon";
import { ShortcutId, ariaShortcuts, withShortcut } from "../../shared/shortcuts/shortcut-catalog";
import { registerShortcuts } from "../../shared/shortcuts/shortcut-service";
import { CalendarList } from "../calendar/calendar-list";
import { CalendarNotices } from "../calendar/calendar-notices";
import { CalendarPanel } from "../calendar/calendar-panel";
import { CalendarStore, CalendarView, VisibleRange } from "../calendar/calendar-store";
import { timeZoneLabel } from "../calendar/calendar-format";
import { nextFullHour } from "../calendar/event-form-model";
import { MiniMonth } from "../calendar/mini-month";
import { SettingsStore } from "../settings/settings-store";
import { NotificationRouter } from "../workspace/notification-router";
import {
  LaneDay,
  dayKey,
  hourWindow,
  layoutDay,
  minuteOfDay,
  percentAt,
  shiftDays,
  startOfDay,
  startOfWeek,
} from "./lane-layout";
import { LaneMonth } from "./lane-month";
import { LaneNavigator } from "./lane-navigator";
import { dayTitle, monthTitle, weekTitle } from "./lane-title";
import { LaneTrack } from "./lane-track";
import { PlanStore } from "./plan-store";

function hint(label: string, id: ShortcutId) {
  return { title: withShortcut(label, id), keys: ariaShortcuts(id) };
}

const ZOOMS: { view: CalendarView; label: string; hint: ReturnType<typeof hint> }[] = [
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

const WEEKDAY = new Intl.DateTimeFormat("de-DE", { weekday: "short" });
const DAY_MONTH_YEAR = new Intl.DateTimeFormat("de-DE", {
  day: "numeric",
  month: "long",
  year: "numeric",
});
const FULL_DATE = new Intl.DateTimeFormat("de-DE", { dateStyle: "full" });

/**
 * Kalender der Zeitspur: ein Tag über die ganze Breite, die Woche als
 * gestapelte Spuren und der Monat als Raster kleiner Spuren. Details und
 * Formular stehen am Tag unter der Spur, sonst daneben.
 */
@Component({
  selector: "app-lane-calendar",
  imports: [CalendarList, CalendarNotices, CalendarPanel, Icon, LaneMonth, LaneTrack, MiniMonth],
  templateUrl: "./lane-calendar.html",
  styleUrl: "./lane-calendar.css",
  host: { "[class.week]": "week()", "[class.wide]": "!single()", "[class.open]": "panelOpen()" },
})
export class LaneCalendar implements OnInit {
  private readonly navigator = inject(LaneNavigator);
  protected readonly store = inject(CalendarStore);
  protected readonly plans = inject(PlanStore);
  private readonly router = inject(NotificationRouter);
  private readonly settings = inject(SettingsStore).settings;
  private readonly clock = inject(Clock);
  private readonly document = inject(DOCUMENT);
  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;

  private readonly title = viewChild.required<ElementRef<HTMLElement>>("title");
  private readonly lane = viewChild.required<ElementRef<HTMLElement>>("lane");

  protected readonly zooms = ZOOMS;
  protected readonly hints = HINTS;
  protected readonly timeZone = timeZoneLabel();

  /** Was vor dem Öffnen von Details oder Formular den Fokus hatte. */
  private opener: HTMLElement | null = null;

  protected readonly week = computed(() => this.store.view() === "timeGridWeek");
  protected readonly month = computed(() => this.store.view() === "dayGridMonth");
  protected readonly single = computed(() => this.store.view() === "timeGridDay");
  protected readonly firstDay = computed(() => this.settings().calendar.firstDay);

  private readonly todayKey = computed(() => dayKey(this.clock.now()));
  /** Heute um 0 Uhr; ändert sich nur um Mitternacht, nicht jede Minute. */
  protected readonly today = computed(() => {
    this.todayKey();
    return startOfDay(untracked(this.clock.now));
  });
  private readonly now = computed(() => minuteOfDay(this.clock.now()));

  /** Gezeigter Tag bzw. ein Tag der gezeigten Woche oder des Monats. */
  private readonly day = signal(focusDay(this.store.focusDate()) ?? untracked(this.today));

  protected readonly range = computed<VisibleRange>(() => {
    const day = this.day();
    if (this.single()) {
      return { start: day, end: shiftDays(day, 1), title: dayTitle(day, this.today()), anchor: day };
    }
    if (this.month()) {
      const start = startOfWeek(new Date(day.getFullYear(), day.getMonth(), 1), this.firstDay());
      const lastWeek = startOfWeek(new Date(day.getFullYear(), day.getMonth() + 1, 0), this.firstDay());
      return { start, end: shiftDays(lastWeek, 7), title: monthTitle(day), anchor: day };
    }
    const start = startOfWeek(day, this.firstDay());
    const last = shiftDays(start, 6);
    return {
      start,
      end: shiftDays(start, 7),
      title: weekTitle(start, last, this.today()),
      anchor: day,
    };
  });

  private readonly layouts = computed(() => {
    const events = this.store.visibleEvents();
    const { start, end } = this.range();
    const days: LaneDay[] = [];
    for (let day = start; day < end; day = shiftDays(day, 1)) {
      days.push(layoutDay(day, events));
    }
    return days;
  });

  protected readonly days = computed(() => {
    const today = this.todayKey();
    return this.layouts().map((layout) => ({
      layout,
      isToday: layout.key === today,
      isPast: layout.key < today,
      now: layout.key === today ? this.now() : null,
      weekday: WEEKDAY.format(layout.date),
      slips: this.plans.onDay(layout.key),
      // Beginnt wie der sichtbare Text, damit Sprachsteuerung den Knopf findet.
      openLabel: `${WEEKDAY.format(layout.date)} ${DAY_MONTH_YEAR.format(layout.date)}, öffnen`,
      label: `${FULL_DATE.format(layout.date)}${layout.key === today ? ", heute" : ""}`,
    }));
  });

  protected readonly window = computed(() => {
    const showsToday = this.layouts().some((d) => d.key === this.todayKey());
    return hourWindow(
      this.layouts(),
      this.settings().calendar.dayStartMinutes,
      showsToday ? this.now() : null,
      this.days().flatMap((day) => day.slips),
    );
  });

  protected readonly hours = computed(() => {
    const { from, to } = this.window();
    return Array.from({ length: to - from }, (_, i) => from + i);
  });

  protected readonly showsToday = computed(() => this.days().some((day) => day.isToday));
  protected readonly panelOpen = computed(
    () => this.store.editor() !== null || this.store.selectedEvent() !== null,
  );
  protected readonly canCreate = computed(() => this.store.editableCalendars().length > 0);

  constructor() {
    registerShortcuts({
      calendarNew: () => {
        // Ein offenes Formular bliebe sonst ungespeichert zurück.
        if (this.store.editor() || !this.canCreate()) {
          return false;
        }
        this.newEvent();
        return true;
      },
      calendarToday: () => this.goTo(this.today()),
      calendarDay: () => this.setView("timeGridDay"),
      calendarWeek: () => this.setView("timeGridWeek"),
      calendarMonth: () => this.setView("dayGridMonth"),
      calendarPrevious: () => this.step(-1),
      calendarNext: () => this.step(1),
      calendarClose: () => {
        if (this.store.editor() || !this.store.selectedEventId()) {
          return false;
        }
        this.store.select(null);
        return true;
      },
      calendarSync: () => void this.store.syncAll(),
    });
    // Der Store lädt die Termine des gezeigten Zeitraums.
    effect(() => {
      const range = this.range();
      untracked(() => this.store.setRange(range));
    });
    // Eine Erinnerung führt zum Tag ihres Termins, auch wenn der Kalender schon offen ist.
    effect(() => {
      const day = focusDay(this.store.focusDate());
      if (day) {
        untracked(() => {
          this.day.set(day);
          this.store.focusReached();
        });
      }
    });
    rescueFocus(
      () => [this.store.selectedEvent()?.id ?? null, this.store.editor()],
      () => this.restoreFocus(),
      () => this.navigator.takeReturn(),
    );
    this.revealNow();
  }

  ngOnInit(): void {
    if (!this.store.lastSync()) {
      void this.store.syncAll();
    }
  }

  protected setView(view: CalendarView): void {
    this.store.setView(view);
  }

  protected goTo(day: Date): void {
    this.day.set(startOfDay(day));
  }

  /** Der Knopf verschwindet damit; den Fokus übernimmt die Überschrift. */
  protected backToToday(): void {
    this.goTo(this.today());
    this.title().nativeElement.focus();
  }

  protected openDay(day: Date): void {
    this.goTo(day);
    this.setView("timeGridDay");
  }

  protected step(direction: 1 | -1): void {
    this.day.update((day) =>
      this.month()
        ? shiftMonth(day, direction)
        : shiftDays(day, direction * (this.week() ? 7 : 1)),
    );
  }

  /** Neuer Termin zur nächsten vollen Stunde; an einem anderen Tag um dieselbe Uhrzeit. */
  protected newEvent(): void {
    const start = nextFullHour();
    if (this.single() && dayKey(this.day()) !== this.todayKey()) {
      const day = this.day();
      start.setFullYear(day.getFullYear(), day.getMonth(), day.getDate());
    }
    this.create(start, new Date(start.getTime() + 3_600_000));
  }

  protected create(start: Date, end: Date): void {
    this.opener = activeElement(this.document);
    this.store.startCreate(start, end, false);
  }

  protected pick(eventId: string): void {
    this.opener = this.eventElement(eventId);
    this.store.closeEditor();
    this.store.select(eventId);
  }

  /** Öffnet eine eingeplante Mail im Bereich Mail. */
  protected openMail(messageId: string): void {
    const plan = this.plans.active().get(messageId);
    if (plan) {
      this.router.open({ kind: "message", ...plan });
    }
  }

  /** Der gelöschte Termin steht noch kurz auf der Spur; der Fokus soll nicht auf ihm landen. */
  protected forgetOpener(): void {
    this.opener = null;
  }

  private restoreFocus(): void {
    const selected = this.store.selectedEvent();
    const event = selected ? this.eventElement(selected.id) : null;
    const opener = this.opener?.isConnected ? this.opener : null;
    (event ?? opener ?? this.title().nativeElement).focus();
  }

  private eventElement(id: string): HTMLElement | null {
    return (
      [...this.host.querySelectorAll<HTMLElement>("[data-event-id]")].find(
        (el) => el.dataset["eventId"] === id,
      ) ?? null
    );
  }

  /**
   * Ist die Spur breiter als das Fenster, beginnt der Blick kurz vor jetzt.
   * Danach bleibt sie, wo man sie hinschiebt, bis sich Tag oder Ausschnitt ändern.
   */
  private revealNow(): void {
    const extent = computed(() => `${this.window().from}-${this.window().to}`);
    afterRenderEffect(() => {
      extent();
      const day = this.day();
      const lane = this.lane().nativeElement;
      if (dayKey(day) === this.todayKey() && this.single()) {
        const share = untracked(() => percentAt(this.now() - 60, this.window())) / 100;
        lane.scrollLeft = share * lane.scrollWidth;
      } else {
        lane.scrollLeft = 0;
      }
    });
  }
}

/** Derselbe Tag im nächsten bzw. vorigen Monat; gibt es ihn dort nicht, der letzte. */
function shiftMonth(day: Date, months: 1 | -1): Date {
  const last = new Date(day.getFullYear(), day.getMonth() + months + 1, 0);
  return new Date(last.getFullYear(), last.getMonth(), Math.min(day.getDate(), last.getDate()));
}

/** Tag eines Sprungziels aus dem Store (`YYYY-MM-DD` oder UTC-Zeit) in Ortszeit. */
function focusDay(focus: string | null): Date | null {
  if (!focus) {
    return null;
  }
  return startOfDay(new Date(focus.length === 10 ? `${focus}T00:00:00` : focus));
}

/** Element mit dem Fokus; `null` für `<body>`. */
function activeElement(document: Document): HTMLElement | null {
  const active = document.activeElement;
  return active instanceof HTMLElement && active !== document.body ? active : null;
}
