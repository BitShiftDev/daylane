import { Service, computed, inject, signal } from "@angular/core";

import { SettingsStore } from "./settings-store";

const DARK_QUERY = "(prefers-color-scheme: dark)";

/**
 * Ob die App gerade dunkel aussieht: nach der Einstellung „Design“, bei
 * „System“ nach dem Desktop. Die Farben der App folgen `light-dark()` von
 * selbst; das brauchen nur Teile, die CSS nicht erreicht, etwa der Mailtext
 * im iframe.
 */
@Service()
export class ColorScheme {
  private readonly settings = inject(SettingsStore);

  private readonly systemDark = signal(false);

  readonly dark = computed(() => {
    const theme = this.settings.settings().general.theme;
    return theme === "system" ? this.systemDark() : theme === "dark";
  });

  constructor() {
    // jsdom (Tests) kennt kein `matchMedia`.
    const query = globalThis.matchMedia?.(DARK_QUERY);
    if (query) {
      this.systemDark.set(query.matches);
      query.addEventListener("change", (event) => this.systemDark.set(event.matches));
    }
  }
}
