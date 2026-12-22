import { Component, computed, input, output } from "@angular/core";

import { Icon } from "../../shared/icons/icon";
import { MailChange } from "./mail-api";

/** Was eine Änderung tut, wie man es in der Oberfläche liest. */
export function describeMailChange(change: MailChange): string {
  switch (change.action) {
    case "markRead":
      return "Als gelesen markieren";
    case "markUnread":
      return "Als ungelesen markieren";
    case "flag":
      return "Kennzeichnen";
    case "unflag":
      return "Kennzeichnung entfernen";
    case "categorize":
      return "Kategorien ändern";
    case "delete":
      return "Endgültig löschen";
    case "move":
      if (change.folderRole === "deleteditems") {
        return "Löschen";
      }
      if (change.folderRole === "archive") {
        return "Archivieren";
      }
      return `Verschieben nach „${change.folderName ?? "unbekannter Ordner"}“`;
  }
}

/**
 * Mail-Aktionen, die der Anbieter abgelehnt hat, mit „Erneut versuchen“ und
 * „Verwerfen“; darunter, wie viele noch auf eine Verbindung warten. Nur
 * sichtbar, wenn es etwas zu zeigen gibt.
 */
@Component({
  selector: "app-mail-changes-panel",
  imports: [Icon],
  template: `
    @if (rows().length > 0) {
      <h3 id="mail-changes-title">
        <dl-icon name="mail" [size]="16" />
        Nicht ausgeführt ({{ rows().length }})
      </h3>
      <ul aria-labelledby="mail-changes-title">
        @for (r of rows(); track r.id) {
          <li class="failed">
            <span class="subject">{{ r.subject }}</span>
            <span class="muted to">{{ r.action }}</span>
            <span class="status">Abgelehnt: {{ r.error }}</span>
            <span class="actions">
              <button type="button" class="quiet" (click)="retried.emit(r.id)">
                Erneut versuchen
              </button>
              <button type="button" class="quiet" (click)="discarded.emit(r.id)">Verwerfen</button>
            </span>
          </li>
        }
      </ul>
    }
    @if (deferred() > 0) {
      <p class="muted waiting" role="status">
        {{
          deferred() === 1
            ? "Eine Änderung an Mails wartet auf Verbindung."
            : deferred() + " Änderungen an Mails warten auf Verbindung."
        }}
      </p>
    }
  `,
  styleUrls: ["./outbox-panel.css", "./mail-changes-panel.css"],
})
export class MailChangesPanel {
  /** Abgelehnte Änderungen. */
  readonly failed = input.required<MailChange[]>();
  /** Zahl der Änderungen, die auf eine Verbindung warten. */
  readonly deferred = input(0);
  readonly retried = output<string>();
  readonly discarded = output<string>();

  protected readonly rows = computed(() =>
    this.failed().map((c) => ({
      id: c.id,
      subject: c.subject || "(kein Betreff)",
      action: describeMailChange(c),
      error: c.lastError ?? "unbekannter Fehler",
    })),
  );
}
