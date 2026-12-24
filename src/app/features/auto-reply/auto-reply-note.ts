import { Component, DOCUMENT, computed, inject, signal } from "@angular/core";

import { Clock } from "../../shared/clock";
import { describeError } from "../../shared/command-error";
import { rescueFocus } from "../../shared/focus-rescue";
import { Icon } from "../../shared/icons/icon";
import { texts } from "../../texts/texts";
import { SessionStore } from "../account/session-store";
import { WorkspaceStore } from "../workspace/workspace-store";
import { describeReply } from "./auto-reply-form";
import { AutoReplyStore } from "./auto-reply-store";

/** Worauf der Fokus nach dem Ausschalten liegt: die offene Mail der Zeitspur oder die Überschrift der Liste. */
const PLACE = "main :is(app-lane-reader, h2[tabindex='-1'])";

/**
 * Über den Mails, solange die Abwesenheitsnotiz an ist, damit niemand
 * vergisst, sie auszuschalten. Für ein geteiltes Postfach gilt sie nicht;
 * unter „Alle Konten“ steht sie für jedes Konto da, das eine hat.
 */
@Component({
  selector: "app-auto-reply-note",
  imports: [Icon],
  template: `
    @for (note of notes(); track note.accountId) {
      <div class="note" role="group" [attr.aria-label]="t.title">
        <dl-icon name="reply" [size]="18" />
        <div class="text">
          @if (note.account) {
            <p class="account">{{ note.account }}</p>
          }
          <p>{{ note.text }}</p>
          @if (failedIn() === note.accountId && store.errorOf(note.accountId); as error) {
            <p class="problem" role="alert">{{ describeError(error) }}</p>
          }
        </div>
        <div class="buttons">
          <button type="button" [disabled]="store.savingIn(note.accountId)" (click)="turnOff(note.accountId)">
            {{ t.turnOff }}
          </button>
          <button type="button" class="quiet" (click)="change(note.accountId)">
            {{ t.change }}
          </button>
        </div>
      </div>
    }
  `,
  styles: `
    :host {
      display: block;
      container-type: inline-size;
    }
    .note {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      gap: 0.5rem 0.75rem;
      margin: 0.5rem;
      padding: 0.6rem 0.75rem;
      border: 1px solid var(--line);
      border-radius: 10px;
      background: var(--bg);
    }
    .text {
      flex: 1 1 14rem;
    }
    p {
      margin: 0;
      line-height: 1.45;
    }
    .account {
      color: var(--muted);
      font-size: 0.92em;
      overflow-wrap: anywhere;
    }
    .problem {
      color: var(--error-fg);
    }
    .buttons {
      display: flex;
      flex-wrap: wrap;
      gap: 0.4rem;
    }
    :host-context([data-layout="lane"]) button {
      min-height: 2.75rem;
      border-radius: 10px;
      font-weight: 600;
    }
  `,
})
export class AutoReplyNote {
  protected readonly t = texts.autoReply;

  protected readonly store = inject(AutoReplyStore);
  protected readonly workspace = inject(WorkspaceStore);
  protected readonly session = inject(SessionStore);
  private readonly clock = inject(Clock);
  private readonly document = inject(DOCUMENT);
  protected readonly describeError = describeError;

  protected readonly notes = computed(() =>
    !this.session.joint() && this.session.account()?.mailbox
      ? []
      : this.store.activeIn().map((accountId) => ({
          accountId,
          account: this.session.shownName(accountId),
          text: describeReply(this.store.replyOf(accountId)!, this.clock.now()),
        })),
  );

  /** Konto, bei dem das Ausschalten fehlschlug. Dass das Nachfragen im Hintergrund scheitert, gehört nicht hierher. */
  protected readonly failedIn = signal<string | null>(null);

  constructor() {
    let used = false;
    rescueFocus(
      () => {
        used = this.store.activeIn().some((id) => this.store.savingIn(id)) || used;
        return this.store.activeIn();
      },
      () => {
        if (used && !this.store.activeIn().some((id) => this.store.savingIn(id))) {
          used = false;
          this.document.querySelector<HTMLElement>(PLACE)?.focus();
        }
      },
    );
  }

  protected async turnOff(accountId: string): Promise<void> {
    this.failedIn.set(null);
    if (!(await this.store.turnOff(accountId))) {
      this.failedIn.set(accountId);
    }
  }

  /** Die Einstellungen zeigen immer nur ein Konto. */
  protected change(accountId: string): void {
    if (this.session.joint()) {
      this.session.show(accountId);
    }
    this.workspace.openSettings("settings-absence");
  }
}
