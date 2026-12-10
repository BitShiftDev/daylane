import { Component, inject } from "@angular/core";

import { describeError } from "../../shared/command-error";
import { MailShell } from "../mail/mail-shell";
import { SessionStore } from "./session-store";

/** Startseite: Einrichtung und Anmeldung, danach die Mailansicht. */
@Component({
  selector: "app-account-home",
  imports: [MailShell],
  templateUrl: "./account-home.html",
  styleUrl: "./account-home.css",
})
export class AccountHome {
  protected readonly store = inject(SessionStore);

  protected readonly describeError = describeError;

  protected readonly configExample = JSON.stringify(
    { clientId: "00000000-0000-0000-0000-000000000000", tenant: "common" },
    null,
    2,
  );
}
