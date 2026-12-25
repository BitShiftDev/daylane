import { Service, inject } from "@angular/core";

import { SessionStore } from "../account/session-store";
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
  private readonly session = inject(SessionStore);
  private readonly mail = inject(MailStore);
  private readonly compose = inject(ComposeStore);
  private readonly folders = inject(FolderStore);
  private readonly people = inject(PersonStore);
  private returned = false;

  /** Ordner zeigt nur ihr eigenes Konto, auch wenn gerade alle zu sehen sind. */
  openFolder(folderId: string, accountId: string): void {
    this.session.showOnly(accountId);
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
    if (this.mail.roleOf(message) === "drafts") {
      this.openFolder(message.folderId, message.accountId);
      void this.compose.adoptDraft(message.id);
      return;
    }
    this.folders.release();
    this.router.openMessage(message, query);
  }

  openEvent(event: EventSummary): void {
    this.router.showEvent(event);
  }

  /** Ohne Kontakte gibt es keine Personen; dann zeigt die Mail, was es von und an sie gibt. */
  openPerson(address: string, name: string | null): void {
    if (!this.workspace.has("contacts")) {
      this.openHits(address);
      return;
    }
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
