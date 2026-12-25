import { Component, computed, inject, input, output } from "@angular/core";

import { Clock } from "../../shared/clock";
import { Icon } from "../../shared/icons/icon";
import { texts } from "../../texts/texts";
import type { MessageSummary } from "../mail/mail-api";
import { receivedFull, receivedLabel } from "../mail/received-label";
import { describeBecause, describeEffects } from "./rule-text";
import type { RuleEntry } from "./rules-api";

/** Eine Mail im Verlauf der Regeln: was geschah, warum, und „Rückgängig“. */
@Component({
  selector: "app-rule-history-entry",
  imports: [Icon],
  template: `
    @let mail = entry().message;
    <div class="text">
      <button
        type="button"
        class="mail"
        [id]="'rule-entry-' + entry().id"
        [title]="t.openMail"
        (click)="opened.emit(mail)"
      >
        <b>{{ mail.fromName || mail.fromAddress || unknown }}</b>
        <span>{{ mail.subject || noSubject }}</span>
      </button>
      @for (step of steps(); track step.ruleId) {
        <p>
          {{ t.step(step.ruleName, step.effects) }}
          @if (step.because) {
            <span class="reason">{{ reason(step.because) }}</span>
          }
        </p>
      }
    </div>
    <div class="side">
      @if (dated()) {
        <time [attr.datetime]="entry().at" [title]="full(entry().at)">{{ when() }}</time>
      }
      @if (entry().undone) {
        <span class="state">{{ t.reverted }}</span>
      } @else if (entry().undoable) {
        <button
          type="button"
          class="quiet undo"
          [disabled]="undoing()"
          [attr.aria-describedby]="'rule-entry-' + entry().id"
          (click)="undone.emit()"
        >
          <dl-icon name="undo" [size]="16" />
          {{ undo }}
        </button>
      } @else {
        <span class="state" [title]="t.changedHint">
          {{ t.changed }}
        </span>
      }
    </div>
  `,
  styles: `
    :host {
      display: flex;
      align-items: flex-start;
      gap: 0.75rem;
      padding: 0.6rem 0;
    }
    .text {
      flex: 1;
      min-width: 0;
    }
    .mail {
      display: flex;
      gap: 0.6rem;
      max-width: 100%;
      padding: 0;
      border: none;
      border-radius: 4px;
      background: none;
      text-align: start;
    }
    .mail > * {
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
    }
    .mail b {
      flex: none;
      max-width: 11rem;
    }
    .mail:hover span {
      text-decoration: underline;
      text-underline-offset: 3px;
    }
    p {
      margin: 0.2rem 0 0;
      font-size: 0.92em;
      line-height: 1.45;
      overflow-wrap: anywhere;
    }
    .reason,
    time,
    .state {
      color: var(--muted);
    }
    .reason {
      display: block;
    }
    .side {
      display: flex;
      flex: none;
      flex-direction: column;
      align-items: flex-end;
      gap: 0.2rem;
      font-size: 0.92em;
    }
    .undo {
      display: inline-flex;
      align-items: center;
      gap: 0.35rem;
      margin-right: -0.5rem;
      padding: 0.3rem 0.5rem;
    }
  `,
})
export class RuleHistoryEntry {
  protected readonly t = texts.rules.history;
  protected readonly reason = texts.rules.reason;
  protected readonly unknown = texts.rules.unknownSender;
  protected readonly noSubject = texts.common.noSubject;
  protected readonly undo = texts.common.undo;

  private readonly clock = inject(Clock);

  readonly entry = input.required<RuleEntry>();
  readonly undoing = input(false);
  /** Mit Zeitpunkt; in einem Durchgang ist er für alle gleich. */
  readonly dated = input(true);

  readonly opened = output<MessageSummary>();
  readonly undone = output<void>();

  protected readonly steps = computed(() => {
    const { steps, toFolder } = this.entry();
    return steps.map((step) => ({
      ruleId: step.ruleId,
      ruleName: step.ruleName,
      effects: describeEffects(step, toFolder),
      because: describeBecause(step),
    }));
  });

  protected readonly when = computed(() => receivedLabel(this.entry().at, this.clock.now()));
  protected readonly full = receivedFull;
}
