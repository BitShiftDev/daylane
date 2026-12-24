import { Component, input } from "@angular/core";

import { Icon } from "./icons/icon";
import { IconName } from "./icons/icons";
import { Mascot, MascotPose } from "./mascot";

/** Was ein leerer Bereich zeigt. */
export interface EmptyView {
  icon: IconName;
  /** Dayli statt des Symbols; ist sie ausgeblendet, steht dort das Symbol. */
  pose?: MascotPose;
  title: string;
  /** Ein Satz dazu, was man tun kann oder was hier erscheinen wird. */
  hint?: string;
}

/**
 * Leerer Bereich: Dayli oder ein großes Symbol, kurzer Satz und auf Wunsch ein Hinweis
 * darunter. Knöpfe kommen als Inhalt dazu. Steht mittig in seinem Bereich;
 * das Bild ist Schmuck und für Screenreader unsichtbar.
 */
@Component({
  selector: "dl-empty-state",
  imports: [Icon, Mascot],
  template: `
    @if (view().pose; as pose) {
      <img [dlMascot]="pose" />
    }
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
    img,
    dl-icon {
      margin-bottom: 0.25rem;
    }
    :host-context(:root:not([data-mascot="hidden"])) img + dl-icon {
      display: none;
    }
    dl-icon {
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
