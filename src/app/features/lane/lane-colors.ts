/** Himmel je Stunde ab Mitternacht im hellen Design; das dunkle mischt ihn ab. */
export const SKY = [
  "#a8a2d6", "#a7a3d8", "#a9a6da", "#b1abdc", "#c3b2dd", "#dcbbd6",
  "#f0c0c3", "#fac9b4", "#fbdcc0", "#f3e8d8", "#dcecf5", "#cde6f8",
  "#bfdff9", "#bfdff9", "#c9def8", "#d3dbf6", "#ddd2f2", "#e6c4e4",
  "#d0abdd", "#bfa3da", "#b3a0d8", "#aca0d7", "#a9a1d6", "#a8a2d6",
] as const;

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
