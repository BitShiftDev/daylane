import { Component, DOCUMENT, DestroyRef, ElementRef, inject, signal, viewChild } from "@angular/core";
import { getCurrentWindow } from "@tauri-apps/api/window";

import { Icon } from "../../shared/icons/icon";
import { texts } from "../../texts/texts";

/** So weit muss der Zeiger gehen, bis aus einem Klick ein Ziehen wird, in Pixeln. */
const DRAG_START = 4;

/**
 * Titelleiste in Farbe und Schrift der App, statt der des Desktops
 * (`decorations` in `tauri.conf.json`). `data-tauri-drag-region` von
 * Tauri taugt dafür nicht: Es zieht schon beim ersten Klick, und unter X11 kommt
 * der zweite eines Doppelklicks dann nie an. Die Knöpfe sind wie dort nicht mit
 * Tab zu erreichen und nehmen den Fokus nicht aus einem Textfeld; für die
 * Tastatur gibt es die Kürzel des Desktops.
 */
@Component({
  selector: "app-title-bar",
  imports: [Icon],
  template: `
    <div #bar class="bar">
      <span class="title" aria-hidden="true">Daylane</span>
      <div class="buttons" (mousedown)="$event.preventDefault()">
        <button type="button" tabindex="-1" [title]="t.minimize" (click)="window.minimize()">
          <dl-icon name="window-minimize" [size]="16" [label]="t.minimize" />
        </button>
        <button type="button" tabindex="-1" [title]="maximizeLabel()" (click)="window.toggleMaximize()">
          <dl-icon
            [name]="maximized() ? 'window-restore' : 'window-maximize'"
            [size]="16"
            [label]="maximizeLabel()"
          />
        </button>
        <button type="button" tabindex="-1" class="close" [title]="t.close" (click)="window.close()">
          <dl-icon name="close" [size]="16" [label]="t.close" />
        </button>
      </div>
    </div>
    @if (!maximized()) {
      <div class="frame"></div>
    }
  `,
  styleUrl: "./title-bar.css",
})
export class TitleBar {
  protected readonly t = texts.workspace.window;
  protected readonly window = getCurrentWindow();
  private readonly bar = viewChild.required<ElementRef<HTMLElement>>("bar");
  protected readonly maximized = signal(false);
  /** Wo die Maustaste auf der Leiste gedrückt wurde, bis daraus ein Ziehen wird. */
  private pressed: MouseEvent | null = null;

  constructor() {
    const root = inject(DOCUMENT).documentElement;
    const stop = new AbortController();
    const { signal } = stop;
    // Popups rechnen mit dieser Höhe, siehe `--title-bar` in `styles.css`.
    root.dataset["titleBar"] = "";
    for (const type of ["mousedown", "click", "dblclick"] as const) {
      root.addEventListener(type, (event) => this.onMouse(event), { capture: true, signal });
    }
    root.addEventListener("mousemove", (event) => this.onMove(event), { capture: true, signal });

    void this.readMaximized();
    const resized = this.window.onResized(() => this.readMaximized());
    inject(DestroyRef).onDestroy(() => {
      stop.abort();
      delete root.dataset["titleBar"];
      void resized.then((unlisten) => unlisten()).catch(() => undefined);
    });
  }

  protected maximizeLabel(): string {
    return this.maximized() ? this.t.restore : this.t.maximize;
  }

  private async readMaximized(): Promise<void> {
    this.maximized.set(await this.window.isMaximized());
  }

  private onMouse(event: MouseEvent): void {
    this.pressed = null;
    const target = event.target as Element;
    const bar = this.bar().nativeElement;
    const behind = isBehindDialog(bar, event);
    if (event.button !== 0 || !(behind || bar.contains(target))) {
      return;
    }
    const button = behind
      ? [...bar.querySelectorAll("button")].find((b) => hits(b, event))
      : target.closest("button");
    if (behind) {
      // Sonst schlösse der Klick manche Dialoge.
      event.preventDefault();
      event.stopPropagation();
      if (event.type === "click") {
        button?.click();
      }
    }
    if (button) {
      return;
    }
    if (event.type === "mousedown") {
      event.preventDefault();
      this.pressed = event;
    } else if (event.type === "dblclick") {
      void this.window.toggleMaximize();
    }
  }

  private onMove(event: MouseEvent): void {
    if (!this.pressed) {
      return;
    }
    const { clientX, clientY } = this.pressed;
    if (!(event.buttons & 1)) {
      this.pressed = null;
    } else if (Math.hypot(event.clientX - clientX, event.clientY - clientY) >= DRAG_START) {
      this.pressed = null;
      void this.window.startDragging();
    }
  }
}

/**
 * Ein offener Dialog sperrt die Seite dahinter, auch die Titelleiste; Klicks darauf
 * landen beim Dialog. Das Fenster soll sich trotzdem bewegen und schließen lassen.
 */
function isBehindDialog(bar: Element, event: MouseEvent): boolean {
  const target = event.target as Element;
  return target.localName === "dialog" && hits(bar, event) && !hits(target, event);
}

function hits(element: Element, { clientX: x, clientY: y }: MouseEvent): boolean {
  const { left, right, top, bottom } = element.getBoundingClientRect();
  return x >= left && x < right && y >= top && y < bottom;
}
