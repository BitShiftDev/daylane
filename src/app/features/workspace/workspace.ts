import { Component, computed, inject } from "@angular/core";

import { Icon } from "../../shared/icons/icon";
import {
  ShortcutGroup,
  ShortcutId,
  ariaShortcuts,
  withShortcut,
} from "../../shared/shortcuts/shortcut-catalog";
import { ShortcutHelp } from "../../shared/shortcuts/shortcut-help";
import { ShortcutService, registerShortcuts } from "../../shared/shortcuts/shortcut-service";
import { CalendarShell } from "../calendar/calendar-shell";
import { ContactsShell } from "../contacts/contacts-shell";
import { MailShell } from "../mail/mail-shell";
import { SettingsPage } from "../settings/settings-page";
import { NotificationRouter } from "./notification-router";
import { Area, WorkspaceStore } from "./workspace-store";

interface AreaItem {
  area: Area;
  label: string;
  icon: "mail" | "calendar" | "contacts" | "settings";
  shortcut: ShortcutId;
}

const AREAS = (
  [
    { area: "mail", label: "Mail", icon: "mail", shortcut: "areaMail" },
    { area: "calendar", label: "Kalender", icon: "calendar", shortcut: "areaCalendar" },
    { area: "contacts", label: "Kontakte", icon: "contacts", shortcut: "areaContacts" },
    { area: "settings", label: "Einstellungen", icon: "settings", shortcut: "areaSettings" },
  ] satisfies AreaItem[]
).map((item) => ({
  ...item,
  title: withShortcut(item.label, item.shortcut),
  keys: ariaShortcuts(item.shortcut),
}));

/**
 * Angemeldeter Arbeitsbereich: schmale Leiste zum Umschalten und daneben Mail,
 * Kalender, Kontakte oder die Einstellungen (unten in der Leiste). Der Kalender (mit FullCalendar) wird erst beim
 * ersten Öffnen geladen, damit der Start schnell bleibt.
 */
@Component({
  selector: "app-workspace",
  imports: [Icon, MailShell, CalendarShell, ContactsShell, SettingsPage, ShortcutHelp],
  template: `
    <nav class="rail" aria-label="Bereiche">
      @for (item of areas; track item.area) {
        <button
          type="button"
          class="quiet"
          [class.active]="area() === item.area"
          [class.bottom]="item.area === 'settings'"
          [attr.aria-current]="area() === item.area ? 'page' : null"
          [title]="item.title"
          [attr.aria-keyshortcuts]="item.keys"
          (click)="workspace.select(item.area)"
        >
          <dl-icon [name]="item.icon" [size]="22" [label]="item.label" />
        </button>
      }
      <button
        type="button"
        class="quiet"
        [title]="helpTitle"
        aria-keyshortcuts="?"
        (click)="shortcuts.setHelpOpen(true)"
      >
        <dl-icon name="keyboard" [size]="22" label="Tastenkürzel" />
      </button>
    </nav>
    <app-shortcut-help [area]="helpArea()" />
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
  protected readonly shortcuts = inject(ShortcutService);
  protected readonly areas = AREAS;
  protected readonly area = this.workspace.area;
  protected readonly helpTitle = withShortcut("Tastenkürzel", "help");

  /** Abschnitt der Übersicht für den offenen Bereich; die Einstellungen haben keinen. */
  protected readonly helpArea = computed<ShortcutGroup | null>(() => {
    const area = this.area();
    return area === "settings" ? null : area;
  });

  constructor() {
    registerShortcuts({
      help: () => this.shortcuts.setHelpOpen(!this.shortcuts.helpOpen()),
      areaMail: () => this.workspace.select("mail"),
      areaCalendar: () => this.workspace.select("calendar"),
      areaContacts: () => this.workspace.select("contacts"),
      areaSettings: () => this.workspace.select("settings"),
    });
  }
}
