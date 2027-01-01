/**
 * Register aller Icons von Daylane.
 *
 * Regeln für jedes Icon:
 * - Raster 24 × 24 mit 2 px Innenabstand: Alle Linien liegen zwischen 2 und 22.
 * - Strichstärke 2, runde Enden und Ecken; diese Eigenschaften setzt `<dl-icon>`.
 * - Nur Kontur (`stroke="currentColor"`, `fill="none"`).
 * - Nur `path`, `line`, `circle`, `rect` und `polyline`; kein Text, keine Verläufe.
 * - Erkennbar bei 16 px; geprüft bei 16, 20 und 24 px auf der Übersichtsseite
 *   (`/dev/icons`, nur im Entwicklungsmodus).
 *
 * Ein neues Icon kommt mit der Funktion, die es braucht.
 */

export type Shape =
  | { readonly el: "path"; readonly d: string }
  | {
      readonly el: "line";
      readonly x1: number;
      readonly y1: number;
      readonly x2: number;
      readonly y2: number;
    }
  | { readonly el: "circle"; readonly cx: number; readonly cy: number; readonly r: number }
  | {
      readonly el: "rect";
      readonly x: number;
      readonly y: number;
      readonly width: number;
      readonly height: number;
      readonly rx: number;
    }
  | { readonly el: "polyline"; readonly points: string };

const path = (d: string): Shape => ({ el: "path", d });
const line = (x1: number, y1: number, x2: number, y2: number): Shape => ({
  el: "line",
  x1,
  y1,
  x2,
  y2,
});
const circle = (cx: number, cy: number, r: number): Shape => ({ el: "circle", cx, cy, r });
const rect = (x: number, y: number, width: number, height: number, rx = 2): Shape => ({
  el: "rect",
  x,
  y,
  width,
  height,
  rx,
});
const polyline = (points: string): Shape => ({ el: "polyline", points });

export const ICONS = {
  // ---------- Grundset Phase 1: Mail ----------
  mail: [rect(3, 5, 18, 14), polyline("3.5 7.5 12 13 20.5 7.5")],
  inbox: [rect(3, 4, 18, 16), path("M3 13h4.5l1.5 2.5h6l1.5-2.5H21")],
  send: [path("M21 3 3 10l7.5 3.5L14 21z"), line(21, 3, 10.5, 13.5)],
  outbox: [
    path("M3 14v4a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-4"),
    line(12, 15, 12, 3.5),
    polyline("7.5 8 12 3.5 16.5 8"),
  ],
  draft: [path("M16.5 3.5a2.12 2.12 0 0 1 3 3L8 18l-4 1 1-4z"), line(14.5, 5.5, 17.5, 8.5)],
  trash: [
    line(3, 6, 21, 6),
    path("M8 6V4.5A1.5 1.5 0 0 1 9.5 3h5A1.5 1.5 0 0 1 16 4.5V6"),
    path("m5 6 1 13a2 2 0 0 0 2 2h8a2 2 0 0 0 2-2l1-13"),
    line(10, 10.5, 10, 16.5),
    line(14, 10.5, 14, 16.5),
  ],
  archive: [
    rect(3, 4, 18, 5, 1.5),
    path("M5 9v9a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V9"),
    line(10, 13, 14, 13),
  ],
  junk: [
    path("M8.5 3h7L21 8.5v7L15.5 21h-7L3 15.5v-7z"),
    line(12, 7.5, 12, 12.5),
    line(12, 16.5, 12.01, 16.5),
  ],
  folder: [
    path("M3 7a2 2 0 0 1 2-2h4l2 2.5h8a2 2 0 0 1 2 2V17a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"),
  ],
  label: [
    path("M3 7.5a2 2 0 0 1 2-2h9.2a2 2 0 0 1 1.5.7L21 12l-5.3 5.8a2 2 0 0 1-1.5.7H5a2 2 0 0 1-2-2z"),
  ],
  attachment: [
    path(
      "m20 11.5-8 8a5 5 0 0 1-7-7l8.5-8.5a3.3 3.3 0 0 1 4.7 4.7l-8.5 8.5a1.7 1.7 0 0 1-2.4-2.4l7.7-7.7",
    ),
  ],
  flag: [line(5, 21, 5, 3), path("M5 4h11.6a1 1 0 0 1 .8 1.6L15 9l2.4 3.4a1 1 0 0 1-.8 1.6H5")],
  image: [rect(3, 4, 18, 16, 2), circle(8.5, 9.5, 1.5), polyline("21 15.5 16 10.5 5 20")],
  conversation: [
    path("M15 9V5a2 2 0 0 0-2-2H5a2 2 0 0 0-2 2v5a2 2 0 0 0 2 2v3l3-3h1"),
    path("M21 21l-4-3h-6a2 2 0 0 1-2-2v-5a2 2 0 0 1 2-2h8a2 2 0 0 1 2 2z"),
  ],

  // ---------- Phase 2: Mail schreiben ----------
  compose: [
    path("M20 13.5V19a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h5.5"),
    path("M17.5 3.5a2.12 2.12 0 0 1 3 3L12 15l-4 1 1-4z"),
  ],
  reply: [polyline("9 15 4 10 9 5"), path("M4 10h10a6 6 0 0 1 6 6v4")],
  "reply-all": [
    polyline("7 15 2 10 7 5"),
    polyline("12 15 7 10 12 5"),
    path("M7 10h8a6 6 0 0 1 6 6v4"),
  ],
  forward: [polyline("15 15 20 10 15 5"), path("M20 10H10a6 6 0 0 0-6 6v4")],
  bold: [path("M7 4h6a4 4 0 0 1 0 8H7z"), path("M7 12h7.5a4 4 0 0 1 0 8H7z")],
  italic: [line(10, 4, 19, 4), line(5, 20, 14, 20), line(15, 4, 9, 20)],
  underline: [path("M7 4v6a5 5 0 0 0 10 0V4"), line(5, 20, 19, 20)],
  "list-bullet": [
    line(9, 6, 20, 6),
    line(9, 12, 20, 12),
    line(9, 18, 20, 18),
    line(4, 6, 4.01, 6),
    line(4, 12, 4.01, 12),
    line(4, 18, 4.01, 18),
  ],
  "list-numbered": [
    line(11, 6, 21, 6),
    line(11, 12, 21, 12),
    line(11, 18, 21, 18),
    path("M3.5 4.5 5 3.5v5"),
    path("M3.5 15a1.5 1.5 0 0 1 3 0c0 1.2-3 2.8-3 5h3"),
  ],
  quote: [
    path("M3 21c3 0 7-1 7-8V5a2 2 0 0 0-2-2H5a2 2 0 0 0-2 2v6a2 2 0 0 0 2 2h3"),
    path("M14 21c3 0 7-1 7-8V5a2 2 0 0 0-2-2h-3a2 2 0 0 0-2 2v6a2 2 0 0 0 2 2h3"),
  ],
  print: [
    polyline("7 8 7 3 17 3 17 8"),
    path("M7 17H5a2 2 0 0 1-2-2v-5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2v5a2 2 0 0 1-2 2h-2"),
    rect(7, 14, 10, 7, 1),
  ],
  pdf: [
    path("M6 2.5h8L19 7.5v12a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2v-15a2 2 0 0 1 2-2z"),
    polyline("13.5 3 13.5 8 18.5 8"),
    line(11.5, 11, 11.5, 17.5),
    polyline("8.5 14.5 11.5 17.5 14.5 14.5"),
  ],
  undo: [polyline("8 4 3 9 8 14"), path("M3 9h11a6 6 0 0 1 0 12h-3")],
  redo: [polyline("16 4 21 9 16 14"), path("M21 9H10a6 6 0 0 0 0 12h3")],

  // ---------- Grundset Phase 1: Navigation und Aktionen ----------
  search: [circle(10.5, 10.5, 6.5), line(15.5, 15.5, 20.5, 20.5)],
  download: [
    line(12, 3, 12, 15),
    polyline("7 10 12 15 17 10"),
    path("M4 15v4a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-4"),
  ],
  refresh: [
    path("M4 11a8 8 0 0 1 14.3-4.3"),
    polyline("19 3 19 7 15 7"),
    path("M20 13a8 8 0 0 1-14.3 4.3"),
    polyline("5 21 5 17 9 17"),
  ],
  "chevron-right": [polyline("9 6 15 12 9 18")],
  "chevron-down": [polyline("6 9 12 15 18 9")],
  sidebar: [rect(3, 4, 18, 16), line(9, 4, 9, 20)],
  close: [line(6, 6, 18, 18), line(18, 6, 6, 18)],
  "window-minimize": [line(6, 12, 18, 12)],
  "window-maximize": [rect(6, 6, 12, 12)],
  "window-restore": [rect(5, 9, 10, 10), path("M9 5h8a2 2 0 0 1 2 2v8")],
  "sign-out": [
    path("M10 3H6a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h4"),
    line(10, 12, 20.5, 12),
    polyline("16.5 8 20.5 12 16.5 16"),
  ],
  calendar: [rect(3, 5, 18, 16), line(3, 10, 21, 10), line(8, 3, 8, 7), line(16, 3, 16, 7)],
  contacts: [
    circle(9, 8, 4),
    path("M2 21a7 7 0 0 1 14 0"),
    path("M16 4.1a4 4 0 0 1 0 7.8"),
    path("M22 21a7 7 0 0 0-4.5-6.5"),
  ],

  // ---------- Phase 3: Kalender ----------
  "chevron-left": [polyline("15 6 9 12 15 18")],
  clock: [circle(12, 12, 9), polyline("12 7 12 12 15.5 14")],
  location: [path("M12 21s-7-6.1-7-11.5a7 7 0 0 1 14 0C19 14.9 12 21 12 21z"), circle(12, 9.5, 2.5)],
  video: [rect(3, 7, 12, 10), path("M15 10.5 21 7v10l-6-3.5")],
  repeat: [
    polyline("17 3 20.5 6.5 17 10"),
    path("M3.5 11.5V10a3.5 3.5 0 0 1 3.5-3.5h13.5"),
    polyline("7 21 3.5 17.5 7 14"),
    path("M20.5 12.5V14a3.5 3.5 0 0 1-3.5 3.5H3.5"),
  ],
  lock: [rect(5, 11, 14, 10), path("M8 11V7a4 4 0 0 1 8 0v4")],
  plus: [line(12, 5, 12, 19), line(5, 12, 19, 12)],
  more: [circle(5, 12, 1), circle(12, 12, 1), circle(19, 12, 1)],
  check: [polyline("4.5 12.5 9.5 17.5 19.5 6.5")],
  question: [
    circle(12, 12, 9),
    path("M9.5 9.5a2.5 2.5 0 1 1 3.4 2.3c-.6.3-.9.8-.9 1.4v.6"),
    line(12, 17, 12, 17.01),
  ],

  eye: [
    path("M2.5 12C4.5 8 8 5.5 12 5.5s7.5 2.5 9.5 6.5c-2 4-5.5 6.5-9.5 6.5S4.5 16 2.5 12z"),
    circle(12, 12, 3),
  ],
  "eye-off": [
    path("M9.5 5.8c.8-.2 1.6-.3 2.5-.3 4 0 7.5 2.5 9.5 6.5-.6 1.2-1.3 2.2-2.2 3.1"),
    path("M6 7.5C4.6 8.6 3.4 10.2 2.5 12c2 4 5.5 6.5 9.5 6.5 1.9 0 3.7-.6 5.3-1.6"),
    path("M9.9 9.9a3 3 0 0 0 4.2 4.2"),
    line(3, 3, 21, 21),
  ],

  // ---------- Phase 4: Mail-Aktionen ----------
  "mail-open": [
    path("M3 10.5 12 4l9 6.5V19a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1z"),
    polyline("3.5 11 12 16 20.5 11"),
  ],
  "folder-move": [
    path("M3 7a2 2 0 0 1 2-2h4l2 2.5h8a2 2 0 0 1 2 2V17a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"),
    line(8, 13.5, 15.5, 13.5),
    polyline("12.5 10.5 15.5 13.5 12.5 16.5"),
  ],

  // ---------- Phase 4: Kontakte ----------
  phone: [rect(7, 2, 10, 20, 2), line(11, 18, 13, 18)],
  building: [
    path("M4 21V5a2 2 0 0 1 2-2h8a2 2 0 0 1 2 2v16"),
    path("M16 9h2a2 2 0 0 1 2 2v10"),
    line(2, 21, 22, 21),
    line(8, 8, 12, 8),
    line(8, 12, 12, 12),
    line(8, 16, 12, 16),
  ],
  cake: [
    rect(3, 10, 18, 11, 2),
    path("M3 14.5c1.5 1 3 1 4.5 0s3-1 4.5 0 3 1 4.5 0 3-1 4.5 0"),
    line(12, 6.5, 12, 10),
    path("M12 2.5c.9 1.1 1.2 2 0 3-1.2-1-.9-1.9 0-3z"),
  ],
  globe: [
    circle(12, 12, 9),
    line(3, 12, 21, 12),
    path("M12 3a14 14 0 0 1 0 18 14 14 0 0 1 0-18z"),
  ],
  tag: [path("M3 12V4a1 1 0 0 1 1-1h8l9 9-9 9z"), circle(7.5, 7.5, 1.5)],

  // ---------- Phase 4: Einstellungen ----------
  settings: [
    line(3, 6, 12, 6),
    circle(15, 6, 2.5),
    line(17.5, 6, 21, 6),
    line(3, 12, 6.5, 12),
    circle(9, 12, 2.5),
    line(11.5, 12, 21, 12),
    line(3, 18, 14, 18),
    circle(16.5, 18, 2.5),
    line(19, 18, 21, 18),
  ],

  // ---------- Phase 4: Tastenkürzel ----------
  keyboard: [
    rect(2, 6, 20, 12, 2),
    line(6, 10, 6, 10.01),
    line(10, 10, 10, 10.01),
    line(14, 10, 14, 10.01),
    line(18, 10, 18, 10.01),
    line(8, 14, 16, 14),
  ],

  // ---------- Phase 4: Feinschliff ----------
  sun: [
    circle(12, 12, 4),
    line(12, 2, 12, 4),
    line(12, 20, 12, 22),
    line(2, 12, 4, 12),
    line(20, 12, 22, 12),
    line(4.9, 4.9, 6.3, 6.3),
    line(17.7, 17.7, 19.1, 19.1),
    line(4.9, 19.1, 6.3, 17.7),
    line(17.7, 6.3, 19.1, 4.9),
  ],
  moon: [path("M20.5 14.5A8.5 8.5 0 1 1 9.5 3.5a7 7 0 0 0 11 11z")],
} as const satisfies Record<string, readonly Shape[]>;

/** Erlaubte Icon-Namen; ein Tippfehler fällt schon beim Build auf. */
export type IconName = keyof typeof ICONS;

export const ICON_NAMES = Object.keys(ICONS) as IconName[];
