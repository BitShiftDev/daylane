import { Component, computed, inject } from "@angular/core";

import { Icon } from "../../shared/icons/icon";
import { Mascot, MascotSwitch } from "../../shared/mascot";
import { texts } from "../../texts/texts";
import { SettingsStore } from "../settings/settings-store";
import { SessionStore } from "./session-store";

/**
 * Markenbereich der Startseite: Logo, Claim, die Tagesspur mit Dayli und was
 * Daylane kann. Von der gewählten Oberfläche hängt nur ab, ob es „Personen“ oder „Kontakte“ heißt.
 */
@Component({
  selector: "app-welcome-hero",
  imports: [Icon, Mascot],
  templateUrl: "./welcome-hero.html",
  styleUrl: "./welcome-hero.css",
  host: { role: "banner" },
})
export class WelcomeHero {
  protected readonly t = texts.signIn.hero;
  private readonly settings = inject(SettingsStore);
  private readonly session = inject(SessionStore);
  private readonly mascot = inject(MascotSwitch);
  protected readonly lane = computed(() => this.settings.settings().general.layout === "lane");
  /** Dayli winkt. Läuft die Anmeldung, wartet sie neben dem Text dazu; war sie gescheitert, bleibt sie weg. */
  protected readonly greets = computed(
    () => this.mascot.shown() && this.session.busy() !== "signingIn" && !this.session.error(),
  );
}
