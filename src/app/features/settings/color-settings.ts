import { NgTemplateOutlet } from "@angular/common";
import { Component, DestroyRef, computed, inject, linkedSignal } from "@angular/core";

import { Icon } from "../../shared/icons/icon";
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

const SCHEMES = [
  { value: "light", label: "Hell", icon: "sun" },
  { value: "dark", label: "Dunkel", icon: "moon" },
] as const;

const RATIO = new Intl.NumberFormat("de", { minimumFractionDigits: 1, maximumFractionDigits: 1 });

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
  protected readonly colors = inject(AppColors);
  protected readonly appearance = inject(ColorScheme);

  protected readonly schemes = SCHEMES;
  protected readonly mainRoles = MAIN_ROLES;
  protected readonly moreRoles = MORE_ROLES;
  protected readonly defaults = DEFAULT_VARIABLES;

  /** Design, dessen Farben gerade zu bearbeiten sind; zuerst das sichtbare. */
  protected readonly scheme = linkedSignal<Scheme>(() => (this.appearance.dark() ? "dark" : "light"));

  protected readonly palette = computed(() => this.colors.palettes()[this.scheme()]);

  protected readonly anyChanged = computed(() => COLOR_ROLES.some(({ id }) => this.isChanged(id)));

  protected readonly problems = computed(() =>
    contrastProblems(this.scheme(), this.palette()).map((problem) => {
      const names = `„${labelOf(problem.text)}“ auf „${labelOf(problem.on)}“`;
      return { ...problem, names, message: `${names}: ${RATIO.format(problem.ratio)} : 1` };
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
  return COLOR_ROLES.find(({ id }) => id === role)?.label ?? "Himmel der Zeitspur";
}
