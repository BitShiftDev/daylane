import { Component, computed, inject } from "@angular/core";

import { describeError } from "../../shared/command-error";
import { MailActionsStore } from "../mail/mail-actions-store";
import { MailChangesPanel } from "../mail/mail-changes-panel";
import { MailNotices } from "../mail/mail-notices";
import { OutboxPanel } from "../mail/outbox-panel";
import { OutboxStore } from "../mail/outbox-store";

/** Meldungen über den Mails der neuen Oberfläche: Fehler, Postausgang und abgelehnte Änderungen. */
@Component({
  selector: "app-lane-notices",
  imports: [MailChangesPanel, MailNotices, OutboxPanel],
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
      />
    }
    @if (actions.failedChanges().length > 0 || actions.deferredChanges() > 0) {
      <app-mail-changes-panel
        [failed]="actions.failedChanges()"
        [deferred]="actions.deferredChanges()"
        (retried)="actions.retry($event)"
        (discarded)="actions.discard($event)"
      />
    }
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
  protected readonly describeError = describeError;

  /** Was gleich gesendet ist, steht nicht erst da; nur was hängt oder abgelehnt wurde. */
  protected readonly stuckOutbox = computed(() =>
    this.outbox.list().filter((item) => item.status === "failed" || item.attempts > 0),
  );
}
