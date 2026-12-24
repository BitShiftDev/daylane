import { Component, computed, inject, input, signal } from "@angular/core";

import { texts } from "../../texts/texts";
import { PaneFrame } from "./pane-frame";
import { Pane, PaneStore } from "./pane-store";

/** Schritt der Pfeiltasten in Pixeln. */
const KEY_STEP = 16;

/**
 * Griff rechts neben einer Spalte. Ziehen oder ←/→ ändert ihre Breite,
 * Pos1 und Ende gehen bis zur Grenze, ein Doppelklick stellt die Vorgabe her.
 */
@Component({
  selector: "app-pane-divider",
  template: "",
  host: {
    role: "separator",
    tabindex: "0",
    "aria-orientation": "vertical",
    "[attr.title]": "hint",
    "[class]": "pane()",
    "[class.dragging]": "start() !== null",
    "[attr.aria-label]": "label()",
    "[attr.aria-valuenow]": "width()",
    "[attr.aria-valuemin]": "range().min",
    "[attr.aria-valuemax]": "range().max",
    "(pointerdown)": "begin($event)",
    "(pointermove)": "move($event)",
    "(pointerup)": "end()",
    "(pointercancel)": "cancel()",
    "(dblclick)": "store.reset(pane())",
    "(keydown)": "step($event)",
  },
  styles: `
    :host {
      position: relative;
      z-index: 2;
      grid-row: 1 / -1;
      justify-self: end;
      width: var(--pane-gap);
      margin-right: calc(-1 * var(--pane-gap));
      cursor: col-resize;
      touch-action: none;
      outline: none;
    }
    :host(.side) {
      grid-column: 1;
    }
    :host(.list) {
      grid-column: 2;
    }
    :host::after {
      content: "";
      position: absolute;
      inset: calc(50% - 1.5rem) 2px;
      border-radius: 999px;
      background: var(--muted);
      opacity: 0;
      transition: opacity 120ms;
    }
    :host(:hover)::after {
      opacity: 0.6;
    }
    :host(:focus-visible)::after,
    :host(.dragging)::after {
      background: var(--accent);
      opacity: 1;
    }
    @media (prefers-reduced-motion: reduce) {
      :host::after {
        transition: none;
      }
    }
  `,
})
export class PaneDivider {
  protected readonly store = inject(PaneStore);
  private readonly frame = inject(PaneFrame);

  readonly pane = input.required<Pane>();
  /** Name für Screenreader, etwa „Breite der Mailliste“. */
  readonly label = input.required<string>();

  protected readonly hint = texts.workspace.resize;
  protected readonly width = computed(() => this.frame.layout()[this.pane()]);
  protected readonly range = computed(() => this.frame.layout().ranges[this.pane()]);

  /** Beginn des Ziehens: Zeigerposition und Breite. */
  protected readonly start = signal<{ x: number; width: number } | null>(null);

  protected begin(event: PointerEvent): void {
    if (event.button !== 0) {
      return;
    }
    // Der Zeiger bleibt so auch über dem iframe einer Mail beim Griff.
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    this.start.set({ x: event.clientX, width: this.width() });
  }

  protected move(event: PointerEvent): void {
    const start = this.start();
    if (start) {
      this.store.drag(this.pane(), this.clamp(start.width + event.clientX - start.x));
    }
  }

  protected end(): void {
    this.start.set(null);
    this.store.commitDrag();
  }

  protected cancel(): void {
    this.start.set(null);
    this.store.cancelDrag();
  }

  protected step(event: KeyboardEvent): void {
    const target = this.target(event.key);
    if (target === null || event.ctrlKey || event.altKey || event.metaKey) {
      return;
    }
    // Sonst blätterte dieselbe Taste im Kalender.
    event.preventDefault();
    this.store.save(this.pane(), this.clamp(target));
  }

  private target(key: string): number | null {
    switch (key) {
      case "ArrowLeft":
        return this.width() - KEY_STEP;
      case "ArrowRight":
        return this.width() + KEY_STEP;
      case "Home":
        return this.range().min;
      case "End":
        return this.range().max;
      default:
        return null;
    }
  }

  private clamp(width: number): number {
    const { min, max } = this.range();
    return Math.min(Math.max(width, min), max);
  }
}
