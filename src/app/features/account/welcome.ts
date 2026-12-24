import { Component, computed, inject, input } from "@angular/core";

import { Icon } from "../../shared/icons/icon";
import { Mascot, MascotPose } from "../../shared/mascot";
import { AuthStatus } from "./account-api";
import { OwnRegistrationForm } from "./own-registration";
import { SessionStore } from "./session-store";
import { WelcomeHero } from "./welcome-hero";

/** Startseite ohne Konto: Einrichtung der Client-ID oder Anmeldung. */
@Component({
  selector: "app-welcome",
  imports: [Icon, Mascot, OwnRegistrationForm, WelcomeHero],
  templateUrl: "./welcome.html",
  styleUrl: "./welcome.css",
})
export class Welcome {
  protected readonly store = inject(SessionStore);

  readonly status = input.required<AuthStatus>();

  /** Dayli begrüßt, wartet mit auf Microsoft oder zeigt, dass etwas nicht stimmt. */
  protected readonly pose = computed<MascotPose>(() => {
    if (this.store.busy() === "signingIn") {
      return "denkt";
    }
    return this.status().problem ? "traurig" : "winkt";
  });

  protected readonly configExample = JSON.stringify(
    { clientId: "00000000-0000-0000-0000-000000000000", tenant: "common" },
    null,
    2,
  );
}
