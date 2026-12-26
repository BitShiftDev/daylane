import { Component, computed, inject, input, output } from "@angular/core";

import { Clock } from "../../shared/clock";
import { Icon } from "../../shared/icons/icon";
import { texts } from "../../texts/texts";
import type { Owned, OwnedId } from "../account/owned";
import { SessionStore } from "../account/session-store";
import { planLabel } from "../lane/plan-format";
import { OutboxItem } from "./mail-api";

interface OutboxRow {
  item: OutboxItem & Owned;
  /** Adresse des Kontos, wenn mehrere zu sehen sind. */
  account: string | null;
  subject: string;
  to: string;
  status: string;
  /** Ohne den Nutzer geht es nicht weiter. */
  stuck: boolean;
  /** Wartet auf ihren Zeitpunkt und lässt sich noch bearbeiten. */
  scheduled: boolean;
  /** Letzte Fehlermeldung, als Tooltip bei wartenden Mails. */
  detail: string | null;
}

/** Die Mail wartet auf ihren Zeitpunkt: Bedenkzeit oder „Später senden“. */
export function isScheduled(item: OutboxItem): boolean {
  return (
    item.status === "queued" &&
    item.attempts === 0 &&
    Date.parse(item.nextAttemptAt) > Date.now()
  );
}

function statusText(item: OutboxItem, scheduled: boolean, now: Date): string {
  const t = texts.mail.outbox;
  if (item.status === "unclear") {
    return t.unclear;
  }
  if (item.status === "failed") {
    const reason = item.lastError ?? texts.changes.unknownError;
    return item.accepted ? t.sentWithoutCopy(reason) : t.rejected(reason);
  }
  if (scheduled) {
    return t.scheduled(planLabel(new Date(item.nextAttemptAt), now));
  }
  if (item.attempts === 0) {
    return t.sending;
  }
  return item.accepted ? t.copyWaits : t.waiting;
}

function row(item: OutboxItem & Owned, account: string | null, now: Date): OutboxRow {
  const stuck = item.status !== "queued";
  const scheduled = isScheduled(item);
  return {
    item,
    account,
    subject: item.subject || texts.common.noSubject,
    to: item.to.map((r) => r.name || r.address).join(", "),
    status: statusText(item, scheduled, now),
    stuck,
    scheduled,
    detail: stuck ? null : item.lastError,
  };
}

/** Mails, die noch nicht beim Anbieter angekommen sind. Nur sichtbar, wenn es welche gibt. */
@Component({
  selector: "app-outbox-panel",
  imports: [Icon],
  template: `
    <h3 id="outbox-title">
      <dl-icon name="outbox" [size]="16" />
      {{ t.title(rows().length) }}
    </h3>
    <ul aria-labelledby="outbox-title">
      @for (r of rows(); track r.item) {
        <li [class.stuck]="r.stuck">
          <span class="subject">{{ r.subject }}</span>
          <span class="muted to">{{ t.to(r.to) }}</span>
          @if (r.account) {
            <span class="muted to">{{ t.from(r.account) }}</span>
          }
          <span class="status" [attr.title]="r.detail">{{ r.status }}</span>
          <span class="actions">
            <button type="button" class="quiet" (click)="retried.emit(r.item)">
              {{ r.scheduled ? t.sendNow : r.item.status === "unclear" ? t.sendAgain : common.retry }}
            </button>
            @if (r.item.status === "unclear") {
              <button type="button" class="quiet" (click)="confirmed.emit(r.item)">{{ t.fileAsSent }}</button>
            }
            @if (r.scheduled) {
              <button type="button" class="quiet" (click)="recalled.emit(r.item)">{{ t.edit }}</button>
            } @else {
              <button type="button" class="quiet" (click)="discarded.emit(r.item)">
                {{ r.item.accepted ? t.skipCopy : common.discard }}
              </button>
            }
          </span>
        </li>
      }
    </ul>
  `,
  styleUrl: "./outbox-panel.css",
})
export class OutboxPanel {
  protected readonly t = texts.mail.outbox;
  protected readonly common = texts.common;

  readonly items = input.required<(OutboxItem & Owned)[]>();
  readonly retried = output<OwnedId>();
  readonly discarded = output<OwnedId>();
  /** Eine Mail mit offenem Ausgang gilt als gesendet. */
  readonly confirmed = output<OwnedId>();
  /** Eine geplante Mail soll zurück ins Formular. */
  readonly recalled = output<OwnedId>();

  private readonly clock = inject(Clock);
  private readonly session = inject(SessionStore);

  /** `clock.now` lässt eine Mail zur vollen Minute von „geplant“ zu „wird gesendet“ wechseln. */
  protected readonly rows = computed(() => 
    this.items().map((item) =>
      row(item, this.session.shownName(item.accountId), this.clock.now()),
    ),
  );
}
