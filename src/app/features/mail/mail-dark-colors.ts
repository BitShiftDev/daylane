import { MIN_CONTRAST, type Rgb, contrast, luminance, readableOn } from "../../shared/contrast";

/**
 * Farben einer hellen Mail für dunklen Grund umrechnen: Flächen, Linien und
 * Schrift. Hier steht nur die Rechnung; welche Farbe wo gilt, liest
 * `mail-dark.ts` aus dem Dokument.
 */

/** Farbe mit Deckkraft von 0 bis 1. */
export interface Paint {
  rgb: Rgb;
  alpha: number;
}

/** Farben der App, auf die es dabei ankommt. */
export interface DarkTheme {
  bg: Rgb;
  text: Rgb;
  accent: Rgb;
}

/** Grund, auf dem eine Mail ohne eigenen Hintergrund in ihrer hellen Fassung steht. */
export const MAIL_GROUND: Rgb = [255, 255, 255];

/** Links ohne eigene Farbe; so zeigen sie alle Browser auf hellem Grund. */
const DEFAULT_LINK: Rgb = [0, 0, 238];

/** Weniger Kontrast als das ist Absicht: So verstecken Newsletter ihre Vorschauzeile. */
const HIDDEN_CONTRAST = 1.2;

/** So viel Kontrast behält farbige Schrift höchstens; mehr machte sie fast weiß. */
const ENOUGH_CONTRAST = 7;

/** Ab dieser Helligkeit (0 bis 1) leuchtet eine Fläche auf dunklem Grund. */
const LIGHT = 0.4;

/** Kräftige Farben, etwa von Knöpfen, sind auch dann gewollt, wenn sie hell sind. */
const STRONG_CHROMA = 140;

/** So viel der Abstufungen und Farbtöne heller Flächen bleibt auf dem dunklen Grund. */
const SHADE = 0.7;

/** Linien mit weniger Kontrast zur Fläche sieht man nicht mehr. */
const MIN_LINE_CONTRAST = 1.5;

/** Liest eine berechnete Farbe (`rgb(…)`, `rgba(…)`, `color(srgb …)`); `null` bei allen anderen. */
export function parsePaint(css: string): Paint | null {
  const [, space, values] = /^(rgba?|color)\((?:srgb )?([^a-z]*)\)$/.exec(css) ?? [];
  const parts = values?.split(/[\s,/]+/).filter(Boolean).map(Number) ?? [];
  if (parts.length < 3 || parts.some(Number.isNaN)) {
    return null;
  }
  const scale = space === "color" ? 255 : 1;
  return {
    rgb: parts.slice(0, 3).map((part) => Math.min(255, Math.max(0, part * scale))),
    alpha: parts[3] ?? 1,
  };
}

/** Farbe, die zu sehen ist, wenn `paint` auf `ground` liegt. */
export function over({ rgb, alpha }: Paint, ground: Rgb): Rgb {
  return mix(ground, rgb, alpha);
}

/** Geht von `a` den Anteil `share` in Richtung `b`. */
function mix(a: Rgb, b: Rgb, share: number): Rgb {
  return a.map((part, i) => part + (b[i] - part) * share);
}

export function sameColor(a: Rgb, b: Rgb): boolean {
  return a.every((part, i) => Math.abs(part - b[i]) < 1);
}

/** Abstand zwischen stärkstem und schwächstem Anteil; 0 ist Grau. */
function chroma(rgb: Rgb): number {
  return Math.max(...rgb) - Math.min(...rgb);
}

function isGlaring(rgb: Rgb): boolean {
  return luminance(rgb) > LIGHT && chroma(rgb) <= STRONG_CHROMA;
}

/**
 * Fläche auf dunklem Grund. Weiß wird zum Grund der App, jede Stufe darunter
 * etwas heller als er, und ein Farbton bleibt erkennbar. Dunkle und kräftige
 * Flächen bleiben.
 */
export function darkSurface(surface: Rgb, { bg }: DarkTheme): Rgb {
  if (!isGlaring(surface)) {
    return surface;
  }
  const step = 255 - Math.max(...surface) - Math.min(...surface);
  return surface.map((part, i) => Math.round(Math.min(255, bg[i] + SHADE * (part + step))));
}

/**
 * Rahmen auf einer Fläche, die jetzt `ground` hat. Helle werden dunkler wie eine
 * Fläche, und graue oder schwarze, die im Dunkeln verschwänden, wieder sichtbar.
 */
export function darkLine(line: Rgb, ground: Rgb, theme: DarkTheme): Rgb {
  if (isGlaring(line)) {
    return darkSurface(line, theme);
  }
  return contrast(line, ground) < MIN_LINE_CONTRAST ? mix(line, theme.text, 0.4) : line;
}

/**
 * Schrift, die in der hellen Mail auf `before` stand und jetzt auf `after`
 * steht. `null` heißt: war schon in der Mail nicht zu sehen und soll es bleiben.
 *
 * - Was lesbar ist, bleibt.
 * - Schwarz und Grau werden zur Schrift der App, helles Grau etwas gedämpfter.
 * - Farben behalten ihren Ton und werden nur so weit heller, bis sie etwa so gut
 *   zu lesen sind wie in der Mail.
 */
export function darkText(text: Rgb, before: Rgb, after: Rgb, theme: DarkTheme): Rgb | null {
  if (contrast(text, before) < HIDDEN_CONTRAST) {
    return null;
  }
  if (sameColor(before, after)) {
    return readable(text, after, MIN_CONTRAST);
  }
  if (sameColor(text, DEFAULT_LINK)) {
    return readable(theme.accent, after, MIN_CONTRAST);
  }
  if (contrast(text, after) >= MIN_CONTRAST) {
    return text;
  }
  if (isInk(text)) {
    return readable(mix(theme.text, after, fade(text)), after, MIN_CONTRAST);
  }
  return readable(text, after, Math.min(ENOUGH_CONTRAST, Math.max(MIN_CONTRAST, contrast(text, before))));
}

/** Schwarz, Grau und so dunkle Töne, dass sie in der Mail wie Schwarz wirken. */
function isInk(rgb: Rgb): boolean {
  return chroma(rgb) <= 24 || Math.max(...rgb) <= 96;
}

/** Wie weit graue Schrift hinter der Schrift der App zurücksteht, damit Nebensächliches so wirkt. */
function fade(text: Rgb): number {
  return Math.max(0, (Math.max(...text) - 80) / 255) * 0.9;
}

/** Macht `wanted` heller oder dunkler, bis der Kontrast zu `ground` für `enough` reicht. */
function readable(wanted: Rgb, ground: Rgb, enough: number): Rgb {
  const end = readableOn(ground, null);
  const from = lightness(wanted);
  for (let share = 0; share < 1; share += 0.05) {
    // Gerundet, denn so steht die Farbe nachher im Dokument.
    const color = withLightness(wanted, from + (lightness(end) - from) * share).map(Math.round);
    if (contrast(color, ground) >= enough) {
      return color;
    }
  }
  return end;
}

/** Helligkeit nach HSL, von 0 bis 1. */
function lightness(rgb: Rgb): number {
  return (Math.max(...rgb) + Math.min(...rgb)) / 510;
}

/** Dieselbe Farbe mit anderer Helligkeit; Farbton und Sättigung nach HSL bleiben. */
function withLightness(rgb: Rgb, target: number): Rgb {
  const room = (l: number) => 1 - Math.abs(2 * l - 1);
  const from = lightness(rgb);
  const scale = room(from) > 0 ? room(target) / room(from) : 0;
  return rgb.map((part) => 255 * target + (part - 255 * from) * scale);
}
