import { Service, inject, linkedSignal } from "@angular/core";

import { texts } from "../../texts/texts";
import { CalendarAccount } from "../account/own-account";
import type { EditScope, EventDetail, EventSummary } from "../calendar/calendar-api";
import { describeWhen, eventTitle } from "../calendar/calendar-format";
import { CalendarStore } from "../calendar/calendar-store";
import {
  EventTimes,
  droppedTimes,
  fitsSeries,
  invited,
  moveInput,
  sameTimes,
} from "../calendar/event-move";
import type { UndoStep } from "../lane/mail-undo";

/** Ein gezogener Termin, der auf eine Antwort wartet. */
export interface PendingMove {
  event: EventSummary;
  detail: EventDetail;
  times: EventTimes;
  /** Auch die ganze Serie kann mitziehen. */
  series: boolean;
}

/**
 * Verschieben und Verlängern von Terminen im klassischen Kalender. Sind andere
 * eingeladen oder ist eine ganze Serie gemeint, fragt es vorher nach; sonst
 * speichert es sofort und lässt sich zurücknehmen.
 */
@Service()
export class EventDesk {
  private readonly store = inject(CalendarStore);
  private readonly session = inject(CalendarAccount);

  private readonly questionState = linkedSignal<unknown, PendingMove | null>({
    source: () => this.session.view(),
    computation: () => null,
  });
  /** Offene Rückfrage. */
  readonly question = this.questionState.asReadonly();

  /** Ein geöffnetes Formular beendet das Angebot; es könnte denselben Termin ändern. */
  private readonly undoState = linkedSignal<unknown, UndoStep | null>({
    source: () => [this.session.view(), this.store.editor()],
    computation: () => null,
  });
  /** Letztes Verschieben, solange es sich zurücknehmen lässt. */
  readonly undoStep = this.undoState.asReadonly();

  /** Ein Termin wurde im Raster losgelassen; `end` fehlt, wenn er seine Länge verloren hat. */
  async move(eventId: string, start: Date, end: Date | null, allDay: boolean): Promise<void> {
    const event = this.store.event(eventId);
    if (!event) {
      return;
    }
    const times = droppedTimes(start, end, allDay);
    this.undoState.set(null);
    // Auch ohne Änderung: Das Raster hat den Termin schon selbst versetzt.
    this.store.showMoved(eventId, times);
    const detail = sameTimes(event, times) ? null : await this.store.readDetail(eventId);
    if (!detail) {
      this.store.resetMoved(eventId);
      return;
    }
    const { people, rooms } = invited(detail);
    const series = event.isRecurring && fitsSeries(event, times);
    if (people.length > 0 || rooms.length > 0 || series) {
      this.questionState.set({ event, detail, times, series });
    } else {
      await this.save({ event, detail, times, series }, "occurrence");
    }
  }

  /** Antwort auf die Rückfrage. */
  async confirm(scope: EditScope): Promise<void> {
    const move = this.questionState();
    if (move) {
      this.questionState.set(null);
      await this.save(move, scope);
    }
  }

  cancel(): void {
    const move = this.questionState();
    if (move) {
      this.questionState.set(null);
      this.store.resetMoved(move.event.id);
    }
  }

  async undo(): Promise<void> {
    const step = this.undoState();
    this.undoState.set(null);
    await step?.run();
  }

  dismissUndo(): void {
    this.undoState.set(null);
  }

  private async save({ event, detail, times }: PendingMove, scope: EditScope): Promise<void> {
    if (!(await this.store.moveEvent(event.id, scope, moveInput(event, detail, times)))) {
      return;
    }
    const { people, rooms } = invited(detail);
    // Eingeladene bekämen eine zweite Nachricht; eine Serie ließe sich nicht sicher zurückdrehen.
    if (scope === "occurrence" && people.length === 0 && rooms.length === 0) {
      const { date, time } = describeWhen(times);
      const { moved, movedOccurrence } = texts.calendar.move;
      this.undoState.set({
        text: (event.isRecurring ? movedOccurrence : moved)(eventTitle(event), `${date}, ${time}`),
        key: event.id,
        run: () => this.moveBack(event),
      });
    }
  }

  /** Nimmt nur den Platz zurück; was sich sonst inzwischen geändert hat, bleibt. */
  private async moveBack(before: EventSummary): Promise<void> {
    const times: EventTimes = {
      start: before.start,
      end: before.end,
      isAllDay: before.isAllDay,
    };
    this.store.showMoved(before.id, times);
    const detail = await this.store.readDetail(before.id);
    if (detail) {
      const event = this.store.event(before.id) ?? before;
      await this.store.moveEvent(before.id, "occurrence", moveInput(event, detail, times));
    } else {
      this.store.resetMoved(before.id);
    }
  }
}
