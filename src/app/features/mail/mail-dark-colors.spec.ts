import { MIN_CONTRAST, type Rgb, contrast, parseHex } from "../../shared/contrast";
import { type DarkTheme, darkLine, darkSurface, darkText, over, parsePaint } from "./mail-dark-colors";

const rgb = (hex: string): Rgb => parseHex(hex)!;
const THEME: DarkTheme = { bg: rgb("#15111d"), text: rgb("#f0ecf7"), accent: rgb("#cbb8ff") };
const WHITE = rgb("#ffffff");

/** Farbton nach HSL in Grad. */
function hue(color: Rgb): number {
  const [r, g, b] = color;
  const max = Math.max(r, g, b);
  const range = max - Math.min(r, g, b);
  const sector = max === r ? (g - b) / range : max === g ? 2 + (b - r) / range : 4 + (r - g) / range;
  return (sector * 60 + 360) % 360;
}

describe("parsePaint", () => {
  it.each([
    ["rgb(1, 2, 3)", [1, 2, 3], 1],
    ["rgba(1, 2, 3, 0.5)", [1, 2, 3], 0.5],
    ["rgb(1 2 3 / 0.25)", [1, 2, 3], 0.25],
    ["color(srgb 1 0 0.2 / 0.5)", [255, 0, 51], 0.5],
  ])("liest %s", (css, color, alpha) => {
    expect(parsePaint(css)).toEqual({ rgb: color, alpha });
  });

  it.each(["", "oklch(0.7 0.1 200)", "color(display-p3 1 0 0)", "rgb(1, 2)", "red"])("kennt „%s“ nicht", (css) => {
    expect(parsePaint(css)).toBeNull();
  });
});

describe("darkSurface", () => {
  it("macht aus Weiß den Grund der App und aus hellem Grau eine nahe Stufe", () => {
    expect(darkSurface(WHITE, THEME)).toEqual(THEME.bg);

    const step = darkSurface(rgb("#f4f4f4"), THEME);
    expect(contrast(step, THEME.bg)).toBeGreaterThan(1.05);
    expect(contrast(step, THEME.bg)).toBeLessThan(1.3);
  });

  it.each(["#fff3cd", "#d4edda", "#b3d4fc", "#ffcdd2"])("behält den Farbton von %s und ist dunkel", (color) => {
    const dark = darkSurface(rgb(color), { ...THEME, bg: rgb("#111111") });

    expect(Math.abs(hue(dark) - hue(rgb(color)))).toBeLessThan(3);
    expect(contrast(dark, THEME.text)).toBeGreaterThan(MIN_CONTRAST);
  });

  it.each(["#1f6b3a", "#ff7a00", "#4caf50", "#ffcc00", "#222222"])("lässt dunkle und kräftige Flächen: %s", (color) => {
    expect(darkSurface(rgb(color), THEME)).toEqual(rgb(color));
  });
});

describe("darkLine", () => {
  it("dämpft helle Linien und lässt dunkle nicht verschwinden", () => {
    const light = contrast(darkLine(rgb("#dddddd"), THEME.bg, THEME), THEME.bg);
    expect(light).toBeGreaterThan(1.1);
    expect(light).toBeLessThan(2);
    expect(contrast(darkLine(rgb("#000000"), THEME.bg, THEME), THEME.bg)).toBeGreaterThan(2);
  });

  it("lässt kräftige Linien", () => {
    expect(darkLine(rgb("#0a66c2"), THEME.bg, THEME)).toEqual(rgb("#0a66c2"));
  });
});

describe("darkText", () => {
  const onPage = (color: string) => darkText(rgb(color), WHITE, THEME.bg, THEME)!;

  it.each(["#000000", "#222222", "#2a2a2a", "#333333"])("macht %s zur Schrift der App", (color) => {
    expect(onPage(color)).toEqual(THEME.text);
  });

  it("lässt graue Schrift etwas zurückstehen, aber nicht blass werden", () => {
    const grey = contrast(onPage("#707070"), THEME.bg);

    expect(grey).toBeLessThan(contrast(THEME.text, THEME.bg));
    expect(grey).toBeGreaterThan(7);
  });

  it.each(["#1a56c4", "#1f497d", "#b00020", "#000080", "#664d03"])("hellt %s im selben Ton auf", (color) => {
    const text = onPage(color);

    expect(contrast(text, THEME.bg)).toBeGreaterThanOrEqual(MIN_CONTRAST);
    expect(Math.abs(hue(text) - hue(rgb(color)))).toBeLessThan(3);
  });

  it("zeigt Links ohne eigene Farbe im Akzent", () => {
    expect(onPage("#0000ee")).toEqual(THEME.accent);
  });

  it("lässt, was schon lesbar ist", () => {
    expect(onPage("#ff9933")).toEqual(rgb("#ff9933"));
    expect(darkText(WHITE, rgb("#1f6b3a"), rgb("#1f6b3a"), THEME)).toEqual(WHITE);
    expect(darkText(rgb("#000000"), rgb("#ff7a00"), rgb("#ff7a00"), THEME)).toEqual(rgb("#000000"));
  });

  it("macht auch auf kräftigen Flächen lesbar, was es in der Mail nicht war", () => {
    const green = rgb("#4caf50");

    expect(contrast(darkText(WHITE, green, green, THEME)!, green)).toBeGreaterThanOrEqual(MIN_CONTRAST);
  });

  it("lässt Verstecktes versteckt", () => {
    expect(onPage("#ffffff")).toBeNull();
    expect(darkText(rgb("#f4f4f4"), rgb("#f6f6f6"), THEME.bg, THEME)).toBeNull();
  });

  it("bleibt auch mit ungewöhnlichen Farben der App lesbar", () => {
    const pale: DarkTheme = { bg: rgb("#777777"), text: rgb("#888888"), accent: rgb("#7a7a7a") };
    for (const color of ["#000000", "#0000ee", "#1a56c4", "#b00020", "#999999"]) {
      expect(contrast(darkText(rgb(color), WHITE, pale.bg, pale)!, pale.bg)).toBeGreaterThanOrEqual(MIN_CONTRAST);
    }
  });
});

describe("over", () => {
  it("verrechnet halb Durchsichtiges mit dem Grund", () => {
    expect(over({ rgb: [0, 0, 0], alpha: 0.5 }, WHITE)).toEqual([127.5, 127.5, 127.5]);
  });
});
