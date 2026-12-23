import { Component, computed, inject } from "@angular/core";

import { SessionStore } from "../account/session-store";

/** Hinweis in einem geteilten Postfach, solange Daylane dort keine Regeln anwendet, mit dem Schalter dafür. */
@Component({
  selector: "app-rules-paused",
  template: `
    @if (paused()) {
      <div class="note" role="group" aria-label="Regeln ruhen">
        <p>
          In diesem geteilten Postfach ruhen die Regeln, denn alle sehen, was sie ändern.
          Eingeschaltet gelten sie für Mails, die ab dann ankommen.
        </p>
        <button type="button" (click)="turnOn()">Regeln anwenden</button>
      </div>
    }
  `,
  styles: `
    .note {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      gap: 0.5rem 0.75rem;
      padding: 0.75rem 1rem;
      border-radius: 11px;
      background: var(--selected-bg);
      color: var(--selected-fg);
    }
    p {
      flex: 1 1 16rem;
      margin: 0;
      line-height: 1.45;
    }
    :host-context([data-layout="lane"]) button {
      min-height: 2.75rem;
      border-radius: 10px;
      font-weight: 600;
    }
  `,
})
export class RulesPaused {
  private readonly session = inject(SessionStore);

  protected readonly paused = computed(() => this.session.account()?.mailbox?.rules === false);

  protected async turnOn(): Promise<void> {
    await this.session.setMailboxOptions(this.session.requireAccountId(), { rules: true });
  }
}
