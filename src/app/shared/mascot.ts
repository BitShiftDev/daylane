import { Directive, Service, computed, effect, inject, input, linkedSignal, signal } from "@angular/core";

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

/** Zeigt, dass etwas läuft, und bewegt sich deshalb, solange sie zu sehen ist. */
const WAITING: MascotPose = "denkt";

/** Danach steht jede andere Pose still: Was stundenlang offen ist, soll nicht so lange zappeln. */
export const MASCOT_MOTION_MS = 4000;

/**
 * Ob Dayli zu sehen ist, wie in den Einstellungen gewählt; `SettingsStore` trägt es ein.
 * Jede Stelle fragt selbst danach und zeigt sonst ihr Symbol oder nichts.
 */
@Service()
export class MascotSwitch {
  readonly shown = signal(true);
}

/**
 * Dayli, das Maskottchen: `<img dlMascot="staunt" />`. Sie ist Schmuck; was sie
 * zeigt, sagt der Text daneben. Jede Stelle muss deshalb ohne sie verständlich
 * sein. Bewegung endet von selbst, nur „denkt“ läuft weiter.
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

  /** Die Bewegung dieser Pose ist vorbei; eine neue Pose beginnt von vorn. */
  private readonly settled = linkedSignal({ source: this.dlMascot, computation: () => false });
  private readonly moves = computed(
    () =>
      this.animate() &&
      ANIMATED.has(this.dlMascot()) &&
      !this.settled() &&
      !this.reducedMotion.active(),
  );

  protected readonly grid = computed(() => GRID[this.variant()]);
  protected readonly src = computed(
    () => `assets/mascot/${this.grid().file}-${this.dlMascot()}${this.moves() ? "-animiert" : ""}.svg`,
  );

  constructor() {
    effect((onCleanup) => {
      if (this.moves() && this.dlMascot() !== WAITING) {
        const timer = setTimeout(() => this.settled.set(true), MASCOT_MOTION_MS);
        onCleanup(() => clearTimeout(timer));
      }
    });
  }
}
