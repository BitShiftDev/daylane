import { Component, inject } from "@angular/core";

import { Icon } from "../../shared/icons/icon";
import { CalendarShell } from "../calendar/calendar-shell";
import { ContactsShell } from "../contacts/contacts-shell";
import { MailShell } from "../mail/mail-shell";
import { SettingsPage } from "../settings/settings-page";
import { NotificationRouter } from "./notification-router";
import { Area, WorkspaceStore } from "./workspace-store";

const AREAS: { area: Area; label: string; icon: "mail" | "calendar" | "contacts" | "settings" }[] = [
  { area: "mail", label: "Mail", icon: "mail" },
  { area: "calendar", label: "Kalender", icon: "calendar" },
  { area: "contacts", label: "Kontakte", icon: "contacts" },
  { area: "settings", label: "Einstellungen", icon: "settings" },
];

/**
 * Angemeldeter Arbeitsbereich: schmale Leiste zum Umschalten und daneben Mail,
 * Kalender, Kontakte oder die Einstellungen (unten in der Leiste). Der Kalender (mit FullCalendar) wird erst beim
 * ersten Öffnen geladen, damit der Start schnell bleibt.
 */
@Component({
  selector: "app-workspace",
  imports: [Icon, MailShell, CalendarShell, ContactsShell, SettingsPage],
  template: `
    <nav class="rail" aria-label="Bereiche">
      @for (item of areas; track item.area) {
        <button
          type="button"
          class="quiet"
          [class.active]="area() === item.area"
          [class.bottom]="item.area === 'settings'"
          [attr.aria-current]="area() === item.area ? 'page' : null"
          [title]="item.label"
          (click)="workspace.select(item.area)"
        >
          <dl-icon [name]="item.icon" [size]="22" [label]="item.label" />
        </button>
      }
    </nav>
    <div class="area">
      @switch (area()) {
        @case ("mail") {
          <app-mail-shell />
        }
        @case ("calendar") {
          @defer {
            <app-calendar-shell />
          } @loading (minimum 0ms) {
            <p class="loading">Kalender wird geladen …</p>
          }
        }
        @case ("contacts") {
          <app-contacts-shell />
        }
        @case ("settings") {
          <app-settings-page />
        }
      }
    </div>
  `,
  styles: `
    :host {
      display: grid;
      grid-template-columns: auto minmax(0, 1fr);
      height: 100%;
    }
    .rail {
      display: flex;
      flex-direction: column;
      gap: 0.4rem;
      padding: 0.8rem 0.45rem;
      background: var(--surface);
      border-right: 1px solid var(--line);
    }
    .rail button {
      display: flex;
      padding: 0.55rem;
      border-radius: 8px;
      color: var(--muted);
    }
    .rail button.bottom {
      margin-top: auto;
    }
    .rail button.active {
      background: var(--selected-bg);
      color: var(--selected-fg);
    }
    .area {
      min-width: 0;
      min-height: 0;
    }
    .loading {
      padding: 1rem;
      color: var(--muted);
    }
  `,
})
export class Workspace {
  protected readonly workspace = inject(WorkspaceStore);
  /** Hört ab jetzt auf Klicks auf Meldungen. */
  private readonly notifications = inject(NotificationRouter);
  protected readonly areas = AREAS;
  protected readonly area = this.workspace.area;
}
