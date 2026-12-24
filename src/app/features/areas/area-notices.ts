import { Component, Signal, computed, inject, input } from "@angular/core";

import { describeError } from "../../shared/command-error";
import { Icon } from "../../shared/icons/icon";
import { Mascot } from "../../shared/mascot";
import { SessionStore } from "../account/session-store";
import type { AreaSync } from "./area-sync";
import { describeChange } from "./change-text";
import type { PendingChanges } from "./pending-changes";

/** Was ein Bereich für seine Meldungsleiste mitbringt; die Stores erfüllen es. */
export interface NoticeArea {
  readonly changes: PendingChanges;
  /** Fehlt bei Mails; deren Abruf meldet sich in `MailNotices`. */
  readonly sync?: Pick<AreaSync<object>, "errors">;
  /** Hinweis zu dem, was gerade zu sehen ist. */
  readonly hint?: Signal<string | null>;
}

/**
 * Meldungen über einem Bereich: Fehler beim Abgleich, abgelehnte Änderungen mit
 * „Erneut versuchen“ und „Verwerfen“ und wie viele auf die Verbindung warten.
 * Leer, wenn es nichts zu melden gibt.
 */
@Component({
  selector: "app-area-notices",
  imports: [Icon, Mascot],
  template: `
    @if (area().sync?.errors?.shownFrom(); as problem) {
      <div class="notice error" role="alert">
        <img dlMascot="traurig" [scale]="1" [animate]="false" />
        <p>{{ nameOf(problem.accountId) }}{{ describeError(problem.error) }}</p>
        @if (problem.error.kind === "reauthRequired") {
          <button type="button" (click)="session.renew(problem.accountId)">Erneut anmelden</button>
        }
        <button type="button" class="quiet" (click)="area().sync?.errors?.setShown()">
          <dl-icon name="close" [size]="16" label="Meldung schließen" />
        </button>
      </div>
    }
    @if (rejected().length > 0) {
      <div class="rejected" role="alert">
        @for (row of rejected(); track row.change.id) {
          <div class="notice error">
            <p>{{ row.text }}</p>
            <button type="button" (click)="area().changes.retry(row.change)">Erneut versuchen</button>
            <button type="button" class="quiet" (click)="area().changes.discard(row.change)">
              Verwerfen
            </button>
          </div>
        }
      </div>
    }
    @if (area().changes.deferred(); as deferred) {
      <p class="notice info" role="status">
        {{ deferred === 1 ? "Eine Änderung wartet" : deferred + " Änderungen warten" }} auf Verbindung.
      </p>
    }
    @if (area().changes.errors.shownFrom(); as problem) {
      <div class="notice error" role="alert">
        <img dlMascot="traurig" [scale]="1" [animate]="false" />
        <p>{{ nameOf(problem.accountId) }}{{ describeError(problem.error) }}</p>
        <button type="button" class="quiet" (click)="area().changes.errors.setShown()">
          <dl-icon name="close" [size]="16" label="Meldung schließen" />
        </button>
      </div>
    }
    @if (area().hint?.(); as hint) {
      <p class="notice info" role="status">{{ hint }}</p>
    }
  `,
  styles: `
    :host {
      display: block;
      container-type: inline-size;
    }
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
      min-width: 0;
      margin: 0;
      overflow-wrap: anywhere;
    }
    .error {
      background: var(--error-bg);
      color: var(--error-fg);
    }
    .info {
      background: var(--surface);
      color: var(--muted);
      font-size: 0.9rem;
    }
    /* Eine Aktion kann viele Mails betreffen; der Bereich darunter bleibt trotzdem zu sehen. */
    .rejected {
      max-height: 14rem;
      overflow-y: auto;
    }
    /* In der Seitenleiste der Mail: Die Knöpfe sollen ohne Scrollen zu sehen sein. */
    @container (max-width: 18rem) {
      .notice {
        gap: 0.4rem 0.2rem;
        margin: 0.4rem 0.4rem 0;
        padding: 0.4rem 0.5rem;
        font-size: 0.85rem;
      }
      div.notice p {
        flex-basis: 100%;
      }
      .notice img {
        display: none;
      }
      .notice button {
        padding: 0.15rem 0.4rem;
        font-size: inherit;
      }
    }
  `,
})
export class AreaNotices {
  readonly area = input.required<NoticeArea>();

  protected readonly session = inject(SessionStore);
  protected readonly describeError = describeError;

  protected readonly rejected = computed(() =>
    this.area()
      .changes.failed()
      .map((change) => ({
        change,
        text: `${this.nameOf(change.accountId)}${describeChange(change)} abgelehnt: ${change.lastError ?? "unbekannter Fehler"}`,
      })),
  );

  /** Unter „Alle Konten“ steht davor, wen es betrifft. */
  protected nameOf(accountId: string | undefined): string {
    const name = accountId && this.session.shownName(accountId);
    return name ? `${name}: ` : "";
  }
}
