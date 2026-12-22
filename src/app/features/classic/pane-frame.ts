import {
  DOCUMENT,
  DestroyRef,
  Directive,
  ElementRef,
  Signal,
  afterRenderEffect,
  computed,
  inject,
  linkedSignal,
  signal,
  untracked,
} from "@angular/core";

import { focusLost } from "../../shared/focus-rescue";
import { layoutPanes } from "./pane-layout";
import { PaneStore } from "./pane-store";

/**
 * Rahmen um die Spalten eines klassischen Bereichs: misst den Platz und gibt
 * die Breiten an `panes.css` weiter. Bereiche binden ihn als `hostDirectives` ein.
 */
@Directive({
  host: {
    "[class.narrow]": "layout().narrow",
    "[class.side-hidden]": "store.sideHidden()",
    "[style.--side-width.px]": "layout().side",
    "[style.--list-width.px]": "layout().list",
  },
})
export class PaneFrame {
  protected readonly store = inject(PaneStore);
  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;

  private readonly total = signal<number | null>(null);

  readonly layout = computed(() =>
    layoutPanes({
      total: this.total(),
      sideHidden: this.store.sideHidden(),
      sideWidth: this.store.sideWidth(),
      listWidth: this.store.listWidth(),
    }),
  );

  readonly narrow = computed(() => this.layout().narrow);

  constructor() {
    // In Tests fehlt ResizeObserver; dann gilt die breite Ansicht.
    if (typeof ResizeObserver === "undefined") {
      return;
    }
    const observer = new ResizeObserver(() => this.total.set(this.host.clientWidth));
    observer.observe(this.host);
    inject(DestroyRef).onDestroy(() => observer.disconnect());
  }
}

export interface PaneSwitch {
  /** Im engen Fenster steht gerade der Lesebereich statt der Liste. */
  readonly detailShown: Signal<boolean>;
  showList(): void;
  showDetail(): void;
}

/**
 * Wechsel zwischen Liste und Lesebereich im engen Fenster. `content` nennt,
 * was im Lesebereich offen ist, oder `null`; etwas Neues zeigt sich von selbst.
 * Verschwindet dabei das Element mit dem Fokus, geht er in die sichtbare Spalte.
 * Im Konstruktor einer Komponente mit `PaneFrame` aufrufen.
 */
export function paneSwitch(options: {
  content: () => string | null;
  focusList: () => void;
  focusDetail: () => void;
}): PaneSwitch {
  const frame = inject(PaneFrame, { self: true });
  const document = inject(DOCUMENT);
  const listWanted = linkedSignal({ source: options.content, computation: () => false });
  const detailShown = computed(
    () => frame.narrow() && options.content() !== null && !listWanted(),
  );

  let before = false;
  afterRenderEffect(() => {
    const shown = detailShown();
    if (shown === before) {
      return;
    }
    before = shown;
    untracked(() => {
      if (!focusLost(document) && !hidden(document.activeElement)) {
        return;
      }
      if (shown) {
        options.focusDetail();
      } else if (frame.narrow()) {
        options.focusList();
      }
    });
  });

  return {
    detailShown,
    showList: () => listWanted.set(true),
    showDetail: () => listWanted.set(false),
  };
}

function hidden(element: Element | null): boolean {
  return element !== null && getComputedStyle(element).visibility === "hidden";
}
