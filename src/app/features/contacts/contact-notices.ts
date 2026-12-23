import { Component, inject } from "@angular/core";

import { describeError } from "../../shared/command-error";
import { Icon } from "../../shared/icons/icon";
import { SessionStore } from "../account/session-store";
import { ContactsStore } from "./contacts-store";

/** Meldungen über den Kontakten: Fehler beim Abgleich, abgelehnte und wartende Änderungen. */
@Component({
  selector: "app-contact-notices",
  imports: [Icon],
  template: `
    @if (store.problem(); as problem) {
      <div class="notice error" role="alert">
        <p>{{ nameOf(problem.accountId) }}{{ describeError(problem.error) }}</p>
        @if (problem.error.kind === "reauthRequired") {
          <button type="button" (click)="session.renew(problem.accountId)">Erneut anmelden</button>
        }
        <button type="button" class="quiet" (click)="store.dismissError()">
          <dl-icon name="close" [size]="16" label="Meldung schließen" />
        </button>
      </div>
    }

    @for (change of store.failedChanges(); track change.id) {
      <div class="notice error" role="alert">
        <p>
          {{ nameOf(change.accountId) }}{{ changeLabels[change.kind] }} von „{{ change.name || "(Ohne Namen)" }}“ abgelehnt:
          {{ change.lastError }}
        </p>
        <button type="button" (click)="store.retryChange(change)">Erneut versuchen</button>
        <button type="button" class="quiet" (click)="store.discardChange(change)">Verwerfen</button>
      </div>
    }
    @if (store.deferredChanges() > 0) {
      <p class="notice info" role="status">
        {{ store.deferredChanges() === 1 ? "Eine Änderung wartet" : store.deferredChanges() + " Änderungen warten" }}
        auf die Verbindung zu Microsoft.
      </p>
    }
    @if (store.actionError(); as error) {
      <div class="notice error" role="alert">
        <p>{{ describeError(error) }}</p>
        <button type="button" class="quiet" (click)="store.dismissActionError()">
          <dl-icon name="close" [size]="16" label="Meldung schließen" />
        </button>
      </div>
    }
  `,
  styles: `
    .notice {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      gap: 0.6rem;
      margin: 0.6rem 0.9rem 0;
      padding: 0.5rem 0.7rem;
      border-radius: 6px;
    }
    div.notice p {
      flex: 1 1 12rem;
      margin: 0;
    }
    .error {
      background: var(--error-bg);
      color: var(--error-fg);
    }
    .info {
      background: var(--surface);
      color: var(--muted);
    }
  `,
})
export class ContactNotices {
  protected readonly store = inject(ContactsStore);
  protected readonly session = inject(SessionStore);
  protected readonly describeError = describeError;
  protected readonly changeLabels = {
    create: "Anlegen",
    update: "Änderung",
    delete: "Löschen",
  } as const;

  /** Unter „Alle Konten“ steht davor, wen es betrifft. */
  protected nameOf(accountId: string | undefined): string {
    const name = accountId && this.session.shownName(accountId);
    return name ? `${name}: ` : "";
  }
}
