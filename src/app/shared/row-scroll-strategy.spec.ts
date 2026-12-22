import { CdkVirtualScrollViewport } from "@angular/cdk/scrolling";

import { RowScrollStrategy } from "./row-scroll-strategy";

/** Nur, was die Strategie vom Viewport braucht. */
function fakeViewport(size: number) {
  return {
    scroll: 0,
    range: { start: 0, end: 0 },
    offset: 0,
    total: 0,
    getViewportSize: () => size,
    measureScrollOffset(): number {
      return this.scroll;
    },
    getRenderedRange() {
      return this.range;
    },
    setRenderedRange(range: { start: number; end: number }) {
      this.range = range;
    },
    setRenderedContentOffset(offset: number) {
      this.offset = offset;
    },
    setTotalContentSize(total: number) {
      this.total = total;
    },
  };
}

describe("RowScrollStrategy", () => {
  /** Alle zehn Zeilen eine Überschrift. */
  const heights = Array.from({ length: 1000 }, (_, i) => (i % 10 === 0 ? 34 : 76));

  function attached(size = 500) {
    const viewport = fakeViewport(size);
    const strategy = new RowScrollStrategy();
    strategy.setHeights(heights);
    strategy.attach(viewport as unknown as CdkVirtualScrollViewport);
    return { viewport, strategy };
  }

  it("rechnet Oberkanten und Gesamthöhe aus den Höhen", () => {
    const { viewport, strategy } = attached();
    expect(viewport.total).toBe(100 * 34 + 900 * 76);
    expect([0, 1, 2, 11].map((i) => strategy.topOf(i))).toEqual([0, 34, 110, 752]);
  });

  it("rendert überall den sichtbaren Ausschnitt samt Rand, aber nicht die ganze Liste", () => {
    const { viewport, strategy } = attached();
    for (const scroll of [0, 777, 30_000, 30_400, viewport.total - 500, 12]) {
      viewport.scroll = scroll;
      strategy.onContentScrolled();
      const { start, end } = viewport.range;
      expect(viewport.offset).toBe(strategy.topOf(start));
      expect(strategy.topOf(start)).toBeLessThanOrEqual(Math.max(0, scroll - 600));
      expect(strategy.topOf(end)).toBeGreaterThanOrEqual(Math.min(viewport.total, scroll + 1100));
      expect(end - start).toBeLessThan(60);
    }
  });

  it("lässt den gerenderten Bereich bei kleinen Wegen stehen", () => {
    const { viewport, strategy } = attached();
    const before = viewport.range;
    viewport.scroll = 200;
    strategy.onContentScrolled();
    expect(viewport.range).toBe(before);
  });

  it("bleibt in der Liste, wenn sie kürzer wird oder leer ist", () => {
    const { viewport, strategy } = attached();
    viewport.scroll = 60_000;
    strategy.onContentScrolled();

    strategy.setHeights([34, 76, 76]);
    expect(viewport.range).toEqual({ start: 0, end: 3 });
    expect(viewport.offset).toBe(0);

    strategy.setHeights([]);
    expect(viewport.range).toEqual({ start: 0, end: 0 });
  });
});
