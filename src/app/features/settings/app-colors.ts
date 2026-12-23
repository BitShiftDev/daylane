import { Service, computed, effect, inject, signal } from "@angular/core";

import { COLOR_ROLES, DEFAULT_PALETTES, Palette, RoleId, Scheme, palette } from "./color-roles";
import type { CustomColors } from "./settings-api";
import { SettingsStore } from "./settings-store";

/**
 * Farben der App: die Vorgaben aus `colors.css`, überschrieben von den eigenen
 * aus den Einstellungen. Eigene setzt der Dienst als Variablen an die Seite;
 * damit gelten sie in beiden Oberflächen. `palettes` braucht nur, was CSS
 * nicht erreicht, etwa der Mailtext im iframe.
 */
@Service()
export class AppColors {
  private readonly settings = inject(SettingsStore);

  /** Farbe, die im Farbwähler gerade ausprobiert wird; noch nicht gespeichert. */
  private readonly trial = signal<{ scheme: Scheme; role: RoleId; color: string } | null>(null);

  /** Eigene Farben je Design, samt der gerade ausprobierten. */
  readonly custom = computed<Record<Scheme, CustomColors>>(() => {
    const { light, dark } = this.settings.settings().colors;
    const trial = this.trial();
    const own = { light, dark };
    return trial ? { ...own, [trial.scheme]: { ...own[trial.scheme], [trial.role]: trial.color } } : own;
  });

  /** Geltende Farbe jeder Rolle, je Design. */
  readonly palettes = computed<Record<Scheme, Palette>>(() => {
    const { light, dark } = this.custom();
    return { light: palette("light", light), dark: palette("dark", dark) };
  });

  constructor() {
    effect(() => applyColors(this.palettes()));
  }

  /** Zeigt eine Farbe, ohne sie zu speichern. `null` nimmt sie zurück. */
  try(scheme: Scheme, role: RoleId, color: string | null): void {
    this.trial.set(color === null ? null : { scheme, role, color });
  }

  /** Speichert eigene Farben; `null` und die Vorgabe selbst nehmen den Eintrag heraus. */
  set(scheme: Scheme, colors: Partial<Record<RoleId, string | null>>): void {
    const next: Record<string, string> = { ...this.settings.settings().colors[scheme] };
    for (const [role, color] of Object.entries(colors) as [RoleId, string | null][]) {
      if (color === null || color === DEFAULT_PALETTES[scheme][role]) {
        delete next[role];
      } else {
        next[role] = color;
      }
    }
    this.replace(scheme, next);
  }

  /** Ersetzt alle eigenen Farben eines Designs; ohne `colors` gelten wieder die Vorgaben. */
  replace(scheme: Scheme, colors: CustomColors = {}): void {
    this.trial.set(null);
    this.settings.update("colors", { [scheme]: colors });
  }
}

/** Überschreibt die Rollen, die von `colors.css` abweichen, an der Seite selbst. */
function applyColors({ light, dark }: Record<Scheme, Palette>): void {
  const style = globalThis.document?.documentElement.style;
  for (const { id } of COLOR_ROLES) {
    if (light[id] === DEFAULT_PALETTES.light[id] && dark[id] === DEFAULT_PALETTES.dark[id]) {
      style?.removeProperty(`--${id}`);
    } else {
      style?.setProperty(`--${id}`, `light-dark(${light[id]}, ${dark[id]})`);
    }
  }
}
