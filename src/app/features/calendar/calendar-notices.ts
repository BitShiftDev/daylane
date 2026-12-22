import { Component, inject } from "@angular/core";

import { describeError } from "../../shared/command-error";
import { Icon } from "../../shared/icons/icon";
import { SessionStore } from "../account/session-store";
import { CalendarStore } from "./calendar-store";

/** Beschriftung einer wartenden oder abgelehnten Änderung. */
const CHANGE_LABELS: Record<string, string> = {
  create: "Anlegen",
  update: "Ändern",
  delete: "Löschen",
  respond: "Antworten",
};

/** Meldungen über den Terminen: Fehler, abgelehnte und wartende Änderungen, Grenzen des Abgleichs. */
@Component({
  selector: "app-calendar-notices",
  imports: [Icon],
  template: `
    @if (store.error(); as error) {
      <div class="notice error" role="alert">
        <p>{{ describeError(error) }}</p>
        @if (error.kind === "reauthRequired") {
          <button type="button" (click)="session.signIn()">Erneut anmelden</button>
        }
        <button type="button" class="quiet" (click)="store.dismissError()">
          <dl-icon name="close" [size]="16" label="Meldung schließen" />
        </button>
      </div>
    }
    @for (change of store.failedChanges(); track change.id) {
      <div class="notice error" role="alert">
        <p>
          {{ changeLabels[change.kind] }} von „{{ change.subject || "(Ohne Titel)" }}“ abgelehnt:
          {{ change.lastError }}
        </p>
        <button type="button" (click)="store.retryChange(change.id)">Erneut versuchen</button>
        <button type="button" class="quiet" (click)="store.discardChange(change.id)">Verwerfen</button>
      </div>
    }
    @if (store.deferredChanges() > 0) {
      <p class="notice info" role="status">
        {{ store.deferredChanges() === 1 ? "Eine Änderung wartet" : store.deferredChanges() + " Änderungen warten" }}
        auf die Verbindung zu Microsoft.
      </p>
    }
    @if (store.outsideSyncWindow()) {
      <p class="notice info" role="status">
        Termine werden für drei Monate zurück und zwölf Monate voraus abgeglichen.
        Außerhalb davon fehlen sie hier.
      </p>
    }
  `,
  styleUrl: "./calendar-notices.css",
})
export class CalendarNotices {
  protected readonly store = inject(CalendarStore);
  protected readonly session = inject(SessionStore);

  protected readonly describeError = describeError;
  protected readonly changeLabels = CHANGE_LABELS;
}
