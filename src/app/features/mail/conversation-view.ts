import { Component, computed, inject, input, linkedSignal, output, signal, viewChildren } from "@angular/core";

import { texts } from "../../texts/texts";
import { AccountTag } from "../account/account-tag";
import { OwnedId } from "../account/owned";
import { SessionStore } from "../account/session-store";
import { FolderSummary, MessageSummary } from "./mail-api";
import type { PrintMode } from "./mail-printer";
import { conversationSubject } from "./subject";
import { ComposeRequest, PersonLink, ThreadMessage } from "./thread-message";

/**
 * Verlauf einer Konversation im Lesebereich, älteste Mail oben. Aufgeklappt
 * sind anfangs die neueste und alle ungelesenen Mails.
 */
@Component({
  selector: "app-conversation-view",
  imports: [AccountTag, ThreadMessage],
  template: `
    <header class="thread-head">
      <h2>{{ subject() }}</h2>
      @if (messages().length > 1) {
        <p class="muted">{{ t.count(messages().length) }}</p>
      }
      @if (account(); as account) {
        <p class="muted account">
          <app-account-tag aria-hidden="true" [accountId]="account.id" />
          <span>{{ t.inAccount(account.name) }}</span>
        </p>
      }
    </header>
    <ol class="thread">
      @for (m of messages(); track m.id) {
        <li>
          <app-thread-message
            [message]="m"
            [expanded]="expanded().has(m.id)"
            [collapsible]="messages().length > 1"
            [folderName]="otherFolderName(m)"
            (toggled)="toggle(m.id)"
            [linksPeople]="linksPeople()"
            [replies]="!newestInToolbar() || !$last"
            (linkOpened)="linkOpened.emit($event)"
            (personOpened)="personOpened.emit($event)"
            [changesLabels]="changesLabels()"
            (labelOpened)="labelOpened.emit($event)"
            (labelRemoved)="labelRemoved.emit($event)"
            (linkHovered)="hoveredLink.set($event)"
            (composed)="composed.emit($event)"
          />
        </li>
      }
    </ol>
    @if (hoveredLink(); as link) {
      <p class="link-target">{{ link }}</p>
    }
  `,
  styleUrl: "./conversation-view.css",
})
export class ConversationView {
  protected readonly t = texts.mail.reading;

  private readonly session = inject(SessionStore);

  /** Mails der Konversation, älteste zuerst. */
  readonly messages = input.required<MessageSummary[]>();
  /** Angezeigter Ordner; Mails aus anderen Ordnern tragen dessen Namen. */
  readonly folderId = input<string | null>(null);
  readonly folders = input<FolderSummary[]>([]);
  /** Namen lassen sich anklicken und melden `personOpened`. */
  readonly linksPeople = input(false);
  /** Auf die neueste Mail antwortet man über eine Leiste darüber; Knöpfe haben nur die älteren. */
  readonly newestInToolbar = input(false);
  /** Labels lassen sich an der Mail entfernen und melden `labelRemoved`. */
  readonly changesLabels = input(false);
  readonly linkOpened = output<string>();
  readonly personOpened = output<PersonLink>();
  /** Ein Schildchen an einer Mail ist angeklickt. */
  readonly labelOpened = output<OwnedId>();
  /** Dieses Label soll von der Konversation weg. */
  readonly labelRemoved = output<string>();
  readonly composed = output<ComposeRequest>();

  /** Konto der Konversation; `null`, solange nur eines zu sehen ist. */
  protected readonly account = computed(() => {
    const id = this.messages().at(-1)?.accountId;
    const name = id && this.session.shownName(id);
    return id && name ? { id, name } : null;
  });

  /** Mehrere Mails: Betreff ohne „AW:“ usw., eine Mail: ihr Betreff, wie er ist. */
  protected readonly subject = computed(() => {
    const messages = this.messages();
    const newest = messages.at(-1)?.subject ?? null;
    const subject = messages.length > 1 ? conversationSubject(newest) : newest;
    return subject || texts.common.noSubject;
  });

  /**
   * Aufgeklappte Mails. Kommt eine Mail zur selben Konversation hinzu, bleibt
   * die Wahl erhalten und die neue Mail folgt der Regel für den Anfang.
   */
  protected readonly expanded = linkedSignal<MessageSummary[], ReadonlySet<string>>({
    source: this.messages,
    computation: (messages, previous) => {
      const known = new Set(previous?.source.map((m) => m.id));
      const sameThread = messages.some((m) => known.has(m.id));
      const open = new Set<string>();
      messages.forEach((m, index) => {
        const keep = sameThread && known.has(m.id);
        const startsOpen = index === messages.length - 1 || !m.isRead;
        if (keep ? previous!.value.has(m.id) : startsOpen) {
          open.add(m.id);
        }
      });
      return open;
    },
  });

  private readonly folderNames = computed(
    () => new Map(this.folders().map((f) => [f.id, f.name])),
  );

  /** Ziel des Links unter dem Mauszeiger, damit man es vor dem Klick sieht. */
  protected readonly hoveredLink = signal<string | null>(null);

  protected otherFolderName(message: MessageSummary): string | null {
    if (message.folderId === this.folderId()) {
      return null;
    }
    return this.folderNames().get(message.folderId) ?? null;
  }

  private readonly threadMessages = viewChildren(ThreadMessage);

  /** Druckt die neueste Mail oder sichert sie als PDF; `false`, solange keine zu sehen ist. */
  print(mode: PrintMode): boolean {
    const newest = this.threadMessages().at(-1);
    newest?.print(mode);
    return newest !== undefined;
  }

  protected toggle(id: string): void {
    this.expanded.update((open) => {
      const next = new Set(open);
      if (!next.delete(id)) {
        next.add(id);
      }
      return next;
    });
  }
}
