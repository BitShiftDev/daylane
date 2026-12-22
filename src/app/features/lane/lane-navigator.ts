import { Injector, Service, effect, inject, untracked } from "@angular/core";

import type { EventSummary } from "../calendar/calendar-api";
import { ComposeStore } from "../mail/compose-store";
import type { MessageSummary, Recipient } from "../mail/mail-api";
import { MailStore } from "../mail/mail-store";
import { NotificationRouter } from "../workspace/notification-router";
import { WorkspaceStore } from "../workspace/workspace-store";
import { FolderStore } from "./folder-store";
import { PersonStore } from "./person-store";

/** Wege zwischen den Bereichen der neuen Oberfläche: zu Mails, Ordnern, Personen und Terminen. */
@Service()
export class LaneNavigator {
  private readonly workspace = inject(WorkspaceStore);
  private readonly router = inject(NotificationRouter);
  private readonly mail = inject(MailStore);
  private readonly compose = inject(ComposeStore);
  private readonly folders = inject(FolderStore);
  private readonly people = inject(PersonStore);
  private readonly injector = inject(Injector);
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
   * Öffnet eine Mail in ihrem Ordner, im Posteingang also in „Angekommen“. Die
   * Liste lädt nur die neuesten Mails; steht sie nicht darin, öffnet sie sich
   * als Treffer der Suche nach `query`.
   */
  openMail(message: MessageSummary, query: string): void {
    const { folderId, id, conversationId } = message;
    const folders = this.mail.folders.hasValue() ? this.mail.folders.value() : [];
    if (folders.find((f) => f.id === folderId)?.role === "drafts") {
      this.openFolder(folderId);
      void this.compose.adoptDraft(id);
      return;
    }
    this.folders.release();
    this.router.open({ kind: "message", folderId, messageId: id, conversationId });
    const key = this.mail.selectedKey();
    const watcher = effect(
      () => {
        if (this.mail.selectedKey() !== key || this.mail.selectedEntry()) {
          watcher.destroy();
        } else if (this.mail.entries.hasValue() && !this.mail.entries.isLoading()) {
          untracked(() => {
            this.mail.showHit(query, id);
            this.router.openWhenListed();
          });
          watcher.destroy();
        }
      },
      { injector: this.injector },
    );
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
    void this.people.open(address, name, this.origin());
    this.workspace.select("contacts");
  }

  closePerson(): void {
    const origin = this.people.close();
    if (origin) {
      this.returned = true;
      this.workspace.select(origin);
    }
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
