import { Component, computed, inject, output } from "@angular/core";

import { SessionStore } from "../account/session-store";
import { MailApi } from "../mail/mail-api";
import { EditScope } from "./calendar-api";
import { canChange } from "./calendar-format";
import { CalendarStore } from "./calendar-store";
import { EventDetailPanel, ResponseRequest } from "./event-detail";
import { EventForm } from "./event-form";

/**
 * Details des gewählten Termins oder das offene Formular; ohne beides leer.
 * Breite und Trennlinie bestimmt die Ansicht über `--detail-width`,
 * `--form-width` und `--panel-border`.
 */
@Component({
  selector: "app-calendar-panel",
  imports: [EventDetailPanel, EventForm],
  template: `
    @if (store.editor(); as editor) {
      <app-event-form [editor]="editor" />
    } @else if (store.selectedEvent(); as event) {
      <app-event-detail
        [event]="event"
        [calendar]="store.selectedCalendar()"
        [account]="account()"
        [detail]="store.detail.hasValue() ? store.detail.value() : null"
        [detailError]="store.detailError()"
        [canEdit]="canEdit()"
        [canRespond]="canRespond()"
        [actionError]="store.actionError()"
        (closed)="store.select(null)"
        (linkOpened)="openLink($event)"
        (edit)="edit($event)"
        (remove)="remove($event)"
        (respond)="respond($event)"
      />
    }
  `,
  styles: `
    :host {
      display: grid;
      grid-template-rows: minmax(0, 1fr);
      min-height: 0;
    }
    app-event-detail,
    app-event-form {
      width: var(--detail-width, 22rem);
      border-left: var(--panel-border, 1px solid var(--line));
    }
    app-event-form {
      width: var(--form-width, 26rem);
    }
  `,
})
export class CalendarPanel {
  protected readonly store = inject(CalendarStore);
  private readonly mailApi = inject(MailApi);
  private readonly session = inject(SessionStore);

  protected readonly account = computed(() => {
    const calendar = this.store.selectedCalendar();
    return calendar && this.session.shownName(calendar.accountId);
  });

  /** Der gewählte Termin wird gleich gelöscht. */
  readonly removing = output<void>();

  protected readonly canEdit = computed(() => {
    const event = this.store.selectedEvent();
    return event !== null && canChange(event, this.store.selectedCalendar());
  });

  /** Auf Einladungen anderer lässt sich antworten, solange sie nicht abgesagt sind. */
  protected readonly canRespond = computed(() => {
    const event = this.store.selectedEvent();
    const calendar = this.store.selectedCalendar();
    return Boolean(event && calendar?.canEdit && !event.isOrganizer && !event.isCancelled);
  });

  protected edit(scope: EditScope): void {
    this.store.startEdit(scope);
  }

  protected remove(scope: EditScope): void {
    const event = this.store.selectedEvent();
    if (event) {
      this.removing.emit();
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
