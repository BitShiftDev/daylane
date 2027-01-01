import { Component, computed, inject, input, output } from "@angular/core";

import { Icon } from "../../shared/icons/icon";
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
  imports: [Icon],
  template: `
    @if (asLinks()) {
      @for (one of shown(); track one.id) {
        <span
          class="label link"
          [style.background]="one.background"
          [style.color]="one.color"
          [title]="one.name"
        >
          <button
            type="button"
            class="open"
            [attr.aria-label]="t.open(one.name)"
            (click)="opened.emit(one.id)"
          >{{ one.shortName }}</button>
          @if (removable()) {
            @let remove = t.remove(one.name, inConversation());
            <button
              type="button"
              class="remove"
              [title]="remove"
              [attr.aria-label]="remove"
              (click)="removed.emit(one.id)"
            >
              <dl-icon name="close" [size]="12" />
            </button>
          }
        </span>
      }
    } @else if (names(); as names) {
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
    .link {
      display: inline-flex;
      max-width: 12rem;
      padding: 0;
    }
    .link button {
      min-height: 1.5rem;
      border: none;
      border-radius: 6px;
      background: none;
      color: inherit;
      font: inherit;
    }
    /* Innen, sonst schneidet das Schild ihn ab. */
    .link button:focus-visible {
      outline-color: currentColor;
      outline-offset: -2px;
    }
    .link button:hover {
      box-shadow: inset 0 0 0 2px color-mix(in srgb, currentColor 55%, transparent);
    }
    .open {
      overflow: hidden;
      min-width: 0;
      padding: 0 0.45em;
      text-overflow: ellipsis;
      white-space: nowrap;
    }
    .remove {
      display: grid;
      flex: none;
      place-items: center;
      width: 1.5rem;
      padding: 0;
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
  protected readonly t = texts.mail.labels;

  private readonly store = inject(MailLabelStore);

  readonly accountId = input.required<string>();
  /** IDs der Labels. */
  readonly labels = input.required<readonly string[]>();
  /** In Listen stehen nur die ersten, und keines, das dort ausgeblendet ist. */
  readonly inList = input(false);
  /** Ein Klick auf ein Schild meldet `opened` mit seiner ID; in Listen gehört er der Zeile. */
  readonly asLinks = input(false);
  readonly opened = output<string>();
  /** Neben jedem Link steht ein Knopf, der `removed` mit der ID meldet. */
  readonly removable = input(false);
  /** Entfernen gilt der ganzen Konversation; der Knopf sagt das. */
  readonly inConversation = input(false);
  readonly removed = output<string>();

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
