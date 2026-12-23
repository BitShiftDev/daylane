import css from "../../../colors.css" with { loader: "text" };

import { MIN_CONTRAST, contrast, parseHex } from "../../shared/contrast";
import type { CustomColors } from "./settings-api";

export type Scheme = "light" | "dark";

/** Rollen aus `colors.css`, ohne `--`, denen man eigene Farben geben kann. */
export type RoleId =
  | "bg"
  | "ground"
  | "surface"
  | "line"
  | "text"
  | "muted"
  | "accent"
  | "accent-fg"
  | "selected-bg"
  | "selected-fg"
  | "error-bg"
  | "error-fg"
  | "warning-bg"
  | "warning-fg"
  | "notice"
  | "now"
  | "now-fg"
  | "slip"
  | "slip-line";

export interface ColorRole {
  id: RoleId;
  label: string;
  hint?: string;
}

/** Rollen, die zuerst zu sehen sind: Flächen, Schrift und Akzent. */
export const MAIN_ROLES: readonly ColorRole[] = [
  { id: "bg", label: "Hintergrund", hint: "Unter Listen, Mails und Formularen" },
  { id: "ground", label: "Rahmen", hint: "Leiste und Ordner in der klassischen Oberfläche" },
  { id: "text", label: "Schrift" },
  { id: "accent", label: "Akzent", hint: "Wichtige Knöpfe, Links und Termine in der Zeitspur" },
  { id: "accent-fg", label: "Schrift auf Akzent" },
  { id: "selected-bg", label: "Auswahl", hint: "Gewählte Zeilen und Termine im klassischen Kalender" },
  { id: "selected-fg", label: "Schrift in der Auswahl" },
];

/** Die übrigen Rollen, nach Gruppen. */
export const MORE_ROLES: readonly { label: string; roles: readonly ColorRole[] }[] = [
  {
    label: "Flächen und Nebentext",
    roles: [
      { id: "surface", label: "Knöpfe und Karten" },
      { id: "line", label: "Linien" },
      { id: "muted", label: "Nebentext" },
    ],
  },
  {
    label: "Meldungen",
    roles: [
      { id: "error-bg", label: "Fehler" },
      { id: "error-fg", label: "Schrift bei Fehlern" },
      { id: "warning-bg", label: "Warnung" },
      { id: "warning-fg", label: "Schrift bei Warnungen" },
      { id: "notice", label: "Punkt für Neues", hint: "Am Umschalter, wenn ein anderes Konto Post hat" },
    ],
  },
  {
    label: "Kalender",
    roles: [
      { id: "now", label: "Jetzt", hint: "Linie der Uhrzeit und heutiger Tag" },
      { id: "now-fg", label: "Schrift auf Jetzt" },
      { id: "slip", label: "Zettel", hint: "Eingeplante Mails und freie Termine in der Zeitspur" },
      { id: "slip-line", label: "Rand der Zettel" },
    ],
  },
];

/** Alle einstellbaren Rollen. */
export const COLOR_ROLES: readonly ColorRole[] = [...MAIN_ROLES, ...MORE_ROLES.flatMap((group) => group.roles)];

/** Farbe (`#rrggbb`) jeder Rolle in einem Design. */
export type Palette = Readonly<Record<RoleId, string>>;

/** Vorgaben aus `colors.css`, damit sie nur dort stehen. */
export const DEFAULT_PALETTES: Readonly<Record<Scheme, Palette>> = readPalettes(css);

function readPalettes(text: string): Record<Scheme, Palette> {
  const light: Record<string, string> = {};
  const dark: Record<string, string> = {};
  for (const [, id, l, d] of text.matchAll(/--([\w-]+):\s*light-dark\((#[0-9a-f]{6}),\s*(#[0-9a-f]{6})\)/gi)) {
    light[id] = l;
    dark[id] = d;
  }
  return { light: light as Palette, dark: dark as Palette };
}

/** Himmel der Zeitspur; im hellen Design steht die Schrift direkt darauf. */
const SKY = [...css.matchAll(/--sky-\d+:\s*(#[0-9a-f]{6})/gi)].map((match) => match[1]);

/** Vorgaben eines Designs, überschrieben von den brauchbaren eigenen Farben. */
export function palette(scheme: Scheme, custom: CustomColors): Palette {
  const merged: Record<RoleId, string> = { ...DEFAULT_PALETTES[scheme] };
  for (const { id } of COLOR_ROLES) {
    if (parseHex(custom[id] ?? "")) {
      merged[id] = custom[id];
    }
  }
  return merged;
}

/** Liest eine Eingabe wie `#0A7B5C`, `0a7b5c` oder `#abc` als `#rrggbb`; `null`, wenn es keine Farbe ist. */
export function readColor(input: string): string | null {
  const digits = input.trim().replace(/^#/, "").toLowerCase();
  if (/^[0-9a-f]{3}$/.test(digits)) {
    return `#${[...digits].map((d) => d + d).join("")}`;
  }
  return /^[0-9a-f]{6}$/.test(digits) ? `#${digits}` : null;
}

/** Schrift und die Flächen, auf denen sie steht. */
const TEXT_ON: readonly [RoleId, readonly RoleId[]][] = [
  ["text", ["bg", "ground", "surface", "slip"]],
  ["muted", ["bg", "ground", "surface"]],
  ["accent", ["bg"]],
  ["accent-fg", ["accent"]],
  ["selected-fg", ["selected-bg"]],
  ["error-fg", ["error-bg"]],
  ["warning-fg", ["warning-bg"]],
  ["now", ["bg"]],
  ["now-fg", ["now"]],
];

/** Schlecht lesbare Schrift. */
export interface ContrastProblem {
  text: RoleId;
  /** Rolle der Fläche; `null` steht für den Himmel der Zeitspur, der fest ist. */
  on: RoleId | null;
  /** Kontrastverhältnis zu 1. */
  ratio: number;
}

/** Schriften, die auf ihrer Fläche zu wenig Kontrast haben, je Schrift nur die schlechteste Fläche. */
export function contrastProblems(scheme: Scheme, colors: Palette): ContrastProblem[] {
  return TEXT_ON.flatMap(([text, surfaces]) => {
    const pairs = surfaces.map((on) => ({ text, on: on as RoleId | null, ratio: ratio(colors[text], colors[on]) }));
    if (text === "text" && scheme === "light") {
      pairs.push({ text, on: null, ratio: Math.min(...SKY.map((sky) => ratio(colors[text], sky))) });
    }
    const worst = pairs.reduce((a, b) => (b.ratio < a.ratio ? b : a));
    return worst.ratio < MIN_CONTRAST ? [worst] : [];
  });
}

function ratio(a: string, b: string): number {
  const [x, y] = [parseHex(a), parseHex(b)];
  return x && y ? contrast(x, y) : 1;
}
