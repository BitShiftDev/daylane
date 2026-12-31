import { Service, computed, inject, linkedSignal } from "@angular/core";

import { SessionStore } from "../account/session-store";
import { trashedFolders } from "../mail/folder-tree";
import type { MessageSummary } from "../mail/mail-api";
import { MailStore } from "../mail/mail-store";
import type { RuleDraft } from "./rule-draft";
import {
  type RuleOffer,
  canMakeRule,
  draftFromMail,
  draftFromSuggestion,
  offersFromMail,
} from "./rule-from-mail";
import { type RuleSuggestion, RulesApi } from "./rules-api";

/** Womit das Fenster „Neue Regel“ über den Mails beginnt. */
export interface RuleStart {
  draft: RuleDraft;
  offers: readonly RuleOffer[];
}

/** Öffnet den Editor über den Mails, ausgefüllt aus einer Mail oder einem Vorschlag. */
@Service()
export class RuleStarter {
  private readonly api = inject(RulesApi);
  private readonly mail = inject(MailStore);
  private readonly session = inject(SessionStore);

  private readonly startState = linkedSignal<unknown, RuleStart | null>({
    source: () => this.session.view(),
    computation: () => null,
  });
  readonly start = this.startState.asReadonly();

  private readonly ownAddress = computed(() => this.session.account()?.email ?? null);

  /**
   * Regeln gelten für ein Konto; unter „Alle Konten“ gibt es sie nicht, und wo sich Mails
   * nur ansehen lassen, laufen sie nicht.
   */
  offeredFor(message: MessageSummary): boolean {
    return (
      !this.session.joint() &&
      this.session.changesMail(message.accountId) &&
      canMakeRule(message, this.ownAddress())
    );
  }

  async fromMail(message: MessageSummary): Promise<void> {
    const accountId = this.session.requireAccountId();
    const folderId =
      this.ownFolder(message) ?? (await this.usualFolder(accountId, message.fromAddress ?? ""));
    if (!this.session.shows(accountId)) {
      return;
    }
    this.startState.set({
      draft: draftFromMail(message, folderId),
      offers: offersFromMail(message),
    });
  }

  fromSuggestion(suggestion: RuleSuggestion): void {
    this.startState.set({ draft: draftFromSuggestion(suggestion), offers: [] });
  }

  close(): void {
    this.startState.set(null);
  }

  /** Liegt die Mail schon in einem eigenen Ordner, sollen die nächsten wohl auch dorthin. */
  private ownFolder({ folderId }: MessageSummary): string | null {
    const folders = this.mail.folderList();
    const own = folders.some((f) => f.id === folderId && f.role === null);
    return own && !trashedFolders(folders).has(folderId) ? folderId : null;
  }

  /** Ohne diese Auskunft wählt man den Ordner selbst. */
  private async usualFolder(accountId: string, address: string): Promise<string | null> {
    try {
      return await this.api.senderFolder(accountId, address);
    } catch {
      return null;
    }
  }
}
