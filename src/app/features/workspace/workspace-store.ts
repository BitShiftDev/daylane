import { Service, signal } from "@angular/core";

/** Bereiche der App, zwischen denen die Leiste links umschaltet. */
export type Area = "mail" | "calendar" | "contacts";

const AREAS: readonly Area[] = ["mail", "calendar", "contacts"];

/** Zuletzt gewählter Bereich; gemerkt im `localStorage`. */
export const AREA_STORAGE_KEY = "daylane.area";

/** Welcher Bereich offen ist; Bereiche wechseln auch untereinander (Kontakt → neue Mail). */
@Service()
export class WorkspaceStore {
  private readonly areaState = signal<Area>(readArea());
  readonly area = this.areaState.asReadonly();

  select(area: Area): void {
    this.areaState.set(area);
    try {
      localStorage.setItem(AREA_STORAGE_KEY, area);
    } catch {
      // Ohne Speicher gilt die Wahl nur bis zum Neustart.
    }
  }
}

function readArea(): Area {
  try {
    const stored = localStorage.getItem(AREA_STORAGE_KEY);
    return AREAS.find((a) => a === stored) ?? "mail";
  } catch {
    return "mail";
  }
}
