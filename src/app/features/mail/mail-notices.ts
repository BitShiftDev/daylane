import { Component, inject } from "@angular/core";

import { CommandError, describeError } from "../../shared/command-error";
import { Icon } from "../../shared/icons/icon";
import { texts } from "../../texts/texts";
import type { AccountError } from "../account/per-account";
import { SessionStore } from "../account/session-store";
import { AutoReplyNote } from "../auto-reply/auto-reply-note";
import { ComposeStore } from "./compose-store";
import { RuleSuggestionNote } from "../rules/rule-suggestion-note";
import { MailActionsStore } from "./mail-actions-store";
import { MailStore } from "./mail-store";

/** Meldungen über den Mails: Fehler beim Abruf, bei Aktionen und beim Öffnen eines Entwurfs, dazu Konten ohne ersten Abruf, die Abwesenheitsnotiz und Vorschläge für Regeln. */
@Component({
  selector: "app-mail-notices",
  imports: [AutoReplyNote, Icon, RuleSuggestionNote],
  template: `
    @if (store.problem(); as problem) {
      @let error = problem.error;
      <div class="notice error" role="alert">
        <p>{{ describeProblem(problem) }}</p>
        @if (error.kind === "reauthRequired") {
          <button type="button" (click)="session.renew(problem.accountId)">{{ common.signInAgain }}</button>
        } @else if (error.kind === "consentRequired") {
          <button type="button" [disabled]="session.busy() !== 'idle'" (click)="allow(problem.accountId)">
            {{ t.allow }}
          </button>
        } @else if (error.kind === "noAccess") {
          <button type="button" (click)="store.syncAll()">{{ common.retry }}</button>
        }
        <button type="button" class="quiet" (click)="store.dismissError()">
          <dl-icon name="close" [size]="16" [label]="common.dismiss" />
        </button>
      </div>
    }
    @if (actions.error(); as error) {
      <div class="notice error" role="alert">
        <p>{{ describeError(error) }}</p>
        <button type="button" class="quiet" (click)="actions.dismissError()">
          <dl-icon name="close" [size]="16" [label]="common.dismiss" />
        </button>
      </div>
    }
    @if (compose.openError(); as error) {
      <div class="notice error" role="alert">
        <p>{{ draftProblem(error) }}</p>
        <button type="button" class="quiet" (click)="compose.dismissOpenError()">
          <dl-icon name="close" [size]="16" [label]="common.dismiss" />
        </button>
      </div>
    }
    @for (draft of compose.stranded(); track draft.id) {
      <div class="notice error" role="alert">
        <p>{{ t.stranded(draft.subject) }}</p>
        <button type="button" (click)="compose.reopen(draft)">{{ t.reopen }}</button>
      </div>
    }
    @for (account of store.notFetched(); track account) {
      <p class="notice info" role="status">{{ t.notFetched(account) }}</p>
    }
    <app-auto-reply-note />
    <app-rule-suggestion-note />
  `,
  styles: `
    .notice {
      display: flex;
      align-items: center;
      gap: 0.5rem;
      margin: 0.5rem;
      padding: 0.5rem 0.75rem;
      border-radius: 6px;
    }
    .notice p {
      flex: 1;
      margin: 0;
    }
    .info {
      background: var(--surface);
      color: var(--muted);
    }
    .error {
      background: var(--error-bg);
      color: var(--error-fg);
    }
  `,
})
export class MailNotices {
  protected readonly t = texts.mail.notices;
  protected readonly common = texts.common;

  protected readonly store = inject(MailStore);
  protected readonly session = inject(SessionStore);
  protected readonly actions = inject(MailActionsStore);
  protected readonly compose = inject(ComposeStore);
  protected readonly describeError = describeError;

  /** Unter „Alle Konten“ steht dabei, welches es betrifft. */
  protected describeProblem({ accountId, error }: AccountError): string {
    const name = accountId && this.session.shownName(accountId);
    return name ? `${name}: ${describeError(error)}` : describeError(error);
  }

  /** Danach gleich abgleichen, statt auf den nächsten Abruf zu warten. */
  protected async allow(accountId = this.session.requireAccountId()): Promise<void> {
    if (await this.session.allowSharing(accountId)) {
      await this.store.syncAll();
    }
  }

  protected draftProblem(error: CommandError): string {
    switch (error.kind) {
      case "network":
        return this.t.draftOffline;
      case "notFound":
        return this.t.draftGone;
      default:
        return describeError(error);
    }
  }
}
