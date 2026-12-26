import { Component, computed, inject } from "@angular/core";

import { Clock } from "../../shared/clock";
import { describeError } from "../../shared/command-error";
import { AreaNotices } from "../areas/area-notices";
import { MailActionsStore } from "../mail/mail-actions-store";
import { MailNotices } from "../mail/mail-notices";
import { OutboxPanel, isScheduled } from "../mail/outbox-panel";
import { OutboxStore } from "../mail/outbox-store";
import { SendUndo } from "../mail/send-undo";

/** Meldungen über den Mails der Zeitspur: Fehler, Postausgang und abgelehnte Änderungen. */
@Component({
  selector: "app-lane-notices",
  imports: [AreaNotices, MailNotices, OutboxPanel],
  template: `
    <app-mail-notices />
    @if (outbox.error(); as error) {
      <p class="error" role="alert">{{ describeError(error) }}</p>
    }
    @if (stuckOutbox().length > 0) {
      <app-outbox-panel
        [items]="stuckOutbox()"
        (retried)="outbox.retry($event)"
        (discarded)="outbox.discard($event)"
        (confirmed)="outbox.confirm($event)"
        (recalled)="sending.recall($event)"
      />
    }
    <app-area-notices [area]="actions" />
  `,
  styles: `
    .error {
      margin: 0.5rem;
      padding: 0.5rem 0.75rem;
      border-radius: 6px;
      background: var(--error-bg);
      color: var(--error-fg);
    }
  `,
})
export class LaneNotices {
  protected readonly actions = inject(MailActionsStore);
  protected readonly outbox = inject(OutboxStore);
  protected readonly sending = inject(SendUndo);
  private readonly clock = inject(Clock);
  protected readonly describeError = describeError;

  /** Was gleich gesendet ist, steht nicht erst da; nur was geplant ist oder hängt. */
  protected readonly stuckOutbox = computed(() => {
    // Zur vollen Minute neu: Dann ist eine geplante Mail fällig.
    this.clock.now();
    return this.sending
      .otherOutbox()
      .filter((item) => item.status !== "queued" || item.attempts > 0 || isScheduled(item));
  });
}
