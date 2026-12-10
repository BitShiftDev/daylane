import { Component, computed, input, output } from "@angular/core";

import { Icon } from "../../shared/icons/icon";
import { OutboxItem } from "./mail-api";

interface OutboxRow {
  id: string;
  subject: string;
  to: string;
  status: string;
  failed: boolean;
  /** Letzte Fehlermeldung, als Tooltip bei wartenden Mails. */
  detail: string | null;
}

function row(item: OutboxItem): OutboxRow {
  const failed = item.status === "failed";
  const status = failed
    ? `Abgelehnt: ${item.lastError ?? "unbekannter Fehler"}`
    : item.attempts === 0
      ? "Wird gesendet …"
      : "Wartet auf Verbindung";
  return {
    id: item.id,
    subject: item.subject || "(kein Betreff)",
    to: item.to.map((r) => r.name || r.address).join(", "),
    status,
    failed,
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
              Erneut versuchen
            </button>
            <button type="button" class="quiet" (click)="discarded.emit(r.id)">Verwerfen</button>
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

  protected readonly rows = computed(() => this.items().map(row));
}
