import type { LabelColor } from "./mail-api";

/**
 * Die Farben zur Auswahl, kräftige zuerst. Gmail nimmt nur Werte aus seiner Palette; daraus
 * stehen hier Paare, die sich gut lesen lassen.
 */
export const LABEL_COLORS = {
  red: { textColor: "#ffffff", backgroundColor: "#cc3a21" },
  orange: { textColor: "#000000", backgroundColor: "#ffad47" },
  yellow: { textColor: "#000000", backgroundColor: "#fad165" },
  green: { textColor: "#ffffff", backgroundColor: "#0b804b" },
  mint: { textColor: "#000000", backgroundColor: "#43d692" },
  teal: { textColor: "#ffffff", backgroundColor: "#007286" },
  blue: { textColor: "#ffffff", backgroundColor: "#285bac" },
  purple: { textColor: "#ffffff", backgroundColor: "#653e9b" },
  pink: { textColor: "#ffffff", backgroundColor: "#c2185b" },
  gray: { textColor: "#ffffff", backgroundColor: "#666666" },
  lightRed: { textColor: "#8a1c0a", backgroundColor: "#f6c5be" },
  lightOrange: { textColor: "#7a4706", backgroundColor: "#ffe6c7" },
  lightYellow: { textColor: "#594c05", backgroundColor: "#fef1d1" },
  lightGreen: { textColor: "#0b4f30", backgroundColor: "#b9e4d0" },
  lightMint: { textColor: "#04502e", backgroundColor: "#c6f3de" },
  lightTeal: { textColor: "#0d3b44", backgroundColor: "#98d7e4" },
  lightBlue: { textColor: "#0d3472", backgroundColor: "#c9daf8" },
  lightPurple: { textColor: "#3d188e", backgroundColor: "#e4d7f5" },
  lightPink: { textColor: "#711a36", backgroundColor: "#fcdee8" },
  lightGray: { textColor: "#434343", backgroundColor: "#efefef" },
} as const satisfies Record<string, LabelColor>;

export type LabelColorName = keyof typeof LABEL_COLORS;
