import { Service, computed, inject, signal } from "@angular/core";

import { DEFAULT_SETTINGS } from "../settings/settings-api";
import { SettingsStore } from "../settings/settings-store";

/** Spalten mit einstellbarer Breite: Seitenleiste und Liste. */
export type Pane = "side" | "list";

export interface WidthRange {
  min: number;
  max: number;
}

/** Erlaubte Breiten in Pixeln, gleich denen in `src-tauri/src/settings.rs`. */
export const PANE_WIDTHS: Record<Pane, WidthRange> = {
  side: { min: 180, max: 360 },
  list: { min: 280, max: 560 },
};

/**
 * Spalten der klassischen Oberfläche, gemeinsam für Mail, Kalender und
 * Kontakte: Breiten und ob die Seitenleiste ausgeblendet ist. Beim Ziehen
 * gilt die neue Breite sofort, gespeichert wird sie erst beim Loslassen.
 */
@Service()
export class PaneStore {
  private readonly settings = inject(SettingsStore);

  /** Breite während des Ziehens. */
  private readonly dragged = signal<{ pane: Pane; width: number } | null>(null);

  readonly sideHidden = computed(() => this.settings.settings().classic.sideHidden);
  readonly sideWidth = computed(() => this.width("side"));
  readonly listWidth = computed(() => this.width("list"));

  toggleSide(): void {
    this.settings.update("classic", { sideHidden: !this.sideHidden() });
  }

  drag(pane: Pane, width: number): void {
    this.dragged.set({ pane, width });
  }

  /** Beendet das Ziehen ohne zu speichern. */
  cancelDrag(): void {
    this.dragged.set(null);
  }

  /** Übernimmt die gezogene Breite. */
  commitDrag(): void {
    const dragged = this.dragged();
    this.dragged.set(null);
    if (dragged) {
      this.save(dragged.pane, dragged.width);
    }
  }

  save(pane: Pane, width: number): void {
    const value = Math.round(width);
    this.settings.update("classic", pane === "side" ? { sideWidth: value } : { listWidth: value });
  }

  /** Zurück zur Vorgabe. */
  reset(pane: Pane): void {
    const { sideWidth, listWidth } = DEFAULT_SETTINGS.classic;
    this.save(pane, pane === "side" ? sideWidth : listWidth);
  }

  private width(pane: Pane): number {
    const dragged = this.dragged();
    if (dragged?.pane === pane) {
      return dragged.width;
    }
    const { sideWidth, listWidth } = this.settings.settings().classic;
    return pane === "side" ? sideWidth : listWidth;
  }
}
