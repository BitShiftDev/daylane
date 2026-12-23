import { contrast } from "../../shared/contrast";
import { SKY, blockColors } from "./lane-colors";

const rgb = (hex: string) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));

describe("blockColors", () => {
  it.each(["#e07a1f", "#ffff00", "#ffffff", "#000000", "#3b7fd4"])(
    "hält die Schrift auf %s in beiden Designs lesbar",
    (color) => {
      const { fill, text } = blockColors(color);
      const fills = fill.match(/#[0-9a-f]{6}/g)!;
      const texts = text.match(/#[0-9a-f]{6}/g)!;
      expect(contrast(rgb(fills[0]), rgb(texts[0]))).toBeGreaterThanOrEqual(4.5);
      expect(contrast(rgb(fills[1]), rgb(texts[1]))).toBeGreaterThanOrEqual(4.5);
    },
  );

  it("lässt schon lesbare Farben unverändert", () => {
    expect(blockColors("#004488").fill).toContain("light-dark(#004488,");
  });

  it("nimmt ohne eigene Farbe die Akzentfarbe", () => {
    expect(blockColors("var(--accent)")).toEqual({ fill: "var(--accent)", text: "var(--accent-fg)" });
  });
});

it("kennt für jede Stunde einen Himmel", () => {
  expect(SKY).toHaveLength(24);
});
