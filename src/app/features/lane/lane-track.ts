import { Component, computed, input, output, signal } from "@angular/core";

import { formatClockOnAxis, formatHour } from "../../texts/format";
import { texts } from "../../texts/texts";
import { describeWhen, eventStateClasses, eventTitle } from "../calendar/calendar-format";
import type { VisibleEvent } from "../calendar/calendar-store";
import { SKY, blockColors } from "./lane-colors";
import {
  BESIDE_MINUTES,
  HourWindow,
  LaneDay,
  LaneSlip,
  STEP_MINUTES,
  atMinute,
  clockLabel,
  percentAt,
  placeSlips,
  snapRange,
} from "./lane-layout";
import { LaneSlips, SlipView } from "./lane-slips";
import { draggedMail, isMailDrag } from "./mail-drag";

/** Ab dieser Strecke gilt eine Mausbewegung als Aufziehen, nicht als Klick. */
const DRAG_DISTANCE_PX = 4;

/** So viele Minuten breit ist der Zettel einer Mail, in der Woche nur ein Symbol. */
const SLIP_SPAN = 120;
const COMPACT_SLIP_SPAN = 30;
/** Ab so vielen Reihen werden die Zettel einzeilig. */
const TIGHT_ROWS = 3;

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
 * Eingeplante Mails hängen als Zettel unter den Terminen; sie und Zeilen aus
 * „Angekommen“ lassen sich auf eine andere Zeit ziehen (`mailDropped`).
 */
@Component({
  selector: "app-lane-track",
  imports: [LaneSlips],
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
  /** Eingeplante Mails des Tags. */
  readonly slips = input<readonly LaneSlip[]>([]);

  readonly mailPicked = output<string>();
  readonly mailDropped = output<{ messageId: string; start: Date }>();
  readonly rangePicked = output<{ start: Date; end: Date }>();

  protected readonly clockLabel = clockLabel;
  protected readonly nowLabel = formatClockOnAxis;
  protected readonly allDayLabel = texts.calendar.allDay;

  protected readonly hours = computed(() => {
    const { from, to } = this.window();
    return SKY.slice(from, to).map((color, i) => ({ hour: from + i, label: formatHour(from + i), color }));
  });

  protected readonly allDay = computed(() => this.day().allDay.map((item) => describe(item)));

  protected readonly blocks = computed(() => {
    const window = this.window();
    const now = this.now();
    return this.day().timed.map((item) => {
      const left = percentAt(item.start, window);
      return {
        ...describe(item, this.compact() ? null : clockLabel(item.start)),
        ...item,
        left,
        width: percentAt(item.end, window) - left,
        top: (item.row / item.rows) * 100,
        height: 100 / item.rows,
        underNow: item.beside && now !== null && now >= item.end && now < item.end + BESIDE_MINUTES,
      };
    });
  });

  protected readonly placedSlips = computed<SlipView[]>(() => {
    const window = this.window();
    const span = this.compact() ? COMPACT_SLIP_SPAN : SLIP_SPAN;
    const now = this.now();
    return placeSlips(this.slips(), window, span).map((slip) => {
      const due = now !== null && slip.minute <= now;
      return {
        ...slip,
        due,
        left: percentAt(slip.left, window),
        at: percentAt(slip.minute, window),
        width: (span / ((window.to - window.from) * 60)) * 100,
        time: clockLabel(slip.minute),
      };
    });
  });
  protected readonly slipRows = computed(() =>
    Math.max(0, ...this.placedSlips().map((s) => s.row + 1)),
  );
  protected readonly tight = computed(() => this.slipRows() >= TIGHT_ROWS);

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

  /** Minute, auf die eine gezogene Mail fiele. */
  private readonly dropMinute = signal<number | null>(null);
  protected readonly dropGhost = computed(() => {
    const minute = this.dropMinute();
    return minute === null
      ? null
      : { left: percentAt(minute, this.window()), label: clockLabel(minute) };
  });

  protected mailOver(event: DragEvent): void {
    if (this.past() || !isMailDrag(event)) {
      return;
    }
    event.preventDefault();
    event.dataTransfer!.dropEffect = "move";
    this.dropMinute.set(this.dropMinuteAt(event));
  }

  protected mailLeft(event: DragEvent): void {
    const inside = (event.currentTarget as Element).contains(event.relatedTarget as Node | null);
    if (!inside) {
      this.dropMinute.set(null);
    }
  }

  protected dropMail(event: DragEvent): void {
    this.dropMinute.set(null);
    const messageId = this.past() ? null : draggedMail(event);
    if (messageId) {
      event.preventDefault();
      const start = atMinute(this.day().date, this.dropMinuteAt(event));
      this.mailDropped.emit({ messageId, start });
    }
  }

  /** Viertelstunde unter dem Zeiger, heute nicht vor jetzt. */
  private dropMinuteAt(event: MouseEvent): number {
    const earliest = Math.ceil((this.now() ?? 0) / STEP_MINUTES) * STEP_MINUTES;
    const minute = Math.floor(this.minuteAt(event) / STEP_MINUTES) * STEP_MINUTES;
    return Math.min(Math.max(minute, earliest), this.window().to * 60 - STEP_MINUTES);
  }

  protected startDrag(event: PointerEvent): void {
    // Finger scrollen die Spur.
    if (!this.canCreate() || event.button !== 0 || event.pointerType === "touch") {
      return;
    }
    if ((event.target as Element).closest("button, .slip")) {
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

  private minuteAt(event: MouseEvent): number {
    const box = (event.currentTarget as Element).getBoundingClientRect();
    const share = Math.min(1, Math.max(0, (event.clientX - box.left) / box.width));
    const { from, to } = this.window();
    return Math.round((from + share * (to - from)) * 60);
  }
}

/**
 * Beschriftung, Farben und Zustand eines Termins für die Anzeige. `clock` ist
 * die Uhrzeit, die sichtbar hinter dem Titel steht; bei mehrtägigen Terminen
 * folgt sie auch im Namen für Screenreader und Sprachsteuerung direkt auf ihn.
 */
export function describe({ event, color, account }: VisibleEvent, clock: string | null = null) {
  // Durchgestrichen ist die Absage schon zu sehen; das Wort nähme dem Titel den Platz.
  const title = eventTitle({ ...event, isCancelled: false });
  const when = describeWhen(event);
  const { fill, text } = blockColors(color);
  return {
    id: event.id,
    title,
    label: [
      eventTitle(event),
      ...(when.time === texts.calendar.severalDays ? [clock, when.date] : [when.time]),
      event.location,
      account,
    ]
      .filter(Boolean)
      .join(", "),
    fill,
    text,
    state: eventStateClasses(event).join(" "),
  };
}
