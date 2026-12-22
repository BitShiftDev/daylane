import { CdkVirtualScrollViewport } from "@angular/cdk/scrolling";

/**
 * Hilfen für Listen mit Virtual Scroll und fester Zeilenhöhe, deren Zeilen
 * fokussierbare Elemente mit `data-key` sind (Knöpfe oder Optionen): mit den Pfeiltasten durchgehen, ohne dass die
 * gewählte Zeile aus dem Bild fällt.
 */

/** Scrollt so wenig wie nötig, damit Zeile `index` ganz zu sehen ist. */
export function revealRow(
  viewport: CdkVirtualScrollViewport,
  index: number,
  rowHeight: number,
): void {
  if (index < 0) {
    return;
  }
  revealSpan(viewport, index * rowHeight, (index + 1) * rowHeight);
}

/** Wie `revealRow`, für den Streifen von `top` bis `bottom`. */
export function revealSpan(viewport: CdkVirtualScrollViewport, top: number, bottom: number): void {
  const size = viewport.getViewportSize();
  if (size === 0) {
    return;
  }
  const offset = viewport.measureScrollOffset();
  if (top < offset) {
    viewport.scrollToOffset(top);
  } else if (bottom > offset + size) {
    viewport.scrollToOffset(bottom - size);
  }
}

/**
 * Fokussiert die Zeile `key`. Virtual Scroll rendert neue Zeilen
 * erst nach dem Scrollen; bis dahin wird es ein paar Frames lang erneut
 * versucht.
 */
export function focusRow(host: HTMLElement, key: string, attempts = 5): void {
  const row = rowElements(host).find((r) => r.dataset["key"] === key);
  if (row) {
    row.focus({ preventScroll: true });
  } else if (attempts > 0) {
    requestAnimationFrame(() => focusRow(host, key, attempts - 1));
  }
}

/** `key` der Zeile, in der der Fokus steht; `null`, wenn er nicht in `host` liegt. */
export function focusedRowKey(host: HTMLElement, target: EventTarget | null): string | null {
  const element = target as HTMLElement | null;
  if (!element || typeof element.closest !== "function" || !host.contains(element)) {
    return null;
  }
  return element.closest<HTMLElement>("[data-key]")?.dataset["key"] ?? null;
}

function rowElements(host: HTMLElement): HTMLElement[] {
  return [...host.querySelectorAll<HTMLElement>("[data-key]")];
}
