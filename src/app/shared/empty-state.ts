import { Component, input } from "@angular/core";

import { Icon } from "./icons/icon";
import { IconName } from "./icons/icons";

/** Was ein leerer Bereich zeigt. */
export interface EmptyView {
  icon: IconName;
  title: string;
  /** Ein Satz dazu, was man tun kann oder was hier erscheinen wird. */
  hint?: string;
}

/**
 * Leerer Bereich: großes Symbol, kurzer Satz und auf Wunsch ein Hinweis
 * darunter. Knöpfe kommen als Inhalt dazu. Steht mittig in seinem Bereich;
 * das Symbol ist Schmuck und für Screenreader unsichtbar.
 */
@Component({
  selector: "dl-empty-state",
  imports: [Icon],
  template: `
    <dl-icon [name]="view().icon" [size]="40" />
    <p class="title">{{ view().title }}</p>
    @if (view().hint; as hint) {
      <p class="hint">{{ hint }}</p>
    }
    <ng-content />
  `,
  styles: `
    :host {
      display: flex;
      flex-direction: column;
      align-items: center;
      gap: 0.5rem;
      margin: auto;
      padding: 2rem 1.5rem;
      max-width: 26rem;
      color: var(--muted);
      text-align: center;
    }
    dl-icon {
      margin-bottom: 0.25rem;
      opacity: 0.8;
    }
    p {
      margin: 0;
    }
    .title {
      color: var(--text);
      font-weight: 600;
    }
    .hint {
      line-height: 1.45;
    }
  `,
})
export class EmptyState {
  readonly view = input.required<EmptyView>();
}
