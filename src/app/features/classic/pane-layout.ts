import { PANE_WIDTHS, Pane, WidthRange } from "./pane-store";

/** Abstand zwischen den Spalten und zum Rand, wie `--pane-gap` in `panes.css`. */
export const PANE_GAP = 8;
/** Darunter wird der Lesebereich zu eng; Liste und Mail wechseln sich dann ab. */
export const MIN_DETAIL_WIDTH = 480;

export interface PaneInput {
  /** Platz für alle Spalten; `null`, solange nicht gemessen ist. */
  total: number | null;
  sideHidden: boolean;
  sideWidth: number;
  listWidth: number;
}

export interface PaneLayout {
  /** Nur Platz für Liste oder Lesebereich. */
  narrow: boolean;
  side: number;
  list: number;
  /** Wie weit sich die Spalten jetzt ziehen lassen. */
  ranges: Record<Pane, WidthRange>;
}

/**
 * Verteilt den Platz auf Seitenleiste, Liste und Lesebereich. Wird es enger,
 * gibt zuerst die Liste nach; reicht auch ihre kleinste Breite nicht, zeigt
 * das Fenster nur noch Liste oder Lesebereich.
 */
export function layoutPanes({ total, sideHidden, sideWidth, listWidth }: PaneInput): PaneLayout {
  const side = sideHidden ? 0 : sideWidth;
  if (total === null) {
    return { narrow: false, side, list: listWidth, ranges: PANE_WIDTHS };
  }
  // Drei Abstände: zwischen den Spalten und zum rechten Rand.
  const free = total - 3 * PANE_GAP - MIN_DETAIL_WIDTH;
  const narrow = free - side < PANE_WIDTHS.list.min;
  // Ziehen an der Seitenleiste soll nicht mittendrin in die enge Ansicht springen.
  const sideRoom = narrow ? free + PANE_GAP : free - PANE_WIDTHS.list.min;
  const ranges = {
    side: limit(PANE_WIDTHS.side, sideRoom),
    list: limit(PANE_WIDTHS.list, free - side),
  };
  return { narrow, side, list: Math.min(listWidth, ranges.list.max), ranges };
}

function limit({ min, max }: WidthRange, room: number): WidthRange {
  return { min, max: Math.max(min, Math.min(max, room)) };
}
