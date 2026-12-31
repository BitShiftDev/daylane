import { Component, computed, inject, input } from "@angular/core";

import { Icon } from "../../shared/icons/icon";
import { Mascot, MascotSwitch } from "../../shared/mascot";
import { texts } from "../../texts/texts";
import { AuthStatus } from "./account-api";
import { GoogleButton } from "./google-button";
import { OwnRegistrationForm } from "./own-registration";
import { SessionStore } from "./session-store";
import { WelcomeHero } from "./welcome-hero";
import { WelcomeLanguage } from "./welcome-language";

/** Startseite ohne Konto: Anmeldung bei allem, was eingerichtet ist, sonst wie man es einrichtet. */
@Component({
  selector: "app-welcome",
  imports: [GoogleButton, Icon, Mascot, OwnRegistrationForm, WelcomeHero, WelcomeLanguage],
  templateUrl: "./welcome.html",
  styleUrl: "./welcome.css",
})
export class Welcome {
  protected readonly t = texts.signIn;
  protected readonly mailSignIn = texts.accounts.mailSignIn;
  protected readonly cancel = texts.common.cancel;
  protected readonly store = inject(SessionStore);
  protected readonly mascot = inject(MascotSwitch);

  readonly status = input.required<AuthStatus>();

  /** Wo man sich im Browser anmelden kann; `null`, wenn nichts eingerichtet ist. */
  protected readonly offer = computed<"microsoft" | "google" | "both" | null>(() => {
    const { configured, googleConfigured } = this.status();
    if (configured) {
      return googleConfigured ? "both" : "microsoft";
    }
    return googleConfigured ? "google" : null;
  });
  /** Liegt es an etwas, das beide betrifft, steht der Grund schon bei Microsoft. */
  protected readonly googleProblem = computed(() => {
    const { problem, googleProblem } = this.status();
    return googleProblem !== problem ? googleProblem : null;
  });

  protected readonly configExample = JSON.stringify(
    { clientId: "00000000-0000-0000-0000-000000000000", tenant: "common" },
    null,
    2,
  );
}
