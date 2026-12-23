import { Component, inject } from "@angular/core";

import { CommandError, describeError } from "../../shared/command-error";
import { Icon } from "../../shared/icons/icon";
import { SessionStore } from "../account/session-store";
import { AutoReplyNote } from "../auto-reply/auto-reply-note";
import { ComposeStore } from "./compose-store";
import { RuleSuggestionNote } from "../rules/rule-suggestion-note";
import { MailActionsStore } from "./mail-actions-store";
import { MailStore } from "./mail-store";

/** Meldungen über den Mails: Fehler beim Abruf, bei Aktionen und beim Öffnen eines Entwurfs, dazu die Abwesenheitsnotiz und Vorschläge für Regeln. */
@Component({
  selector: "app-mail-notices",
  imports: [AutoReplyNote, Icon, RuleSuggestionNote],
  template: `
    @if (store.error(); as error) {
      <div class="notice error" role="alert">
        <p>{{ describeError(error) }}</p>
        @if (error.kind === "reauthRequired") {
          <button type="button" (click)="session.renew()">Erneut anmelden</button>
        } @else if (error.kind === "consentRequired") {
          <button type="button" [disabled]="session.busy() !== 'idle'" (click)="allow()">
            Zustimmen
          </button>
        } @else if (error.kind === "noAccess") {
          <button type="button" (click)="store.syncAll()">Erneut versuchen</button>
        }
        <button type="button" class="quiet" (click)="store.dismissError()">
          <dl-icon name="close" [size]="16" label="Meldung schließen" />
        </button>
      </div>
    }
    @if (actions.error(); as error) {
      <div class="notice error" role="alert">
        <p>{{ describeError(error) }}</p>
        <button type="button" class="quiet" (click)="actions.dismissError()">
          <dl-icon name="close" [size]="16" label="Meldung schließen" />
        </button>
      </div>
    }
    @if (compose.openError(); as error) {
      <div class="notice error" role="alert">
        <p>{{ draftProblem(error) }}</p>
        <button type="button" class="quiet" (click)="compose.dismissOpenError()">
          <dl-icon name="close" [size]="16" label="Meldung schließen" />
        </button>
      </div>
    }
    @for (draft of compose.stranded(); track draft.id) {
      <div class="notice error" role="alert">
        <p>
          Deine Mail „{{ draft.subject || "Ohne Betreff" }}“ ließ sich nicht als Entwurf speichern.
        </p>
        <button type="button" (click)="compose.reopen(draft)">Wieder öffnen</button>
      </div>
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
    .error {
      background: var(--error-bg);
      color: var(--error-fg);
    }
  `,
})
export class MailNotices {
  protected readonly store = inject(MailStore);
  protected readonly session = inject(SessionStore);
  protected readonly actions = inject(MailActionsStore);
  protected readonly compose = inject(ComposeStore);
  protected readonly describeError = describeError;

  /** Danach gleich abgleichen, statt auf den nächsten Abruf zu warten. */
  protected async allow(): Promise<void> {
    if (await this.session.allowSharing(this.session.requireAccountId())) {
      await this.store.syncAll();
    }
  }

  protected draftProblem(error: CommandError): string {
    switch (error.kind) {
      case "network":
        return "Der Entwurf liegt nur beim Anbieter und lässt sich offline nicht öffnen.";
      case "notFound":
        return "Diesen Entwurf gibt es nicht mehr.";
      default:
        return describeError(error);
    }
  }
}
