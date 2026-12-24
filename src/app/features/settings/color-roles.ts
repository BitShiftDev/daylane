import css from "../../../colors.css" with { loader: "text" };

import { MIN_CONTRAST, contrast, parseHex } from "../../shared/contrast";
import { texts } from "../../texts/texts";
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

const { roles: LABELS, roleHints, groups: GROUPS } = texts.settings.colors;
const HINTS: Partial<Record<RoleId, string>> = roleHints;

function described(...ids: RoleId[]): ColorRole[] {
  return ids.map((id) => ({ id, label: LABELS[id], hint: HINTS[id] }));
}

/** Rollen, die zuerst zu sehen sind: Flächen, Schrift und Akzent. */
export const MAIN_ROLES: readonly ColorRole[] = described(
  "bg",
  "ground",
  "text",
  "accent",
  "accent-fg",
  "selected-bg",
  "selected-fg",
);

/** Die übrigen Rollen, nach Gruppen. */
export const MORE_ROLES: readonly { label: string; roles: readonly ColorRole[] }[] = [
  { label: GROUPS.surfaces, roles: described("surface", "line", "muted") },
  {
    label: GROUPS.messages,
    roles: described("error-bg", "error-fg", "warning-bg", "warning-fg", "notice"),
  },
  { label: GROUPS.calendar, roles: described("now", "now-fg", "slip", "slip-line") },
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
