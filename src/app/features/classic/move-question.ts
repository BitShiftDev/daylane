import { Component, ElementRef, computed, effect, inject, viewChild } from "@angular/core";

import { formatList } from "../../texts/format";
import { texts } from "../../texts/texts";
import type { Attendee } from "../calendar/calendar-api";
import { describeWhen, eventTitle } from "../calendar/calendar-format";
import { invited } from "../calendar/event-move";
import { EventDesk } from "./event-desk";

/** So viele Eingeladene nennt die Rückfrage mit Namen. */
const NAMED = 3;

/** Rückfrage nach dem Ziehen eines Termins; Esc und „Abbrechen“ setzen ihn zurück. */
@Component({
  selector: "app-move-question",
  template: `
    @if (view(); as view) {
      <dialog
        #dialog
        tabindex="-1"
        aria-labelledby="move-title"
        aria-describedby="move-note"
        (cancel)="cancel($event)"
        (keydown)="$event.stopPropagation()"
      >
        <h2 id="move-title">{{ view.heading }}</h2>
        <p class="subject">{{ view.title }}</p>
        <dl>
          <dt>{{ t.before }}</dt>
          <dd>{{ view.before }}</dd>
          <dt>{{ t.after }}</dt>
          <dd class="new">{{ view.after }}</dd>
        </dl>
        <div id="move-note">
          @for (note of view.notes; track note) {
            <p>{{ note }}</p>
          }
        </div>
        <div class="buttons">
          @if (view.series) {
            <button type="button" class="primary" (click)="desk.confirm('occurrence')">
              {{ scope.occurrenceOnly }}
            </button>
            <button type="button" (click)="desk.confirm('series')">{{ scope.series }}</button>
          } @else {
            <button type="button" class="primary" (click)="desk.confirm('occurrence')">
              {{ view.confirm }}
            </button>
          }
          <button type="button" class="quiet" (click)="desk.cancel()">{{ cancelLabel }}</button>
        </div>
      </dialog>
    }
  `,
  styles: `
    :host {
      display: contents;
    }
    dialog {
      width: min(30rem, calc(100vw - 2rem));
      padding: 1.3rem 1.5rem;
      border: 1px solid var(--line);
      border-radius: 14px;
      outline: none;
      background: var(--bg);
      color: var(--text);
      box-shadow: 0 12px 40px color-mix(in srgb, var(--shadow) 25%, transparent);
    }
    dialog::backdrop {
      background: color-mix(in srgb, var(--scrim) 20%, transparent);
    }
    h2,
    p,
    dl,
    dd {
      margin: 0;
    }
    h2 {
      font-size: 1.25rem;
    }
    .subject {
      margin-top: 0.3rem;
      font-weight: 600;
      overflow-wrap: anywhere;
    }
    dl {
      display: grid;
      grid-template-columns: auto 1fr;
      gap: 0.2rem 0.9rem;
      margin-top: 0.9rem;
    }
    dt {
      color: var(--muted);
    }
    .new {
      font-weight: 600;
    }
    #move-note {
      display: grid;
      gap: 0.4rem;
      margin-top: 0.9rem;
      overflow-wrap: anywhere;
    }
    .buttons {
      display: flex;
      flex-wrap: wrap;
      gap: 0.5rem;
      margin-top: 1.2rem;
    }
  `,
})
export class MoveQuestion {
  protected readonly t = texts.calendar.move;
  protected readonly scope = texts.calendar.scope;
  protected readonly cancelLabel = texts.common.cancel;
  protected readonly desk = inject(EventDesk);
  private readonly dialog = viewChild<ElementRef<HTMLDialogElement>>("dialog");

  protected readonly view = computed(() => {
    const move = this.desk.question();
    if (!move) {
      return null;
    }
    const { event, times, detail, series } = move;
    const { people, rooms } = invited(detail);
    const { title, confirm } =
      event.start !== times.start || event.isAllDay !== times.isAllDay
        ? this.t.move
        : event.end < times.end
          ? this.t.extend
          : this.t.shorten;
    const notes: string[] = [];
    if (people.length > 0) {
      notes.push(this.t.invited(nameList(people), people.length));
    }
    if (rooms.length > 0) {
      notes.push(this.t.rooms(nameList(rooms)));
    }
    if (event.isRecurring && !series) {
      notes.push(this.t.onlyThisOne);
    }
    const when = describeWhen(event);
    const target = describeWhen(times);
    return {
      heading: title,
      confirm,
      title: eventTitle(event),
      before: `${when.date}, ${when.time}`,
      after: `${target.date}, ${target.time}`,
      notes,
      series,
    };
  });

  constructor() {
    effect(() => {
      const dialog = this.dialog()?.nativeElement;
      if (!dialog || dialog.open) {
        return;
      }
      // jsdom kennt `showModal` nicht; dort genügt das Attribut.
      if (typeof dialog.showModal === "function") {
        dialog.showModal();
      } else {
        dialog.setAttribute("open", "");
      }
    });
  }

  protected cancel(event: Event): void {
    event.preventDefault();
    this.desk.cancel();
  }
}

/** „Anna, Ben, Clara und 2 weitere“. */
function nameList(attendees: readonly Attendee[]): string {
  const t = texts.calendar.move;
  const names = attendees.map((a) => a.name || a.address || t.unknownPerson);
  const rest = names.length - NAMED;
  // Ein einzelner Rest ist so kurz wie sein Name.
  const shown = rest > 1 ? [...names.slice(0, NAMED), t.others(rest)] : names;
  return formatList(shown);
}
