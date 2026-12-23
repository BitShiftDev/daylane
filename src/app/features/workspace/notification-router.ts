import { Injector, Service, effect, inject, untracked } from "@angular/core";

import { onAnyAccountEvent } from "../account/account-events";
import { SessionStore } from "../account/session-store";
import type { EventSummary } from "../calendar/calendar-api";
import { CalendarStore } from "../calendar/calendar-store";
import { MailActionsStore } from "../mail/mail-actions-store";
import type { MessageSummary } from "../mail/mail-api";
import { MailStore } from "../mail/mail-store";
import { WorkspaceStore } from "./workspace-store";

/** Ein Klick auf eine Meldung; Spiegel von `NOTIFICATION_OPENED_EVENT` in `commands/notifications.rs`. */
export const NOTIFICATION_OPENED_EVENT = "notification-opened";

/** Wohin eine Meldung in ihrem Konto führt; Spiegel von `notify::Target`. */
export type NotificationTarget =
  | { kind: "message"; folderId: string; messageId: string; conversationId: string | null }
  | { kind: "folder"; folderId: string }
  | { kind: "event"; eventId: string; start: string; allDay: boolean };

/**
 * Führt nach einem Klick auf eine Meldung zu ihrem Konto und dort zur Mail,
 * zum Ordner oder zum Termin; ist es unter „Alle Konten“ schon zu sehen, bleibt
 * es dabei. Das Fenster holt der Rust-Kern schon nach vorn.
 */
@Service()
export class NotificationRouter {
  private readonly workspace = inject(WorkspaceStore);
  private readonly session = inject(SessionStore);
  private readonly mail = inject(MailStore);
  private readonly actions = inject(MailActionsStore);
  /** Den Kalender erst bei Bedarf, damit der Start ihn nicht mitlädt. */
  private readonly injector = inject(Injector);

  constructor() {
    onAnyAccountEvent<NotificationTarget>(NOTIFICATION_OPENED_EVENT, (target, accountId) => {
      if (this.session.knows(accountId)) {
        this.session.reveal(accountId);
        this.open(target, accountId);
      }
    });
  }

  open(target: NotificationTarget, accountId: string): void {
    switch (target.kind) {
      case "message":
        this.workspace.select("mail");
        this.mail.openMessage({ ...target, accountId, id: target.messageId });
        this.openWhenListed();
        break;
      case "folder":
        this.workspace.select("mail");
        this.mail.openFolder(target.folderId, accountId);
        break;
      case "event":
        this.injector.get(CalendarStore).openEvent(
          this.session.keyOf(accountId, target.eventId),
          target.start,
          target.allDay,
        );
        this.workspace.select("calendar");
        break;
    }
  }

  /** Zeigt einen Termin aus `CalendarStore` im Kalender. */
  showEvent({ id, start, isAllDay }: EventSummary): void {
    this.injector.get(CalendarStore).openEvent(id, start, isAllDay);
    this.workspace.select("calendar");
  }

  /**
   * Öffnet eine Mail in ihrem Ordner. Die Liste lädt nur die neuesten Mails;
   * steht sie nicht darin, öffnet sie sich als Treffer der Suche nach `query`.
   */
  openMessage(message: MessageSummary, query: string): void {
    const { accountId, folderId, id, conversationId } = message;
    this.open({ kind: "message", folderId, messageId: id, conversationId }, accountId);
    const key = this.mail.selectedKey();
    const watcher = effect(
      () => {
        if (this.mail.selectedKey() !== key || this.mail.selectedEntry()) {
          watcher.destroy();
        } else if (this.mail.entries.hasValue() && !this.mail.entries.isLoading()) {
          untracked(() => {
            this.mail.showHit(query, message);
            this.openWhenListed();
          });
          watcher.destroy();
        }
      },
      { injector: this.injector },
    );
  }

  /**
   * Öffnet die gewählte Zeile wie ein Klick in die Liste (also auch „gelesen
   * beim Öffnen“), sobald die Liste des Ordners sie enthält. Wählt jemand
   * vorher etwas anderes, bleibt es dabei.
   */
  openWhenListed(): void {
    const key = this.mail.selectedKey();
    if (!key) {
      return;
    }
    const watcher = effect(
      () => {
        if (this.mail.selectedKey() !== key) {
          watcher.destroy();
        } else if (this.mail.selectedEntry()) {
          untracked(() => this.actions.open(key));
          watcher.destroy();
        }
      },
      { injector: this.injector },
    );
  }
}
