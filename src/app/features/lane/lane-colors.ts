import { MIN_CONTRAST, Rgb, contrast, parseHex, toHex } from "../../shared/contrast";

/** Himmel je Stunde ab Mitternacht, als Farbrollen aus `colors.css`. */
export const SKY: readonly string[] = Array.from({ length: 24 }, (_, hour) => `var(--sky-${hour})`);

const WHITE = [255, 255, 255];
/**
 * Schrift auf hellen Blöcken im dunklen Design, die Vorgabe von `--accent-fg`.
 * Bleibt auch bei eigenen Farben so: Die Kalenderfarbe kommt aus Outlook, und
 * nur zu fester Schrift lässt sie sich sicher lesbar machen.
 */
const INK = [27, 18, 48];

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
function readable(rgb: Rgb, text: Rgb, toward: Rgb): string {
  let mixed = rgb;
  for (let share = 0.05; contrast(mixed, text) < MIN_CONTRAST && share <= 1; share += 0.05) {
    mixed = rgb.map((c, i) => Math.round(c + (toward[i] - c) * share));
  }
  return toHex(mixed);
}
