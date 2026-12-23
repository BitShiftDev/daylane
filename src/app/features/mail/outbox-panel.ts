import { Component, computed, inject, input, output } from "@angular/core";

import { Clock } from "../../shared/clock";
import { Icon } from "../../shared/icons/icon";
import { planLabel } from "../lane/plan-format";
import { OutboxItem } from "./mail-api";

interface OutboxRow {
  id: string;
  subject: string;
  to: string;
  status: string;
  failed: boolean;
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

function row(item: OutboxItem, now: Date): OutboxRow {
  const failed = item.status === "failed";
  const scheduled = isScheduled(item);
  const status = failed
    ? `Abgelehnt: ${item.lastError ?? "unbekannter Fehler"}`
    : scheduled
      ? `Wird ${planLabel(new Date(item.nextAttemptAt), now)} gesendet`
      : item.attempts === 0
        ? "Wird gesendet …"
        : "Wartet auf Verbindung";
  return {
    id: item.id,
    subject: item.subject || "(kein Betreff)",
    to: item.to.map((r) => r.name || r.address).join(", "),
    status,
    failed,
    scheduled,
    detail: failed ? null : item.lastError,
  };
}

/** Mails, die noch nicht beim Anbieter angekommen sind. Nur sichtbar, wenn es welche gibt. */
@Component({
  selector: "app-outbox-panel",
  imports: [Icon],
  template: `
    <h3 id="outbox-title">
      <dl-icon name="outbox" [size]="16" />
      Postausgang ({{ rows().length }})
    </h3>
    <ul aria-labelledby="outbox-title">
      @for (r of rows(); track r.id) {
        <li [class.failed]="r.failed">
          <span class="subject">{{ r.subject }}</span>
          <span class="muted to">An: {{ r.to }}</span>
          <span class="status" [attr.title]="r.detail">{{ r.status }}</span>
          <span class="actions">
            <button type="button" class="quiet" (click)="retried.emit(r.id)">
              {{ r.scheduled ? "Jetzt senden" : "Erneut versuchen" }}
            </button>
            @if (r.scheduled) {
              <button type="button" class="quiet" (click)="recalled.emit(r.id)">Bearbeiten</button>
            } @else {
              <button type="button" class="quiet" (click)="discarded.emit(r.id)">Verwerfen</button>
            }
          </span>
        </li>
      }
    </ul>
  `,
  styleUrl: "./outbox-panel.css",
})
export class OutboxPanel {
  readonly items = input.required<OutboxItem[]>();
  readonly retried = output<string>();
  readonly discarded = output<string>();
  /** Eine geplante Mail soll zurück ins Formular. */
  readonly recalled = output<string>();

  private readonly clock = inject(Clock);

  /** `clock.now` lässt eine Mail zur vollen Minute von „geplant“ zu „wird gesendet“ wechseln. */
  protected readonly rows = computed(() => this.items().map((item) => row(item, this.clock.now())));
}
