import { Service, computed, inject, linkedSignal, resource } from "@angular/core";

import { SessionStore } from "../account/session-store";
import { MailStore } from "../mail/mail-store";
import { SettingsStore } from "../settings/settings-store";
import { type RuleSuggestion, RulesApi } from "./rules-api";
import { RulesStore } from "./rules-store";

/** Der eine Vorschlag für eine Regel, den Daylane gerade hat. */
@Service()
export class RuleSuggestionStore {
  private readonly api = inject(RulesApi);
  private readonly mail = inject(MailStore);
  private readonly rules = inject(RulesStore);
  private readonly session = inject(SessionStore);
  private readonly settings = inject(SettingsStore);

  /** Unter „Alle Konten“ wartet ein Vorschlag, bis sein Konto für sich zu sehen ist. */
  private readonly enabled = computed(() => {
    if (this.session.joint() || !this.session.allows("rules")) {
      return false;
    }
    const mailbox = this.session.account()?.mailbox;
    return this.settings.settings().mail.suggestRules && (!mailbox || mailbox.rules);
  });

  /** Fragt nach jeder Änderung an Mails und Regeln neu. */
  private readonly loaded = resource({
    params: () => {
      const accountId = this.session.account()?.id;
      return accountId && this.enabled()
        ? { accountId, revision: this.mail.revision(), rules: this.rules.rules() }
        : undefined;
    },
    loader: ({ params }) => this.api.suggestion(params.accountId),
  });

  /** Bleibt beim Neuladen stehen, statt zu flackern. */
  private readonly current = linkedSignal<
    { accountId: string | undefined; value: RuleSuggestion | null | undefined },
    RuleSuggestion | null
  >({
    source: () => ({
      accountId: this.enabled() ? this.session.account()?.id : undefined,
      // Ein Vorschlag ist nie wichtig genug für eine Fehlermeldung.
      value: this.loaded.hasValue()
        ? this.loaded.value()
        : this.loaded.error()
          ? null
          : undefined,
    }),
    computation: ({ accountId, value }, previous) => {
      if (!accountId) {
        return null;
      }
      const kept = previous && previous.source.accountId === accountId ? previous.value : null;
      return value === undefined ? kept : value;
    },
  });
  readonly suggestion = this.current.asReadonly();

  /** Für diesen Absender kommt nie wieder ein Vorschlag. */
  async decline(suggestion: RuleSuggestion): Promise<void> {
    this.current.set(null);
    try {
      await this.api.declineSuggestion(this.session.requireAccountId(), suggestion.address);
    } finally {
      this.loaded.reload();
    }
  }

  turnOff(): void {
    this.settings.update("mail", { suggestRules: false });
  }
}
