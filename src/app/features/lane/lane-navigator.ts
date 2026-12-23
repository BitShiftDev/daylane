import { Service, inject } from "@angular/core";

import type { EventSummary } from "../calendar/calendar-api";
import { ComposeStore } from "../mail/compose-store";
import type { MessageSummary, Recipient } from "../mail/mail-api";
import { MailStore } from "../mail/mail-store";
import { NotificationRouter } from "../workspace/notification-router";
import { WorkspaceStore } from "../workspace/workspace-store";
import { FolderStore } from "./folder-store";
import { PersonStore } from "./person-store";

/** Wege zwischen den Bereichen der Zeitspur: zu Mails, Ordnern, Personen und Terminen. */
@Service()
export class LaneNavigator {
  private readonly workspace = inject(WorkspaceStore);
  private readonly router = inject(NotificationRouter);
  private readonly mail = inject(MailStore);
  private readonly compose = inject(ComposeStore);
  private readonly folders = inject(FolderStore);
  private readonly people = inject(PersonStore);
  private returned = false;

  openFolder(folderId: string): void {
    this.folders.show(folderId);
    this.workspace.select("mail");
  }

  openHits(text: string): void {
    this.folders.showHits(text);
    this.workspace.select("mail");
  }

  /**
   * Öffnet eine Mail in ihrem Ordner, im Posteingang also in „Angekommen“;
   * `query` wie bei `NotificationRouter.openMessage`.
   */
  openMail(message: MessageSummary, query: string): void {
    const { folderId, id } = message;
    const folders = this.mail.folders.hasValue() ? this.mail.folders.value() : [];
    if (folders.find((f) => f.id === folderId)?.role === "drafts") {
      this.openFolder(folderId);
      void this.compose.adoptDraft(id);
      return;
    }
    this.folders.release();
    this.router.openMessage(message, query);
  }

  openEvent(event: EventSummary): void {
    this.router.open({
      kind: "event",
      eventId: event.id,
      start: event.start,
      allDay: event.isAllDay,
    });
  }

  openPerson(address: string, name: string | null): void {
    this.people.open(address, name, this.origin());
    this.workspace.select("contacts");
  }

  closePerson(): void {
    this.people.close((origin) => {
      if (origin) {
        this.returned = true;
        this.workspace.select(origin);
      }
    });
  }

  /** Ob ein Bereich gerade durch „Zurück“ erschien; er übernimmt dann den Fokus. */
  takeReturn(): boolean {
    const { returned } = this;
    this.returned = false;
    return returned;
  }

  writeTo(recipient: Recipient): void {
    this.compose.openNewTo([recipient]);
    this.workspace.select("mail");
  }

  private origin() {
    const area = this.workspace.area();
    return area === "contacts" ? null : area;
  }
}
