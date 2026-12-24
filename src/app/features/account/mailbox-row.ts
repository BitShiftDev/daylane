import { Component, inject, input, resource, signal } from "@angular/core";

import { Icon } from "../../shared/icons/icon";
import { StepFocus } from "../../shared/step-focus";
import { texts } from "../../texts/texts";
import { RuleBackup } from "../rules/rule-backup";
import { RulesApi } from "../rules/rules-api";
import type { MailboxOptions, SignedInAccount } from "./account-api";
import { AccountMark } from "./account-mark";
import { AccountOverview } from "./account-overview";
import { SessionStore } from "./session-store";

interface Switch {
  key: keyof MailboxOptions;
  label: string;
}

/** Ein geteiltes Postfach unter seinem Konto: was Daylane darin von selbst tut, und „Entfernen“. */
@Component({
  selector: "app-mailbox-row",
  imports: [AccountMark, Icon, RuleBackup, StepFocus],
  templateUrl: "./mailbox-row.html",
  styleUrl: "./account-list.css",
  host: { role: "listitem" },
})
export class MailboxRow {
  protected readonly t = texts.accounts.mailboxes;
  protected readonly sharedMailbox = texts.accounts.sharedMailbox;
  protected readonly backUpRules = texts.accounts.backUpRules;
  protected readonly cancel = texts.common.cancel;

  readonly account = input.required<SignedInAccount>();

  protected readonly session = inject(SessionStore);
  protected readonly overview = inject(AccountOverview);
  private readonly rulesApi = inject(RulesApi);

  protected readonly switches: readonly Switch[] = [
    { key: "notify", label: this.t.notify },
    { key: "markRead", label: this.t.markRead },
    { key: "rules", label: this.t.rules },
    { key: "joint", label: this.t.joint },
  ];

  /** Die Rückfrage vor dem Entfernen ist offen. */
  protected readonly leaving = signal(false);

  private readonly rules = resource({
    params: () => (this.leaving() ? this.account().id : undefined),
    loader: ({ params: accountId }) => this.rulesApi.rules(accountId),
  });

  protected hasRules(): boolean {
    return this.rules.hasValue() && this.rules.value().length > 0;
  }

  protected async set(key: keyof MailboxOptions, on: boolean): Promise<void> {
    await this.session.setMailboxOptions(this.account().id, { [key]: on });
  }

  protected async remove(): Promise<void> {
    this.leaving.set(false);
    await this.session.signOut(this.account().id);
  }
}
