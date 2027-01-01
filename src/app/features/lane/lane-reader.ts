import { Component, ElementRef, computed, inject, input, output, viewChild } from "@angular/core";

import { texts } from "../../texts/texts";
import { ComposeForm } from "../mail/compose-form";
import { ComposeStore } from "../mail/compose-store";
import { ConversationView } from "../mail/conversation-view";
import { MailStore } from "../mail/mail-store";
import type { FreeSlots } from "./free-slots";
import { LaneNavigator } from "./lane-navigator";

/**
 * Die offene Mail samt Verlauf, die Antwort darunter. Ein Klick auf einen
 * Namen öffnet die Seite dieser Person.
 */
@Component({
  selector: "app-lane-reader",
  imports: [ComposeForm, ConversationView],
  template: `
    @if (mail.threadProblem(); as problem) {
      <p role="alert">{{ problem }}</p>
      <button type="button" (click)="mail.thread.reload()">{{ retry }}</button>
    } @else if (mail.threadMessages(); as messages) {
      <app-conversation-view
        [messages]="messages"
        [folderId]="mail.threadFolderId()"
        [folders]="mail.threadFolders()"
        [linksPeople]="true"
        (linkOpened)="mail.openLink($event)"
        [changesLabels]="changesLabels()"
        (labelRemoved)="labelRemoved.emit($event)"
        (labelOpened)="navigator.openFolder($event.id, $event.accountId)"
        (personOpened)="navigator.openPerson($event.address, $event.name)"
        (composed)="compose.openFor($event.kind, $event.message, $event.detail)"
      />
    } @else if (mail.listEntries() && !mail.selectedEntry()) {
      <p>{{ gone() }}</p>
    }
    @for (draft of drafts(); track draft.id) {
      <div class="reply">
        <app-compose-form
          [draft]="draft"
          [offerDone]="offerDone() && draft.kind !== 'forward'"
          [freeTimes]="draft.kind === 'forward' ? null : freeTimes()"
          (sent)="sent.emit($event.done)"
          (closed)="compose.close()"
        />
      </div>
    }
  `,
  styleUrl: "./lane-reader.css",
  host: { role: "article", tabindex: "-1", "[attr.aria-label]": "label" },
})
export class LaneReader {
  protected readonly label = texts.lane.reader.label;
  protected readonly retry = texts.common.retry;

  protected readonly mail = inject(MailStore);
  protected readonly compose = inject(ComposeStore);
  protected readonly navigator = inject(LaneNavigator);
  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;

  /** Bietet „Senden und erledigen“ an. */
  readonly offerDone = input(false);
  /** Freie Zeiten, die sich in die Antwort einfügen lassen. */
  readonly freeTimes = input<ReturnType<FreeSlots["offer"]>>(null);
  /** Hinweis, wenn die Mail nicht mehr da ist, wo man sie geöffnet hat. */
  readonly gone = input(texts.lane.reader.goneFromFolder);

  /** Labels lassen sich an der Mail entfernen. */
  readonly changesLabels = input(false);
  readonly labelRemoved = output<string>();

  /** Die Antwort ist unterwegs; `true` mit „erledigen“. */
  readonly sent = output<boolean>();

  protected readonly drafts = inlineDrafts();

  private readonly conversation = viewChild(ConversationView);

  /** Druckt die neueste Mail des Verlaufs; `false`, wenn das nicht geht. */
  print(): boolean {
    return this.conversation()?.print("paper") ?? false;
  }

  focus(): void {
    this.host.focus({ preventScroll: true });
  }
}

/** Antworten auf die offene Mail; sie stehen unter dem Verlauf. Im Injektionskontext aufrufen. */
export function inlineDrafts() {
  const mail = inject(MailStore);
  const compose = inject(ComposeStore);
  return computed(() => {
    const ids = new Set(mail.threadMessages()?.map((m) => m.id));
    return compose.open().filter((d) => d.kind !== "new" && ids.has(d.sourceMessageId ?? ""));
  });
}
