import {
  CdkFixedSizeVirtualScroll,
  CdkVirtualForOf,
  CdkVirtualScrollViewport,
} from "@angular/cdk/scrolling";
import { Component, computed, input, output } from "@angular/core";

import { Icon } from "../../shared/icons/icon";
import { MessageSummary } from "./mail-api";
import { receivedLabel } from "./received-label";

/** Zeilenhöhe in Pixeln; Virtual Scroll braucht sie fest. */
export const MESSAGE_ROW_HEIGHT = 76;

/** Mailliste eines Ordners; rendert nur die sichtbaren Zeilen. */
@Component({
  selector: "app-message-list",
  imports: [
    CdkVirtualScrollViewport,
    CdkFixedSizeVirtualScroll,
    CdkVirtualForOf,
    Icon,
  ],
  templateUrl: "./message-list.html",
  styleUrl: "./message-list.css",
})
export class MessageList {
  readonly messages = input.required<MessageSummary[]>();
  readonly selectedId = input<string | null>(null);
  /** Bezugszeitpunkt für „heute“; im Test fest vorgegeben. */
  readonly now = input<Date>(new Date());
  readonly selected = output<string>();

  protected readonly rowHeight = MESSAGE_ROW_HEIGHT;
  protected readonly trackById = (_: number, row: { id: string }) => row.id;

  protected readonly rows = computed(() => {
    const now = this.now();
    return this.messages().map((m) => ({
      id: m.id,
      isRead: m.isRead,
      hasAttachments: m.hasAttachments,
      isFlagged: m.isFlagged,
      from: m.fromName || m.fromAddress || "Unbekannter Absender",
      subject: m.subject || "(kein Betreff)",
      preview: m.preview ?? "",
      receivedAt: m.receivedAt,
      received: receivedLabel(m.receivedAt, now),
    }));
  });
}
