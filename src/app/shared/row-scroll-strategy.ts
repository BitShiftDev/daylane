import { CdkVirtualScrollViewport, VirtualScrollStrategy } from "@angular/cdk/scrolling";
import { Service } from "@angular/core";
import { Subject, distinctUntilChanged } from "rxjs";

/** So weit über den sichtbaren Ausschnitt hinaus bleiben Zeilen mindestens bzw. höchstens gerendert. */
const MIN_BUFFER_PX = 600;
const MAX_BUFFER_PX = 1200;

/**
 * Virtual Scroll für Zeilen verschiedener, aber vorab bekannter Höhe, etwa
 * eine Liste mit Zwischenüberschriften. Die Komponente stellt die Strategie als
 * `VIRTUAL_SCROLL_STRATEGY` bereit und nennt ihr über `setHeights` die Höhen.
 */
@Service({ autoProvided: false })
export class RowScrollStrategy implements VirtualScrollStrategy {
  private readonly indexChange = new Subject<number>();
  readonly scrolledIndexChange = this.indexChange.pipe(distinctUntilChanged());

  private viewport: CdkVirtualScrollViewport | null = null;
  /** Oberkante jeder Zeile; am Ende steht die Gesamthöhe. */
  private tops: number[] = [0];

  setHeights(heights: readonly number[]): void {
    const tops = [0];
    for (const height of heights) {
      tops.push(tops[tops.length - 1] + height);
    }
    this.tops = tops;
    this.update();
  }

  /** Oberkante der Zeile `index`. */
  topOf(index: number): number {
    return this.tops[Math.min(Math.max(index, 0), this.tops.length - 1)];
  }

  attach(viewport: CdkVirtualScrollViewport): void {
    this.viewport = viewport;
    this.update();
  }

  detach(): void {
    this.viewport = null;
  }

  onContentScrolled(): void {
    this.update();
  }

  onDataLengthChanged(): void {
    this.update();
  }

  onContentRendered(): void {}

  onRenderedOffsetChanged(): void {}

  scrollToIndex(index: number, behavior: ScrollBehavior): void {
    this.viewport?.scrollToOffset(this.topOf(index), behavior);
  }

  private update(): void {
    const viewport = this.viewport;
    if (!viewport) {
      return;
    }
    const count = this.tops.length - 1;
    const total = this.tops[count];
    const size = viewport.getViewportSize();
    // Wird die Liste kürzer, steht der Rollstand kurz noch hinter ihrem Ende.
    const from = Math.min(viewport.measureScrollOffset(), Math.max(0, total - size));
    const to = from + size;

    let range = viewport.getRenderedRange();
    const covered =
      range.end <= count &&
      this.tops[range.start] <= Math.max(0, from - MIN_BUFFER_PX) &&
      this.tops[range.end] >= Math.min(total, to + MIN_BUFFER_PX);
    if (!covered) {
      range = {
        start: this.indexAt(from - MAX_BUFFER_PX),
        end: Math.min(count, this.indexAt(to + MAX_BUFFER_PX) + 1),
      };
    }
    viewport.setTotalContentSize(total);
    viewport.setRenderedRange(range);
    viewport.setRenderedContentOffset(this.tops[range.start]);
    this.indexChange.next(this.indexAt(from));
  }

  /** Zeile, in der `offset` liegt. */
  private indexAt(offset: number): number {
    let low = 0;
    let high = Math.max(0, this.tops.length - 2);
    while (low < high) {
      const middle = Math.ceil((low + high) / 2);
      if (this.tops[middle] <= offset) {
        low = middle;
      } else {
        high = middle - 1;
      }
    }
    return low;
  }
}
