import { Component, computed, inject, input } from "@angular/core";

import { texts } from "../../texts/texts";
import { MailLabelStore } from "./mail-label-store";

/** So viele Labels zeigt eine Zeile; der Rest steht im Hinweistext. */
const LIST_LIMIT = 2;

/**
 * Eigene Labels einer Mail als kleine Schilder in den Farben des Anbieters. Zu sehen ist
 * der letzte Teil des Namens, der ganze steht im Hinweis und für Screenreader.
 */
@Component({
  selector: "app-mail-labels",
  template: `
    @if (names(); as names) {
      <span class="visually-hidden">{{ spoken(names) }} </span>
      @for (one of shown(); track one.id) {
        <span
          class="label"
          aria-hidden="true"
          [style.background]="one.background"
          [style.color]="one.color"
          [title]="one.name"
          >{{ one.shortName }}</span
        >
      }
      @if (hidden(); as hidden) {
        <span class="more" aria-hidden="true" [title]="hidden.names">+{{ hidden.count }}</span>
      }
    }
  `,
  styles: `
    :host {
      display: contents;
    }
    .label {
      display: inline-block;
      overflow: hidden;
      max-width: 9rem;
      margin-inline-end: 0.3rem;
      padding: 0 0.45em;
      border-radius: 6px;
      /* Manche Farben von Gmail sind fast so hell wie das Blatt. */
      box-shadow: inset 0 0 0 1px color-mix(in srgb, currentColor 22%, transparent);
      font-size: 0.85rem;
      font-weight: 500;
      line-height: 1.35;
      text-overflow: ellipsis;
      vertical-align: bottom;
      white-space: nowrap;
    }
    .more {
      margin-inline-end: 0.3rem;
      color: var(--muted);
      font-size: 0.85rem;
    }
  `,
})
export class MailLabels {
  protected readonly spoken = texts.mail.list.labels;

  private readonly store = inject(MailLabelStore);

  readonly accountId = input.required<string>();
  /** IDs der Labels. */
  readonly labels = input.required<readonly string[]>();
  /** In Listen stehen nur die ersten, und keines, das dort ausgeblendet ist. */
  readonly inList = input(false);

  private readonly all = computed(() =>
    this.store
      .find(this.accountId(), this.labels())
      .filter((label) => label.inLists || !this.inList()),
  );

  protected readonly names = computed(() => joined(this.all()));
  protected readonly shown = computed(() =>
    this.inList() ? this.all().slice(0, LIST_LIMIT) : this.all(),
  );
  protected readonly hidden = computed(() => {
    const rest = this.all().slice(this.shown().length);
    return rest.length > 0 ? { count: rest.length, names: joined(rest) } : null;
  });
}

function joined(labels: readonly { name: string }[]): string {
  return labels.map((label) => label.name).join(", ");
}
