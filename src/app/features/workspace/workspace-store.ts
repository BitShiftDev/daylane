import { Service, inject, signal } from "@angular/core";

import { WorkArea } from "../settings/settings-api";
import { SettingsStore } from "../settings/settings-store";

/** Bereiche der App, zwischen denen die Leiste links umschaltet. */
export type Area = WorkArea | "settings";

/**
 * Welcher Bereich offen ist; Bereiche wechseln auch untereinander (Kontakt →
 * neue Mail). Mail, Kalender und Kontakte merken sich die Einstellungen als
 * zuletzt genutzten Bereich, die Einstellungsseite nicht.
 */
@Service()
export class WorkspaceStore {
  private readonly settings = inject(SettingsStore);

  private readonly areaState = signal<Area>(this.startArea());
  readonly area = this.areaState.asReadonly();

  private readonly settingsRequestState = signal<{ section: string } | null>(null);
  /** Abschnitt, mit dem die Einstellungen aufgehen sollen; `null` für den ersten. */
  readonly settingsRequest = this.settingsRequestState.asReadonly();

  /** Öffnet die Einstellungen bei einem Abschnitt (ID wie in `settings-page.ts`). */
  openSettings(section: string): void {
    this.areaState.set("settings");
    this.settingsRequestState.set({ section });
  }

  select(area: Area): void {
    if (area !== this.areaState()) {
      this.settingsRequestState.set(null);
    }
    this.areaState.set(area);
    if (area !== "settings") {
      this.settings.update("general", { lastArea: area });
    }
  }

  private startArea(): WorkArea {
    const { startArea, lastArea } = this.settings.settings().general;
    return startArea === "last" ? lastArea : startArea;
  }
}
