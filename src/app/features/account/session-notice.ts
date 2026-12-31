import { Component, inject } from "@angular/core";

import { describeError } from "../../shared/command-error";
import { Icon } from "../../shared/icons/icon";
import { texts } from "../../texts/texts";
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
        <p role="status">{{ t.signingIn[session.requestProvider()] }}</p>
        <button type="button" (click)="session.cancelSignIn()">{{ common.cancel }}</button>
      </div>
    } @else if (session.busy() === "allowing") {
      <div class="notice waiting">
        <p role="status">{{ t.allowing }}</p>
        <button type="button" (click)="session.cancelSignIn()">{{ common.cancel }}</button>
      </div>
    }
    @if (session.error(); as error) {
      <div class="notice error" role="alert">
        <div class="text">
          @switch (error.kind) {
            @case ("adminConsentRequired") {
              <h2>{{ t.adminConsentTitle }}</h2>
              <app-admin-consent-help [request]="session.request()" />
            }
            @case ("denied") {
              <p>{{ describeError(error) }}</p>
              <!-- Eine Freigabe über einen Link gibt es nur bei Microsoft. -->
              @if (session.requestProvider() === "microsoft") {
                <details>
                  <summary>{{ t.adminConsentQuestion }}</summary>
                  <app-admin-consent-help [request]="session.request()" />
                </details>
              }
            }
            @case ("otherAccount") {
              <p>{{ t.otherAccount(describeError(error)) }}</p>
            }
            @default {
              <p>{{ describeError(error) }}</p>
            }
          }
        </div>
        @switch (error.kind) {
          @case ("otherAccount") {
            <button type="button" (click)="session.retry()">{{ t.again }}</button>
            @if (!session.request().sharing) {
              <button type="button" (click)="addAccount()">{{ t.addAccount }}</button>
            }
          }
          @case ("adminConsentRequired") {
            <button type="button" (click)="session.retry()">
              {{ session.request().sharing ? t.tryAgain : t.signInAgain }}
            </button>
          }
        }
        <button type="button" class="quiet" (click)="session.dismissError()">
          <dl-icon name="close" [size]="16" [label]="common.dismiss" />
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
  protected readonly t = texts.signIn.notice;
  protected readonly common = texts.common;
  protected readonly session = inject(SessionStore);
  protected readonly describeError = describeError;

  /** Das Konto, das sich statt des erwarteten anmeldete, kommt beim selben Anbieter dazu. */
  protected addAccount(): void {
    void this.session.signIn({ provider: this.session.request().provider });
  }
}
