import { Component, inject } from "@angular/core";

import { EmptyState, EmptyView } from "../../shared/empty-state";
import { UnsavedQuestionDialog } from "../../shared/unsaved-question";
import { texts } from "../../texts/texts";
import { Workspace } from "../workspace/workspace";
import { MailSignInDialog } from "./mail-sign-in";
import { SessionNotice } from "./session-notice";
import { SessionStore } from "./session-store";
import { Welcome } from "./welcome";

/** Startseite: Einrichtung und Anmeldung, danach Mail und Kalender. */
@Component({
  selector: "app-account-home",
  imports: [EmptyState, MailSignInDialog, SessionNotice, UnsavedQuestionDialog, Welcome, Workspace],
  templateUrl: "./account-home.html",
  styleUrl: "./account-home.css",
})
export class AccountHome {
  protected readonly unreadable: EmptyView = {
    icon: "question",
    pose: "traurig",
    title: texts.signIn.statusUnreadable,
  };
  protected readonly store = inject(SessionStore);
}
