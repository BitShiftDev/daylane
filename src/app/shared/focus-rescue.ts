import { DOCUMENT, afterRenderEffect, inject, untracked } from "@angular/core";

/**
 * Fängt verlorenen Fokus wieder ein. Verschwindet das Element mit dem Fokus,
 * etwa die Werkzeugleiste nach „Archivieren“ oder ein geschlossenes Formular,
 * fällt der Fokus auf `<body>`; Tastatur und Screenreader verlieren dann ihren
 * Platz. Nach jeder Änderung von `trigger` prüft dies nach dem Rendern, ob das
 * passiert ist, und ruft dann `restore` auf.
 *
 * Beim ersten Rendern nur, wenn `opened` das bejaht, etwa weil jemand gerade
 * eine Mail aus einem anderen Bereich geöffnet hat. Beim Start liegt der Fokus
 * zu Recht auf `<body>`.
 * Im Injektionskontext aufrufen, etwa im Konstruktor einer Komponente.
 */
export function rescueFocus(
  trigger: () => unknown,
  restore: () => void,
  opened: () => boolean = () => false,
): void {
  const document = inject(DOCUMENT);
  let first = true;
  afterRenderEffect(() => {
    trigger();
    if (first) {
      first = false;
      if (!untracked(opened)) {
        return;
      }
    }
    untracked(() => {
      if (focusLost(document)) {
        restore();
      }
    });
  });
}

/** Der Fokus liegt auf keinem Element mehr. */
export function focusLost(document: Document): boolean {
  const active = document.activeElement;
  return active === null || active === document.body;
}
