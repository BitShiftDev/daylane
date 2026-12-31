import { Component, computed, inject, resource, signal } from "@angular/core";

import { Icon } from "../../shared/icons/icon";
import { StepFocus } from "../../shared/step-focus";
import { texts } from "../../texts/texts";
import { RuleBackup } from "../rules/rule-backup";
import { RulesApi } from "../rules/rules-api";
import type { SignedInAccount } from "./account-api";
import { AccountMark } from "./account-mark";
import { AccountOverview } from "./account-overview";
import { AddMailbox } from "./add-mailbox";
import { GoogleButton } from "./google-button";
import { MailboxRow } from "./mailbox-row";
import { OwnRegistrationForm } from "./own-registration";
import { SessionStore } from "./session-store";

/**
 * Alle angemeldeten Konten: jedes einzeln abmelden oder erneut anmelden, seine
 * geteilten Postfächer verwalten, und weitere hinzufügen.
 */
@Component({
  selector: "app-account-list",
  imports: [
    AccountMark,
    AddMailbox,
    GoogleButton,
    Icon,
    MailboxRow,
    OwnRegistrationForm,
    RuleBackup,
    StepFocus,
  ],
  templateUrl: "./account-list.html",
  styleUrl: "./account-list.css",
})
export class AccountList {
  protected readonly t = texts.accounts;
  protected readonly googleProblem = texts.signIn.googleProblem;
  protected readonly cancel = texts.common.cancel;
  protected readonly signInAgain = texts.common.signInAgain;
  protected readonly session = inject(SessionStore);
  protected readonly overview = inject(AccountOverview);
  private readonly rulesApi = inject(RulesApi);

  /** Mehr als ein angemeldetes Konto; geteilte Postfächer zählen nicht. */
  protected readonly several = computed(() => this.session.ownAccounts().length > 1);

  protected readonly status = computed(() =>
    this.session.status.hasValue() ? this.session.status.value() : null,
  );

  /** Konto, bei dem die Rückfrage vor dem Abmelden offen ist; sie nennt, was dabei verschwindet. */
  protected readonly leaving = signal<string | null>(null);

  private readonly rules = resource({
    params: () => this.leaving() ?? undefined,
    loader: ({ params: accountId }) => this.rulesApi.rules(accountId),
  });

  /** Das Konto, das gerade geht, hat Regeln; sie stehen nur hier. */
  protected hasRules(): boolean {
    return this.rules.hasValue() && this.rules.value().length > 0;
  }

  /** Termine, die es nur hier gibt; auch ein ausgeschalteter Kalender behält sie. */
  protected hasLocalEvents({ localCalendar }: SignedInAccount): boolean {
    return localCalendar !== null && (localCalendar.on || localCalendar.hasEvents);
  }

  protected async signOut(accountId: string): Promise<void> {
    this.leaving.set(null);
    await this.session.signOut(accountId);
  }
}
