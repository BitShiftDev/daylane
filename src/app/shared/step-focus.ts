import {
  DOCUMENT,
  DestroyRef,
  Directive,
  ElementRef,
  EnvironmentInjector,
  afterNextRender,
  inject,
} from "@angular/core";

import { focusLost } from "./focus-rescue";

const FOCUSABLE = "button:not(:disabled), input:not(:disabled), textarea, select";

/**
 * Für Rückfragen und Zwischenschritte, die unter einem Knopf aufgehen
 * („Löschen?“, „Nur diesen Termin oder die Serie?“). Beim Öffnen springt der
 * Fokus auf das erste Bedienelement des Schritts, oder auf das mit
 * `dlStepFocus`, damit Tastatur und Screenreader die Frage erreichen. Schließt
 * sich der Schritt und ist der Fokus damit verloren, kehrt er zu dem Element
 * zurück, das ihn vorher hatte, meist dem auslösenden Knopf.
 */
@Directive({ selector: "[dlStep]" })
export class StepFocus {
  constructor() {
    const host = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;
    const document = inject(DOCUMENT);
    // Der eigene Injektor ist beim Zerstören schon weg.
    const injector = inject(EnvironmentInjector);
    const before = document.activeElement;

    afterNextRender(() =>
      (host.querySelector<HTMLElement>("[dlStepFocus]") ?? host.querySelector<HTMLElement>(FOCUSABLE))?.focus(),
    );

    inject(DestroyRef).onDestroy(() => {
      // Erst nach dem Rendern: Ein gesperrter Auslöser ist dann wieder frei.
      afterNextRender(
        () => {
          if (
            focusLost(document) &&
            before instanceof HTMLElement &&
            before !== document.body &&
            before.isConnected
          ) {
            before.focus();
          }
        },
        { injector },
      );
    });
  }
}
