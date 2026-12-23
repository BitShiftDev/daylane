/** Himmel je Stunde ab Mitternacht, als Farbrollen aus `colors.css`. */
export const SKY: readonly string[] = Array.from({ length: 24 }, (_, hour) => `var(--sky-${hour})`);

const WHITE = [255, 255, 255];
/** Schrift auf hellen Blöcken im dunklen Design, wie `--accent-fg`. */
const INK = [27, 18, 48];
/** WCAG AA für normalen Text. */
const MIN_CONTRAST = 4.5;

export interface BlockColors {
  fill: string;
  text: string;
}

/**
 * Füllung und Schrift eines Blocks aus der Kalenderfarbe. Eigene Farben
 * werden so weit abgedunkelt bzw. im dunklen Design aufgehellt, bis die
 * Schrift gut lesbar ist; ohne eigene Farbe gilt die Akzentfarbe.
 */
export function blockColors(color: string): BlockColors {
  const rgb = parseHex(color);
  if (!rgb) {
    return { fill: "var(--accent)", text: "var(--accent-fg)" };
  }
  return {
    fill: `light-dark(${readable(rgb, WHITE, [0, 0, 0])}, ${readable(rgb, INK, WHITE)})`,
    text: `light-dark(${toHex(WHITE)}, ${toHex(INK)})`,
  };
}

/** Mischt `rgb` schrittweise mit `toward`, bis `text` darauf lesbar ist. */
function readable(rgb: number[], text: number[], toward: number[]): string {
  let mixed = rgb;
  for (let share = 0.05; contrast(mixed, text) < MIN_CONTRAST && share <= 1; share += 0.05) {
    mixed = rgb.map((c, i) => Math.round(c + (toward[i] - c) * share));
  }
  return toHex(mixed);
}

function parseHex(color: string): number[] | null {
  const match = /^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(color);
  return match ? match.slice(1).map((part) => parseInt(part, 16)) : null;
}

function toHex(rgb: number[]): string {
  return `#${rgb.map((c) => c.toString(16).padStart(2, "0")).join("")}`;
}

/** Kontrastverhältnis nach WCAG 2. */
export function contrast(a: number[], b: number[]): number {
  const [light, dark] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (light + 0.05) / (dark + 0.05);
}

function luminance(rgb: number[]): number {
  const [r, g, b] = rgb.map((c) => {
    const s = c / 255;
    return s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}
