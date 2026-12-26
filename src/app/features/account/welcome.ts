import { Component, inject, input } from "@angular/core";

import { Icon } from "../../shared/icons/icon";
import { Mascot, MascotSwitch } from "../../shared/mascot";
import { texts } from "../../texts/texts";
import { AuthStatus } from "./account-api";
import { OwnRegistrationForm } from "./own-registration";
import { SessionStore } from "./session-store";
import { WelcomeHero } from "./welcome-hero";
import { WelcomeLanguage } from "./welcome-language";

/** Startseite ohne Konto: Einrichtung der Client-ID oder Anmeldung. */
@Component({
  selector: "app-welcome",
  imports: [Icon, Mascot, OwnRegistrationForm, WelcomeHero, WelcomeLanguage],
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

  protected readonly configExample = JSON.stringify(
    { clientId: "00000000-0000-0000-0000-000000000000", tenant: "common" },
    null,
    2,
  );
}
