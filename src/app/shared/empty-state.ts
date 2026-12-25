import { Component, computed, inject, input } from "@angular/core";

import { Icon } from "./icons/icon";
import { IconName } from "./icons/icons";
import { Mascot, MascotPose, MascotSwitch, MascotVariant } from "./mascot";

/** Was ein leerer Bereich zeigt. */
export interface EmptyView {
  icon: IconName;
  /** Zeigt Dayli in dieser Pose statt des Symbols, wenn sie eingeschaltet ist; je Ansicht nur an einer Stelle. */
  pose?: MascotPose;
  /** Fassung von Dayli, ohne Angabe die kleine. */
  variant?: MascotVariant;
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
  host: { "[class.large]": "pose() && view().variant === 'large'" },
  template: `
    @if (pose(); as pose) {
      <img [dlMascot]="pose" [variant]="view().variant ?? 'small'" />
    } @else {
      <dl-icon [name]="view().icon" [size]="40" />
    }
    <div>
      <p class="title">{{ view().title }}</p>
      @if (view().hint; as hint) {
        <p class="hint">{{ hint }}</p>
      }
      <ng-content />
    </div>
  `,
  styles: `
    :host,
    div {
      display: flex;
      flex-direction: column;
      align-items: center;
      gap: 0.5rem;
    }
    :host {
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
    img {
      margin-bottom: 0.25rem;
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
    /* In niedrigen Fenstern stünde der Text unter der großen Dayli zu tief; er kommt daneben. */
    @media (max-height: 720px) {
      :host(.large) {
        flex-direction: row;
        gap: 1.25rem;
        max-width: 34rem;
        text-align: left;
      }
      :host(.large) div {
        align-items: flex-start;
      }
    }
  `,
})
export class EmptyState {
  private readonly mascot = inject(MascotSwitch);

  readonly view = input.required<EmptyView>();
  protected readonly pose = computed(() => (this.mascot.shown() ? this.view().pose : undefined));
}
