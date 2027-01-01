/** WCAG AA für normalen Text. */
export const MIN_CONTRAST = 4.5;

/** Rot, Grün und Blau, je 0 bis 255. */
export type Rgb = readonly number[];

/** Zerlegt `#rrggbb`; alles andere ergibt `null`. */
export function parseHex(color: string): Rgb | null {
  const match = /^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(color);
  return match ? match.slice(1).map((part) => parseInt(part, 16)) : null;
}

export function toHex(rgb: Rgb): string {
  return `#${rgb.map((c) => c.toString(16).padStart(2, "0")).join("")}`;
}

/** Kontrastverhältnis nach WCAG 2. */
export function contrast(a: Rgb, b: Rgb): number {
  const [light, dark] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (light + 0.05) / (dark + 0.05);
}

/** Helligkeit nach WCAG 2, von 0 (Schwarz) bis 1 (Weiß). */
export function luminance(rgb: Rgb): number {
  const [r, g, b] = rgb.map((c) => {
    const s = c / 255;
    return s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

const BLACK: Rgb = [0, 0, 0];
const WHITE: Rgb = [255, 255, 255];

/** Schrift für eine fremde Fläche: `wanted`, wenn man es darauf lesen kann, sonst Schwarz oder Weiß. */
export function readableOn(background: Rgb, wanted: Rgb | null): Rgb {
  if (wanted && contrast(background, wanted) >= MIN_CONTRAST) {
    return wanted;
  }
  return contrast(background, BLACK) >= contrast(background, WHITE) ? BLACK : WHITE;
}
