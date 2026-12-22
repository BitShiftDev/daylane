import { Component, computed, input, output, signal } from "@angular/core";

import { describeWhen, eventStateClasses, eventTitle } from "../calendar/calendar-format";
import type { VisibleEvent } from "../calendar/calendar-store";
import { SKY, blockColors } from "./lane-colors";
import {
  HourWindow,
  LaneDay,
  atMinute,
  clockLabel,
  percentAt,
  snapRange,
} from "./lane-layout";

/** Ab dieser Strecke gilt eine Mausbewegung als Aufziehen, nicht als Klick. */
const DRAG_DISTANCE_PX = 4;

/** Laufendes Aufziehen, in Minuten; `moved` erst nach etwas Strecke. */
interface Drag {
  pointerId: number;
  x: number;
  from: number;
  to: number;
  moved: boolean;
}

/**
 * Die Spur eines Tags: Himmel je Stunde, Jetzt-Linie und Termine als Knöpfe
 * in zeitlicher Reihenfolge, ganztägige darüber. Einen freien Zeitraum
 * aufziehen meldet `rangePicked`; ohne Maus geht das über „Neuer Termin“.
 */
@Component({
  selector: "app-lane-track",
  templateUrl: "./lane-track.html",
  styleUrl: "./lane-track.css",
  host: { "[class.compact]": "compact()" },
})
export class LaneTrack {
  readonly day = input.required<LaneDay>();
  readonly window = input.required<HourWindow>();
  /** Minute für die Jetzt-Linie; `null`, wenn der Tag nicht heute ist. */
  readonly now = input<number | null>(null);
  /** Der Tag ist schon vorbei. */
  readonly past = input(false);
  /** Niedrige Spur für die Woche, ohne Stunden und Uhrzeiten. */
  readonly compact = input(false);
  readonly selectedId = input<string | null>(null);
  readonly canCreate = input(false);

  readonly eventPicked = output<string>();
  readonly rangePicked = output<{ start: Date; end: Date }>();

  protected readonly clockLabel = clockLabel;

  protected readonly hours = computed(() => {
    const { from, to } = this.window();
    return SKY.slice(from, to).map((color, i) => ({ hour: from + i, color }));
  });

  protected readonly allDay = computed(() => this.day().allDay.map((item) => describe(item)));

  protected readonly blocks = computed(() => {
    const window = this.window();
    return this.day().timed.map((item) => {
      const left = percentAt(item.start, window);
      return {
        ...describe(item),
        ...item,
        left,
        width: percentAt(item.end, window) - left,
        top: (item.row / item.rows) * 100,
        height: 100 / item.rows,
      };
    });
  });

  protected readonly nowAt = computed(() => {
    const now = this.now();
    return now === null ? null : percentAt(now, this.window());
  });

  /** Breite des vergangenen Teils in Prozent. */
  protected readonly elapsed = computed(() => (this.past() ? 100 : (this.nowAt() ?? 0)));

  private readonly drag = signal<Drag | null>(null);

  /** Vorschau des aufgezogenen Zeitraums. */
  protected readonly ghost = computed(() => {
    const drag = this.drag();
    if (!drag?.moved) {
      return null;
    }
    const { start, end } = snapRange(drag.from, drag.to);
    const left = percentAt(start, this.window());
    return {
      left,
      width: percentAt(end, this.window()) - left,
      label: `${clockLabel(start)}–${clockLabel(end)}`,
    };
  });

  protected startDrag(event: PointerEvent): void {
    // Finger scrollen die Spur.
    if (!this.canCreate() || event.button !== 0 || event.pointerType === "touch") {
      return;
    }
    if ((event.target as Element).closest("button")) {
      return;
    }
    const minute = this.minuteAt(event);
    this.drag.set({ pointerId: event.pointerId, x: event.clientX, from: minute, to: minute, moved: false });
    (event.currentTarget as Element).setPointerCapture?.(event.pointerId);
  }

  protected moveDrag(event: PointerEvent): void {
    const drag = this.drag();
    if (drag?.pointerId === event.pointerId) {
      this.drag.set({
        ...drag,
        to: this.minuteAt(event),
        moved: drag.moved || Math.abs(event.clientX - drag.x) >= DRAG_DISTANCE_PX,
      });
    }
  }

  protected endDrag(event: PointerEvent): void {
    this.moveDrag(event);
    const drag = this.drag();
    this.drag.set(null);
    if (drag?.moved) {
      const { start, end } = snapRange(drag.from, drag.to);
      const date = this.day().date;
      this.rangePicked.emit({ start: atMinute(date, start), end: atMinute(date, end) });
    }
  }

  protected cancelDrag(): void {
    this.drag.set(null);
  }

  private minuteAt(event: PointerEvent): number {
    const box = (event.currentTarget as Element).getBoundingClientRect();
    const share = Math.min(1, Math.max(0, (event.clientX - box.left) / box.width));
    const { from, to } = this.window();
    return Math.round((from + share * (to - from)) * 60);
  }
}

/** Beschriftung, Farben und Zustand eines Termins für die Anzeige. */
function describe({ event, color }: VisibleEvent) {
  // Durchgestrichen ist die Absage schon zu sehen; das Wort nähme dem Titel den Platz.
  const title = eventTitle({ ...event, isCancelled: false });
  const when = describeWhen(event);
  const { fill, text } = blockColors(color);
  return {
    id: event.id,
    title,
    label: [eventTitle(event), when.time === "Mehrtägig" ? when.date : when.time, event.location]
      .filter(Boolean)
      .join(", "),
    fill,
    text,
    state: eventStateClasses(event).join(" "),
  };
}
