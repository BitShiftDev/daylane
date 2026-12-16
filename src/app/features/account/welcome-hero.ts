import { Component } from "@angular/core";

import { Icon } from "../../shared/icons/icon";

/** Markenbereich der Startseite: Logo, Claim und was Daylane kann. */
@Component({
  selector: "app-welcome-hero",
  imports: [Icon],
  templateUrl: "./welcome-hero.html",
  styleUrl: "./welcome-hero.css",
})
export class WelcomeHero {}
