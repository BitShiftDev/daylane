import {
  Component,
  ElementRef,
  afterRenderEffect,
  computed,
  effect,
  inject,
  output,
  untracked,
  viewChild,
} from "@angular/core";

import { Clock } from "../../shared/clock";
import { texts } from "../../texts/texts";
import { CalendarAccount } from "../account/own-account";
import { syncOnOpen } from "../account/sync-on-open";
import { CalendarStore } from "../calendar/calendar-store";
import { SettingsStore } from "../settings/settings-store";
import { WorkspaceStore } from "../workspace/workspace-store";
import { SLOT_DAYS } from "./free-slots";
import { dayKey, hourWindow, layoutDay, minuteOfDay, percentAt, shiftDays, startOfDay } from "./lane-layout";
import { LaneTrack } from "./lane-track";
import { PlanStore } from "./plan-store";

/**
 * Der heutige Tag als flache Zeitspur über „Angekommen“, samt eingeplanten
 * Mails; ein Termin öffnet sich im Kalender. Lädt auch die nächsten Tage, aus
 * denen `FreeSlots` seine Vorschläge nimmt.
 */
@Component({
  selector: "app-lane-today",
  imports: [LaneTrack],
  template: `
    <section #lane [attr.aria-label]="title">
      <app-lane-track
        [style.--hours]="window().to - window().from"
        [day]="day()"
        [window]="window()"
        [now]="now()"
        [slips]="slips()"
        (eventPicked)="open($event)"
        (mailPicked)="mailPicked.emit($event)"
        (mailDropped)="mailDropped.emit($event)"
      />
    </section>
  `,
  styles: `
    :host {
      --track-height: 9.5rem;
      /* Volle Tage werden enger statt höher; sonst bliebe für die Mails kein Platz. */
      --track-max-height: 15rem;
      display: block;
    }
    section {
      overflow-x: auto;
      scrollbar-width: thin;
    }
    app-lane-track {
      min-width: calc(var(--hours) * 5rem);
    }
  `,
})
export class LaneToday {
  protected readonly title = texts.common.today;

  private readonly store = inject(CalendarStore);
  private readonly workspace = inject(WorkspaceStore);
  private readonly settings = inject(SettingsStore).settings;
  private readonly clock = inject(Clock);
  private readonly plans = inject(PlanStore);

  /** Mail-ID eines angeklickten Zettels. */
  readonly mailPicked = output<string>();
  /** Eine Zeile oder ein Zettel wurde auf eine Zeit gezogen. */
  readonly mailDropped = output<{ messageId: string; start: Date }>();

  private readonly lane = viewChild.required<ElementRef<HTMLElement>>("lane");

  private readonly todayKey = computed(() => dayKey(this.clock.now()));
  private readonly today = computed(() => {
    this.todayKey();
    return startOfDay(untracked(this.clock.now));
  });
  protected readonly now = computed(() => minuteOfDay(this.clock.now()));
  protected readonly day = computed(() => layoutDay(this.today(), this.store.visibleEvents()));
  protected readonly slips = computed(() => this.plans.onDay(this.todayKey()));
  protected readonly window = computed(() =>
    hourWindow([this.day()], this.settings().calendar.dayStartMinutes, this.now(), this.slips()),
  );

  constructor() {
    syncOnOpen(this.store.sync, inject(CalendarAccount));
    effect(() => {
      const start = this.today();
      untracked(() =>
        this.store.setRange({ start, end: shiftDays(start, SLOT_DAYS), title: this.title, anchor: start }),
      );
    });
    // Ist die Spur breiter als das Fenster, beginnt der Blick kurz vor jetzt.
    const extent = computed(() => `${this.window().from}-${this.window().to}`);
    afterRenderEffect(() => {
      extent();
      const lane = this.lane().nativeElement;
      const share = untracked(() => percentAt(this.now() - 60, this.window())) / 100;
      lane.scrollLeft = share * lane.scrollWidth;
    });
  }

  protected open(eventId: string): void {
    const event = this.store.visibleEvents().find((e) => e.event.id === eventId)?.event;
    if (event) {
      this.store.openEvent(event.id, event.start, event.isAllDay);
      this.workspace.select("calendar");
    }
  }
}
