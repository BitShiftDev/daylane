import { Component, inject } from "@angular/core";

import { describeError } from "../../shared/command-error";
import { Workspace } from "../workspace/workspace";
import { SessionStore } from "./session-store";
import { Welcome } from "./welcome";

/** Startseite: Einrichtung und Anmeldung, danach Mail und Kalender. */
@Component({
  selector: "app-account-home",
  imports: [Welcome, Workspace],
  templateUrl: "./account-home.html",
  styleUrl: "./account-home.css",
})
export class AccountHome {
  protected readonly store = inject(SessionStore);

  protected readonly describeError = describeError;
}
