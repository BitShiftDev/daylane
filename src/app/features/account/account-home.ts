import { Component, inject } from "@angular/core";

import { InboxList } from "../mail/inbox-list";
import { CommandError } from "./account-api";
import { SessionStore } from "./session-store";

/** Startseite für Phase 0: Anmeldung, Abruf des Posteingangs, Abmeldung. */
@Component({
  selector: "app-account-home",
  imports: [InboxList],
  templateUrl: "./account-home.html",
  styleUrl: "./account-home.css",
})
export class AccountHome {
  protected readonly store = inject(SessionStore);

  protected readonly configExample = JSON.stringify(
    { clientId: "00000000-0000-0000-0000-000000000000", tenant: "common" },
    null,
    2,
  );

  protected errorText(error: CommandError): string {
    switch (error.kind) {
      case "reauthRequired":
        return "Die Anmeldung ist abgelaufen. Bitte melde dich erneut an.";
      case "network":
        return `Keine Verbindung zu Microsoft: ${error.message}`;
      default:
        return error.message;
    }
  }
}
