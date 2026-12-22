import {
  Component,
  ElementRef,
  Injector,
  afterNextRender,
  computed,
  inject,
  input,
  linkedSignal,
  resource,
  signal,
  viewChild,
} from "@angular/core";

import { Clock } from "../../shared/clock";
import { Icon } from "../../shared/icons/icon";
import type { MessageSummary } from "../mail/mail-api";
import { MailActionsStore } from "../mail/mail-actions-store";
import { receivedFull, receivedLabel } from "../mail/received-label";
import { describeBecause } from "./rule-text";
import { RuleEntry, RuleStep, RulesApi } from "./rules-api";

/**
 * „Warum ist die Mail hier?“ in der offenen Mail: welche Regel sie verschoben,
 * markiert oder gekennzeichnet hat und weshalb. Leer, wenn es keine war oder
 * seitdem jemand etwas geändert hat.
 */
@Component({
  selector: "app-rule-note",
  imports: [Icon],
  template: `
    @if (entry(); as entry) {
      <div class="note" role="group" aria-label="Von einer Regel sortiert">
        <dl-icon [name]="entry.toFolder ? 'folder-move' : 'tag'" [size]="16" />
        <div class="text">
          @for (step of entry.steps; track step.ruleId; let first = $first) {
            <p>
              Regel „{{ step.ruleName }}“ hat {{ first ? "diese Mail" : "sie" }}
              {{ effects(step, entry) }}@if (first) {<time
                  [attr.datetime]="entry.at"
                  [title]="full(entry.at)"
                >{{ " (" + when(entry.at) + ")" }}</time>}.
              @if (because(step); as reason) {
                <span class="reason">Grund: {{ reason }}</span>
              }
            </p>
          }
        </div>
        <button type="button" class="quiet" [disabled]="undoing()" (click)="undo(entry)">
          <dl-icon name="undo" [size]="16" />
          Rückgängig
        </button>
      </div>
    } @else if (reverted(); as text) {
      <div #done class="note" tabindex="-1">
        <dl-icon name="undo" [size]="16" />
        <p class="text">{{ text }}</p>
      </div>
    }
  `,
  styles: `
    :host {
      display: block;
    }
    .note {
      display: flex;
      align-items: flex-start;
      gap: 0.5rem;
      margin: 0.6rem 0.9rem;
      padding: 0.35rem 0.35rem 0.35rem 0.7rem;
      border-radius: 8px;
      background: var(--surface);
      font-size: 0.9em;
    }
    .note:focus-visible {
      outline: 2px solid var(--accent);
      outline-offset: 2px;
    }
    .note > dl-icon {
      flex: none;
      margin-top: 0.4rem;
    }
    .text {
      flex: 1;
      min-width: 0;
      padding: 0.3rem 0;
      overflow-wrap: anywhere;
    }
    p {
      margin: 0;
      line-height: 1.45;
    }
    p + p {
      margin-top: 0.3rem;
    }
    .reason {
      display: block;
      color: var(--muted);
    }
    button {
      display: inline-flex;
      flex: none;
      align-items: center;
      gap: 0.35rem;
      padding: 0.3rem 0.5rem;
    }
  `,
})
export class RuleNote {
  private readonly api = inject(RulesApi);
  private readonly clock = inject(Clock);
  private readonly injector = inject(Injector);

  readonly message = input.required<MessageSummary>();

  /** Jeder neue Stand der Mail fragt neu: Von Hand verändert, liegt es nicht mehr an der Regel. */
  private readonly stored = resource({
    params: () => ({ message: this.message() }),
    loader: ({ params }) => this.api.messageEntry(params.message.id),
  });

  /** Bleibt beim Neuladen derselben Mail stehen, statt kurz zu verschwinden. */
  protected readonly entry = linkedSignal<
    { id: string; entry: RuleEntry | null | undefined },
    RuleEntry | null
  >({
    source: () => ({
      id: this.message().id,
      entry: this.stored.hasValue() ? this.stored.value() : this.stored.error() ? null : undefined,
    }),
    computation: ({ id, entry }, previous) =>
      entry === undefined ? (previous?.source.id === id ? previous.value : null) : entry,
  });

  protected readonly undoing = signal(false);
  /** Was „Rückgängig“ bewirkt hat; die Mail bleibt offen, auch wenn sie nun woanders liegt. */
  protected readonly reverted = linkedSignal<string, string | null>({
    source: () => this.message().id,
    computation: () => null,
  });
  private readonly done = viewChild<ElementRef<HTMLElement>>("done");

  protected readonly because = describeBecause;
  protected readonly full = receivedFull;
  private readonly now = computed(() => this.clock.now());

  protected when(iso: string): string {
    return receivedLabel(iso, this.now());
  }

  protected effects(step: RuleStep, entry: RuleEntry): string {
    const parts = step.effects.map((effect) => {
      switch (effect) {
        case "move":
          return entry.fromFolder ? `aus „${entry.fromFolder}“ hierher verschoben` : "hierher verschoben";
        case "read":
          return "als gelesen markiert";
        case "flag":
          return "gekennzeichnet";
      }
    });
    return parts.length > 1 ? `${parts.slice(0, -1).join(", ")} und ${parts.at(-1)}` : parts[0];
  }

  protected async undo(entry: RuleEntry): Promise<void> {
    this.undoing.set(true);
    // Erst hier: Der Verlauf einer Mail braucht die Aktionen sonst nicht.
    const actions = this.injector.get(MailActionsStore);
    if (await actions.change(() => this.api.undoEntry(entry.id))) {
      this.entry.set(null);
      this.reverted.set(
        entry.toFolder && entry.fromFolder
          ? `Zurückgesetzt. Die Mail liegt wieder in „${entry.fromFolder}“.`
          : "Zurückgesetzt. Die Mail ist wieder wie vor der Regel.",
      );
      // Der Knopf ist mit dem Fokus verschwunden.
      afterNextRender(() => this.done()?.nativeElement.focus(), { injector: this.injector });
    }
    this.undoing.set(false);
  }
}
