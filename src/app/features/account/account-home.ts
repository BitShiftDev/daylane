import { Component, inject } from "@angular/core";

import { describeError } from "../../shared/command-error";
import { Workspace } from "../workspace/workspace";
import { SessionStore } from "./session-store";

/** Startseite: Einrichtung und Anmeldung, danach Mail und Kalender. */
@Component({
  selector: "app-account-home",
  imports: [Workspace],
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
