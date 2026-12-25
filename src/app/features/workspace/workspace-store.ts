import { Service, computed, inject, signal } from "@angular/core";

import { CalendarAccount, ContactsAccount } from "../account/own-account";
import { SessionStore } from "../account/session-store";
import { WorkArea } from "../settings/settings-api";
import { SettingsStore } from "../settings/settings-store";

/** Bereiche der App, zwischen denen die Leiste links umschaltet. */
export type Area = WorkArea | "settings";

/** Merkt sich über ein Neuladen hinweg, welcher Abschnitt der Einstellungen offen war. */
const RESUME_KEY = "daylane.resumeSettings";

/** Liest den Abschnitt und vergisst ihn; er gilt nur für das eine Neuladen. */
function takeResumedSection(): string | null {
  try {
    const section = sessionStorage.getItem(RESUME_KEY);
    sessionStorage.removeItem(RESUME_KEY);
    return section;
  } catch {
    return null;
  }
}

/**
 * Welcher Bereich offen ist; Bereiche wechseln auch untereinander (Kontakt →
 * neue Mail). Mail, Kalender und Kontakte merken sich die Einstellungen als
 * zuletzt genutzten Bereich, die Einstellungsseite nicht.
 */
@Service()
export class WorkspaceStore {
  private readonly settings = inject(SettingsStore);
  private readonly session = inject(SessionStore);
  private readonly calendar = inject(CalendarAccount);
  private readonly contacts = inject(ContactsAccount);

  private readonly resumed = takeResumedSection();

  private readonly areaState = signal<Area>(this.resumed ? "settings" : this.startArea());
  /** Hat das gezeigte Konto den gewählten Bereich nicht, steht dort die Mail, bis wieder eines ihn hat. */
  readonly area = computed<Area>(() => (this.has(this.areaState()) ? this.areaState() : "mail"));

  private readonly settingsRequestState = signal<{ section: string } | null>(
    this.resumed ? { section: this.resumed } : null,
  );
  /** Abschnitt, mit dem die Einstellungen aufgehen sollen; `null` für den ersten. */
  readonly settingsRequest = this.settingsRequestState.asReadonly();

  /** Öffnet die Einstellungen bei einem Abschnitt (ID wie in `settings-page.ts`). */
  openSettings(section: string): void {
    this.areaState.set("settings");
    this.settingsRequestState.set({ section });
  }

  /** Beginnt nach dem nächsten Neuladen wieder in den Einstellungen bei diesem Abschnitt. */
  resumeInSettings(section: string): void {
    try {
      sessionStorage.setItem(RESUME_KEY, section);
    } catch {
      // Dann beginnt die Oberfläche wie bei jedem Start.
    }
  }

  /** Ob es den Bereich für das gezeigte Konto gibt; vor der Anmeldung steht das noch nicht fest. */
  has(area: Area): boolean {
    if (this.session.accountIds().length === 0) {
      return true;
    }
    switch (area) {
      case "calendar":
        return this.calendar.available();
      case "contacts":
        return this.contacts.available();
      default:
        return true;
    }
  }

  /** Ein Bereich, den das gezeigte Konto nicht hat, geht nicht auf. */
  select(area: Area): void {
    if (!this.has(area)) {
      return;
    }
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
