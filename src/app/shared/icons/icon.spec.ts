import { render, screen } from "@testing-library/angular";

import { Icon } from "./icon";
import { ICONS, ICON_NAMES, Shape } from "./icons";

const ALLOWED = ["path", "line", "circle", "rect", "polyline"];

describe("Icon", () => {
  it("zeichnet jede Form aus dem Register als eigenes SVG-Element", async () => {
    const { container } = await render(Icon, { inputs: { name: "calendar" } });

    const svg = container.querySelector("svg")!;
    expect(svg.getAttribute("viewBox")).toBe("0 0 24 24");
    expect(svg.getAttribute("stroke-width")).toBe("2");
    expect([...svg.children].map((c) => c.localName)).toEqual(
      ICONS.calendar.map((s) => s.el),
    );
    expect([...svg.children].every((c) => c.namespaceURI === svg.namespaceURI)).toBe(
      true,
    );
    const rect = svg.querySelector("rect")!;
    expect(
      ["x", "y", "width", "height", "rx"].map((a) => rect.getAttribute(a)),
    ).toEqual(["3", "5", "18", "16", "2"]);
  });

  it("überträgt Pfade, Punkte und Kreise", async () => {
    const { container } = await render(Icon, { inputs: { name: "search" } });

    const circle = container.querySelector("circle")!;
    expect(circle.getAttribute("r")).toBe("6.5");
    expect(container.querySelector("line")?.getAttribute("x2")).toBe("20.5");
  });

  it("ist ohne Beschriftung für Screenreader unsichtbar", async () => {
    const { container } = await render(Icon, { inputs: { name: "mail" } });

    const host = container as HTMLElement;
    expect(host.getAttribute("aria-hidden")).toBe("true");
    expect(host.getAttribute("role")).toBeNull();
  });

  it("ist mit Beschriftung ein benanntes Bild", async () => {
    await render(Icon, { inputs: { name: "close", label: "Schließen" } });

    const img = screen.getByRole("img", { name: "Schließen" });
    expect(img.getAttribute("aria-hidden")).toBeNull();
  });

  it("setzt die Größe", async () => {
    const { container } = await render(Icon, {
      inputs: { name: "search", size: 32 },
    });

    expect(container.querySelector("svg")?.getAttribute("width")).toBe("32");
  });
});

/** Koordinaten einer Grundform ohne Pfad, für die Prüfung des Innenabstands. */
function points(shape: Shape): number[][] {
  switch (shape.el) {
    case "line":
      return [
        [shape.x1, shape.y1],
        [shape.x2, shape.y2],
      ];
    case "circle":
      return [
        [shape.cx - shape.r, shape.cy - shape.r],
        [shape.cx + shape.r, shape.cy + shape.r],
      ];
    case "rect":
      return [
        [shape.x, shape.y],
        [shape.x + shape.width, shape.y + shape.height],
      ];
    case "polyline": {
      const n = shape.points.split(/[\s,]+/).map(Number);
      return n.flatMap((v, i) => (i % 2 === 0 ? [[v, n[i + 1]]] : []));
    }
    case "path":
      return [];
  }
}

describe("ICONS", () => {
  it("nutzt nur erlaubte Elemente", () => {
    for (const name of ICON_NAMES) {
      for (const shape of ICONS[name]) {
        expect(ALLOWED, name).toContain(shape.el);
      }
    }
  });

  it("hält bei Grundformen 2 px Innenabstand ein", () => {
    for (const name of ICON_NAMES) {
      for (const [x, y] of ICONS[name].flatMap(points)) {
        expect(Math.min(x, y), name).toBeGreaterThanOrEqual(2);
        expect(Math.max(x, y), name).toBeLessThanOrEqual(22);
      }
    }
  });

  it("nutzt in Pfaden nur Zeichenbefehle", () => {
    for (const name of ICON_NAMES) {
      for (const shape of ICONS[name]) {
        if (shape.el === "path") {
          expect(shape.d, name).toMatch(/^[MmLlHhVvAaCcSsQqZz0-9.,\s-]+$/);
        }
      }
    }
  });
});
