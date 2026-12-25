import { Service, effect, inject, signal } from "@angular/core";

import { CommandError, toCommandError } from "../../shared/command-error";
import { MascotSwitch } from "../../shared/mascot";
import { browserStorage, clearLegacy, importLegacy } from "./legacy-settings";
import { DEFAULT_SETTINGS, Settings, SettingsApi, SetupInfo } from "./settings-api";

/**
 * Einstellungen der App aus `settings.json`. Bis `load` fertig ist (das
 * erledigt `provideAppInitializer` vor dem Start), gelten die Vorgaben.
 * Änderungen wirken sofort und werden der Reihe nach gespeichert.
 */
@Service()
export class SettingsStore {
  private readonly api = inject(SettingsApi);

  private readonly state = signal<Settings>(DEFAULT_SETTINGS);
  readonly settings = this.state.asReadonly();

  private readonly setupState = signal<SetupInfo | null>(null);
  /** Wie die Anmeldung eingerichtet ist; `null`, bis die Datei gelesen ist. */
  readonly setup = this.setupState.asReadonly();

  private readonly problemState = signal<string | null>(null);
  /** Warum die Datei beim Start nicht gelesen werden konnte. */
  readonly problem = this.problemState.asReadonly();

  private readonly errorState = signal<CommandError | null>(null);
  /** Warum das Lesen oder das letzte Speichern fehlschlug. */
  readonly error = this.errorState.asReadonly();

  /** Speichervorgänge hintereinander, damit kein älterer Stand einen neueren überholt. */
  private saving: Promise<void> = Promise.resolve();

  constructor() {
    effect(() => applyTheme(this.state().general.theme));
    effect(() => applyLayout(this.state().general.layout));
    const mascot = inject(MascotSwitch);
    effect(() => mascot.shown.set(this.state().general.showMascot));
  }

  /**
   * Liest die Einstellungen. Gibt es noch keine Datei, werden die alten Werte
   * aus dem `localStorage` einmalig übernommen und gespeichert. Fehler halten
   * den Start nicht auf; dann gelten die Vorgaben.
   */
  async load(): Promise<void> {
    try {
      const loaded = await this.api.settings();
      this.setupState.set(loaded.setup);
      this.problemState.set(loaded.problem);
      if (!loaded.fresh) {
        this.state.set(loaded.settings);
        return;
      }
      const storage = browserStorage();
      const imported = importLegacy(loaded.settings, storage);
      this.state.set(imported);
      await this.save(imported);
      if (!this.errorState()) {
        clearLegacy(storage);
      }
    } catch (error) {
      this.errorState.set(toCommandError(error));
    }
  }

  /** Ändert Felder eines Abschnitts; wirkt sofort, gespeichert wird im Hintergrund. */
  update<K extends keyof Settings>(section: K, patch: Partial<Settings[K]>): void {
    const current = this.state();
    const merged = { ...current[section], ...patch };
    const changed = (Object.keys(patch) as (keyof Settings[K])[]).some(
      (key) => !sameValue(current[section][key], merged[key]),
    );
    if (!changed) {
      return;
    }
    const next = { ...current, [section]: merged };
    this.state.set(next);
    void this.save(next);
  }

  /** Stellt Felder wieder zurück, deren Änderung sich nicht speichern ließ; die Datei kennt noch den alten Wert. */
  takeBack<K extends keyof Settings>(section: K, before: Partial<Settings[K]>): void {
    this.state.update((s) => ({ ...s, [section]: { ...s[section], ...before } }));
  }

  /** Fertig, sobald alles bisher Geänderte gespeichert ist; ob es klappte, sagt `error`. */
  saved(): Promise<void> {
    return this.saving;
  }

  dismissError(): void {
    this.errorState.set(null);
  }

  private save(next: Settings): Promise<void> {
    this.saving = this.saving.then(async () => {
      try {
        const saved = await this.api.update(next);
        this.errorState.set(null);
        this.problemState.set(null);
        // Nur übernehmen, wenn inzwischen nichts Neueres eingestellt wurde.
        if (this.state() === next) {
          this.state.set(saved);
        }
      } catch (error) {
        this.errorState.set(toCommandError(error));
      }
    });
    return this.saving;
  }
}

function sameValue(a: unknown, b: unknown): boolean {
  return a === b || JSON.stringify(a) === JSON.stringify(b);
}

/**
 * Setzt das Farbschema der Seite. Die Farben folgen `light-dark()` in
 * `colors.css`; ohne Vorgabe entscheidet das System.
 */
function applyTheme(theme: Settings["general"]["theme"]): void {
  const root = globalThis.document?.documentElement;
  if (root) {
    root.style.colorScheme = theme === "system" ? "" : theme;
  }
}

/** Merkt die Oberfläche an der Seite vor; Schrift und Formen dazu stehen in `lane-theme.css`. */
function applyLayout(layout: Settings["general"]["layout"]): void {
  const root = globalThis.document?.documentElement;
  if (root) {
    root.dataset["layout"] = layout;
  }
}
