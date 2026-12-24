import { Component, computed, inject } from "@angular/core";

import { Icon } from "../../shared/icons/icon";
import { texts } from "../../texts/texts";
import { SettingsStore } from "../settings/settings-store";

/**
 * Markenbereich der Startseite: Logo, Claim und was Daylane kann, in den Farben
 * der gewählten Oberfläche.
 */
@Component({
  selector: "app-welcome-hero",
  imports: [Icon],
  templateUrl: "./welcome-hero.html",
  styleUrl: "./welcome-hero.css",
  host: { role: "banner" },
})
export class WelcomeHero {
  protected readonly t = texts.signIn.hero;
  private readonly settings = inject(SettingsStore);
  protected readonly lane = computed(() => this.settings.settings().general.layout === "lane");
}
