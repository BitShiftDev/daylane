import { Component, computed, input } from "@angular/core";

import { MessageSummary } from "../account/account-api";

const RECEIVED_FORMAT = new Intl.DateTimeFormat("de-DE", {
  dateStyle: "medium",
  timeStyle: "short",
});

/** Einfache Liste der neuesten Mails. Die richtige Mailansicht folgt in Phase 1. */
@Component({
  selector: "app-inbox-list",
  template: `
    @if (rows().length === 0) {
      <p class="empty">Noch keine Mails abgerufen.</p>
    } @else {
      <ul>
        @for (row of rows(); track row.id) {
          <li [class.unread]="!row.isRead">
            <span class="from">{{ row.from }}</span>
            <time [attr.datetime]="row.receivedAt">{{ row.received }}</time>
            <span class="subject">{{ row.subject }}</span>
            <span class="preview">{{ row.preview }}</span>
          </li>
        }
      </ul>
    }
  `,
  styleUrl: "./inbox-list.css",
})
export class InboxList {
  readonly messages = input.required<MessageSummary[]>();

  protected readonly rows = computed(() =>
    this.messages().map((m) => ({
      id: m.id,
      isRead: m.isRead,
      from: m.fromName || m.fromAddress || "Unbekannter Absender",
      subject: m.subject || "(kein Betreff)",
      preview: m.preview ?? "",
      receivedAt: m.receivedAt,
      received: m.receivedAt
        ? RECEIVED_FORMAT.format(new Date(m.receivedAt))
        : "",
    })),
  );
}
