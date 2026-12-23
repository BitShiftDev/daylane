import { Component, DOCUMENT, computed, inject, signal } from "@angular/core";

import { Clock } from "../../shared/clock";
import { describeError } from "../../shared/command-error";
import { rescueFocus } from "../../shared/focus-rescue";
import { Icon } from "../../shared/icons/icon";
import { SessionStore } from "../account/session-store";
import { WorkspaceStore } from "../workspace/workspace-store";
import { describeReply } from "./auto-reply-form";
import { AutoReplyStore } from "./auto-reply-store";

/** Worauf der Fokus nach dem Ausschalten liegt: die offene Mail der Zeitspur oder die Überschrift der Liste. */
const PLACE = "main :is(app-lane-reader, h2[tabindex='-1'])";

/**
 * Über den Mails, solange die Abwesenheitsnotiz an ist, damit niemand
 * vergisst, sie auszuschalten. Für ein geteiltes Postfach gilt sie nicht.
 */
@Component({
  selector: "app-auto-reply-note",
  imports: [Icon],
  template: `
    @if (store.active() && !session.account()?.mailbox) {
      <div class="note" role="group" aria-label="Abwesenheitsnotiz">
        <dl-icon name="reply" [size]="18" />
        <div class="text">
          <p>{{ text() }}</p>
          @if (failed() && store.error(); as error) {
            <p class="problem" role="alert">{{ describeError(error) }}</p>
          }
        </div>
        <div class="buttons">
          <button type="button" [disabled]="store.busy() === 'saving'" (click)="turnOff()">
            Ausschalten
          </button>
          <button type="button" class="quiet" (click)="workspace.openSettings('settings-absence')">
            Ändern …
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
  protected readonly store = inject(AutoReplyStore);
  protected readonly workspace = inject(WorkspaceStore);
  protected readonly session = inject(SessionStore);
  private readonly clock = inject(Clock);
  private readonly document = inject(DOCUMENT);
  protected readonly describeError = describeError;

  protected readonly text = computed(() => {
    const reply = this.store.reply();
    return reply ? describeReply(reply, this.clock.now()) : "";
  });

  /** Das Ausschalten schlug fehl. Dass das Nachfragen im Hintergrund scheitert, gehört nicht hierher. */
  protected readonly failed = signal(false);

  constructor() {
    let used = false;
    rescueFocus(
      () => {
        used = this.store.busy() === "saving" || used;
        return this.store.active();
      },
      () => {
        if (used && !this.store.active()) {
          used = false;
          this.document.querySelector<HTMLElement>(PLACE)?.focus();
        }
      },
    );
  }

  protected async turnOff(): Promise<void> {
    this.failed.set(false);
    this.failed.set(!(await this.store.turnOff()));
  }
}
