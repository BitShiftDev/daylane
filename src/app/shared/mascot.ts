import { Directive, computed, inject, input } from "@angular/core";

import { ReducedMotion } from "./reduced-motion";

/**
 * Posen, die allein stehen können; `blinzelt` und `huepft` sind nur Bilder einer Schleife.
 * Wofür welche gedacht ist, steht in `docs/maskottchen/README.md`.
 */
export type MascotPose =
  "ruhig" | "freude" | "schaut" | "denkt" | "staunt" | "traurig" | "schlaeft" | "winkt";

/** `small` für Meldungen und leere Bereiche, `large` für große Flächen wie die Startseite. */
export type MascotVariant = "small" | "large";

/** Ganze Vielfache des Rasters, damit alle Pixel gleich groß bleiben. */
export type MascotScale = 1 | 2 | 3;

/** Raster der beiden Fassungen in `tools/mascot/draw.py`, mit Kontur. */
const GRID = {
  small: { width: 30, height: 23, file: "dayli" },
  large: { width: 48, height: 51, file: "dayli-gross" },
} as const;

const ANIMATED: ReadonlySet<MascotPose> = new Set(["ruhig", "freude", "denkt", "schlaeft", "winkt"]);

/**
 * Dayli, das Maskottchen: `<img dlMascot="staunt" />`. Sie ist Schmuck; was sie
 * zeigt, sagt der Text daneben. Jede Stelle muss deshalb ohne sie verständlich
 * sein. Noch ist sie nirgends in der Oberfläche eingebaut.
 */
@Directive({
  selector: "img[dlMascot]",
  host: {
    style: "flex: none; image-rendering: pixelated",
    alt: "",
    draggable: "false",
    "[attr.src]": "src()",
    "[attr.width]": "grid().width * scale()",
    "[attr.height]": "grid().height * scale()",
  },
})
export class Mascot {
  private readonly reducedMotion = inject(ReducedMotion);

  readonly dlMascot = input.required<MascotPose>();
  readonly variant = input<MascotVariant>("small");
  readonly scale = input<MascotScale>(2);
  /** `false` in Meldungen: Bewegung am Rand lenkt von der Arbeit ab. */
  readonly animate = input(true);

  protected readonly grid = computed(() => GRID[this.variant()]);
  protected readonly src = computed(() => {
    const pose = this.dlMascot();
    const moves = this.animate() && ANIMATED.has(pose) && !this.reducedMotion.active();
    return `assets/mascot/${this.grid().file}-${pose}${moves ? "-animiert" : ""}.svg`;
  });
}
