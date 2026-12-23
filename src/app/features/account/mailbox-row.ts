import { Component, inject, input, resource, signal } from "@angular/core";

import { Icon } from "../../shared/icons/icon";
import { StepFocus } from "../../shared/step-focus";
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
  readonly account = input.required<SignedInAccount>();

  protected readonly session = inject(SessionStore);
  protected readonly overview = inject(AccountOverview);
  private readonly rulesApi = inject(RulesApi);

  protected readonly switches: readonly Switch[] = [
    { key: "notify", label: "Neue Mails melden" },
    { key: "markRead", label: "Beim Öffnen als gelesen markieren" },
    { key: "rules", label: "Regeln anwenden" },
    { key: "joint", label: "Unter „Alle Konten“ mit anzeigen" },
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
