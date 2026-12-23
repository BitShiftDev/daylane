import { Component, inject } from "@angular/core";

import { describeError } from "../../shared/command-error";
import { Icon } from "../../shared/icons/icon";
import { AdminConsentHelp } from "./admin-consent-help";
import { SessionStore } from "./session-store";

/**
 * Leiste über der ganzen App: eine Anmeldung oder Zustimmung, die auf den
 * Browser wartet, und warum die letzte nicht durchging, samt Ausweg.
 */
@Component({
  selector: "app-session-notice",
  imports: [AdminConsentHelp, Icon],
  template: `
    <!-- Ohne Konto wartet die Startseite selbst. -->
    @if (session.busy() === "signingIn" && session.account()) {
      <div class="notice waiting">
        <p role="status">
          Warte auf Microsoft … Melde dich im Browser an, danach geht es hier von selbst weiter.
        </p>
        <button type="button" (click)="session.cancelSignIn()">Abbrechen</button>
      </div>
    } @else if (session.busy() === "allowing") {
      <div class="notice waiting">
        <p role="status">
          Warte auf Microsoft … Stimme im Browser zu, danach geht es hier von selbst weiter.
        </p>
        <button type="button" (click)="session.cancelSignIn()">Abbrechen</button>
      </div>
    }
    @if (session.error(); as error) {
      <div class="notice error" role="alert">
        <div class="text">
          @switch (error.kind) {
            @case ("adminConsentRequired") {
              <h2>Deine Organisation muss Daylane erst freigeben</h2>
              <app-admin-consent-help [request]="session.request()" />
            }
            @case ("denied") {
              <p>{{ describeError(error) }}</p>
              <details>
                <summary>Verlangt Microsoft die Genehmigung eines Administrators?</summary>
                <app-admin-consent-help [request]="session.request()" />
              </details>
            }
            @case ("otherAccount") {
              <p>{{ describeError(error) }}. Geändert hat sich nichts.</p>
            }
            @default {
              <p>{{ describeError(error) }}</p>
            }
          }
        </div>
        @switch (error.kind) {
          @case ("otherAccount") {
            <button type="button" (click)="session.retry()">Noch einmal</button>
            @if (!session.request().sharing) {
              <button type="button" (click)="session.signIn()">Als weiteres Konto hinzufügen</button>
            }
          }
          @case ("adminConsentRequired") {
            <button type="button" (click)="session.retry()">
              {{ session.request().sharing ? "Noch einmal versuchen" : "Noch einmal anmelden" }}
            </button>
          }
        }
        <button type="button" class="quiet" (click)="session.dismissError()">
          <dl-icon name="close" [size]="16" label="Meldung schließen" />
        </button>
      </div>
    }
  `,
  styles: `
    .notice {
      display: flex;
      flex-wrap: wrap;
      align-items: flex-start;
      gap: 0.75rem;
      max-height: 60vh;
      padding: 0.75rem 1rem;
      overflow-y: auto;
    }
    .waiting {
      align-items: center;
      background: var(--selected-bg);
      color: var(--selected-fg);
    }
    .error {
      background: var(--error-bg);
      color: var(--error-fg);
    }
    .text,
    .waiting p {
      flex: 1 1 24rem;
      min-width: 0;
    }
    p,
    h2 {
      margin: 0;
    }
    h2 {
      margin-bottom: 0.5rem;
      font-size: 1.05rem;
    }
    summary {
      margin-top: 0.4rem;
      cursor: pointer;
    }
    details app-admin-consent-help {
      display: block;
      margin-top: 0.5rem;
    }
  `,
})
export class SessionNotice {
  protected readonly session = inject(SessionStore);
  protected readonly describeError = describeError;
}
