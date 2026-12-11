import {
  CdkFixedSizeVirtualScroll,
  CdkVirtualForOf,
  CdkVirtualScrollViewport,
} from "@angular/cdk/scrolling";
import { Component, computed, input, output } from "@angular/core";

import { Icon } from "../../shared/icons/icon";
import { MailListEntry } from "./mail-store";
import { receivedLabel } from "./received-label";
import { conversationSubject } from "./subject";

/** Zeilenhöhe in Pixeln; Virtual Scroll braucht sie fest. */
export const MESSAGE_ROW_HEIGHT = 76;

/**
 * Mailliste eines Ordners, eine Zeile je Konversation oder je Mail; rendert
 * nur die sichtbaren Zeilen.
 */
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
  readonly entries = input.required<MailListEntry[]>();
  readonly selectedKey = input<string | null>(null);
  /** Bezugszeitpunkt für „heute“; im Test fest vorgegeben. */
  readonly now = input<Date>(new Date());
  /** Namen der Ordner je ID; gesetzt, zeigt jede Zeile ihren Ordner (Suchtreffer). */
  readonly folderNames = input<ReadonlyMap<string, string> | null>(null);
  readonly emptyText = input("Keine Mails in diesem Ordner.");
  /** `key` der angeklickten Zeile. */
  readonly selected = output<string>();

  protected readonly rowHeight = MESSAGE_ROW_HEIGHT;
  protected readonly trackByKey = (_: number, row: { key: string }) => row.key;

  protected readonly rows = computed(() => {
    const now = this.now();
    const folders = this.folderNames();
    return this.entries().map((e) => {
      const m = e.latest;
      const subject = e.messageCount > 1 ? conversationSubject(m.subject) : m.subject;
      return {
        key: e.key,
        isRead: e.unreadCount === 0,
        hasAttachments: e.hasAttachments,
        isFlagged: e.isFlagged,
        count: e.messageCount > 1 ? e.messageCount : null,
        from: m.fromName || m.fromAddress || "Unbekannter Absender",
        subject: subject || "(kein Betreff)",
        preview: m.preview ?? "",
        folder: folders ? (folders.get(m.folderId) ?? null) : null,
        isDraft: !!e.draft,
        receivedAt: m.receivedAt,
        received: receivedLabel(m.receivedAt, now),
      };
    });
  });
}
