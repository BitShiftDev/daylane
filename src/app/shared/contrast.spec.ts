import { MIN_CONTRAST, contrast, parseHex, readableOn, toHex } from "./contrast";

describe("readableOn", () => {
  const on = (background: string, wanted: string | null) =>
    toHex(readableOn(parseHex(background)!, wanted === null ? null : parseHex(wanted)));

  it("behält eine lesbare Schrift", () => {
    expect(on("#fbe983", "#594c05")).toBe("#594c05");
    expect(on("#285bac", "#ffffff")).toBe("#ffffff");
  });

  it("nimmt sonst die besser lesbare von Schwarz und Weiß", () => {
    expect(on("#fad165", "#ffffff")).toBe("#000000");
    expect(on("#16a765", "#ffffff")).toBe("#000000");
    expect(on("#434343", "#000000")).toBe("#ffffff");
    expect(on("#434343", null)).toBe("#ffffff");
  });

  it("findet für jede Fläche eine lesbare", () => {
    for (let grey = 0; grey < 256; grey++) {
      const background = [grey, grey, grey];
      const ratio = contrast(background, readableOn(background, background));
      expect(ratio, `${grey}`).toBeGreaterThanOrEqual(MIN_CONTRAST);
    }
  });
});
