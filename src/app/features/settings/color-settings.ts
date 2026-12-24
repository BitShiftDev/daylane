import { NgTemplateOutlet } from "@angular/common";
import { Component, DestroyRef, computed, inject, linkedSignal } from "@angular/core";

import { MIN_CONTRAST } from "../../shared/contrast";
import { Icon } from "../../shared/icons/icon";
import { formatNumber } from "../../texts/format";
import { texts } from "../../texts/texts";
import { AppColors } from "./app-colors";
import { ColorField } from "./color-field";
import {
  COLOR_ROLES,
  ContrastProblem,
  DEFAULT_PALETTES,
  MAIN_ROLES,
  MORE_ROLES,
  RoleId,
  Scheme,
  contrastProblems,
} from "./color-roles";
import { ColorScheme } from "./color-scheme";
import type { CustomColors } from "./settings-api";

/** Kontrastverhältnis mit einer Stelle hinter dem Komma. */
function formatRatio(ratio: number): string {
  return formatNumber(ratio, { minimumFractionDigits: 1, maximumFractionDigits: 1 });
}

/** Vorgaben aller Rollen als Variablen, für Teile, die eigenen Farben nicht folgen sollen. */
const DEFAULT_VARIABLES: Record<string, string> = Object.fromEntries(
  COLOR_ROLES.map(({ id }) => [
    `--${id}`,
    `light-dark(${DEFAULT_PALETTES.light[id]}, ${DEFAULT_PALETTES.dark[id]})`,
  ]),
);

/** Eigene Farben je Farbrolle, getrennt für das helle und das dunkle Design. */
@Component({
  selector: "app-color-settings",
  imports: [ColorField, Icon, NgTemplateOutlet],
  templateUrl: "./color-settings.html",
  styleUrl: "./color-settings.css",
})
export class ColorSettings {
  protected readonly t = texts.settings.colors;
  protected readonly undo = texts.common.undo;
  protected readonly lowContrast = this.t.lowContrast(formatRatio(MIN_CONTRAST));
  protected readonly colors = inject(AppColors);
  protected readonly appearance = inject(ColorScheme);

  protected readonly schemes = [
    { value: "light", label: this.t.light, icon: "sun" },
    { value: "dark", label: this.t.dark, icon: "moon" },
  ] as const;
  protected readonly mainRoles = MAIN_ROLES;
  protected readonly moreRoles = MORE_ROLES;
  protected readonly defaults = DEFAULT_VARIABLES;

  /** Design, dessen Farben gerade zu bearbeiten sind; zuerst das sichtbare. */
  protected readonly scheme = linkedSignal<Scheme>(() => (this.appearance.dark() ? "dark" : "light"));

  protected readonly palette = computed(() => this.colors.palettes()[this.scheme()]);

  protected readonly anyChanged = computed(() => COLOR_ROLES.some(({ id }) => this.isChanged(id)));

  protected readonly problems = computed(() =>
    contrastProblems(this.scheme(), this.palette()).map((problem) => {
      const [text, on] = [labelOf(problem.text), labelOf(problem.on)];
      return {
        ...problem,
        message: this.t.contrast(text, on, formatRatio(problem.ratio)),
        reset: this.t.useDefaultFor(text, on),
      };
    }),
  );

  /** Eigene Farben vor dem Zurücksetzen, bis jemand weiterarbeitet oder das Design wechselt. */
  protected readonly backup = linkedSignal<Scheme, CustomColors | null>({
    source: this.scheme,
    computation: () => null,
  });

  constructor() {
    // Eine nur ausprobierte Farbe gilt nicht über die Seite hinaus.
    inject(DestroyRef).onDestroy(() => this.colors.try(this.scheme(), "bg", null));
  }

  protected colorOf(role: RoleId): string {
    return this.palette()[role];
  }

  protected isChanged(role: RoleId): boolean {
    return this.palette()[role] !== DEFAULT_PALETTES[this.scheme()][role];
  }

  protected pick(role: RoleId, color: string | null): void {
    this.backup.set(null);
    this.colors.set(this.scheme(), { [role]: color });
  }

  protected resetProblem({ text, on }: ContrastProblem): void {
    this.backup.set(null);
    this.colors.set(this.scheme(), { [text]: null, ...(on && { [on]: null }) });
  }

  protected resetAll(): void {
    if (this.anyChanged()) {
      this.backup.set(this.colors.custom()[this.scheme()]);
      this.colors.replace(this.scheme());
    }
  }

  protected restore(): void {
    this.colors.replace(this.scheme(), this.backup() ?? {});
    this.backup.set(null);
  }
}

function labelOf(role: RoleId | null): string {
  return COLOR_ROLES.find(({ id }) => id === role)?.label ?? texts.settings.colors.sky;
}
