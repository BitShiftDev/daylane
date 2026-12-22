import { Component, computed, inject } from "@angular/core";

import { Icon } from "../../shared/icons/icon";
import { ShortcutGroup, withShortcut } from "../../shared/shortcuts/shortcut-catalog";
import { ShortcutHelp } from "../../shared/shortcuts/shortcut-help";
import { ShortcutService, registerShortcuts } from "../../shared/shortcuts/shortcut-service";
import { CalendarShell } from "../calendar/calendar-shell";
import { ContactsShell } from "../contacts/contacts-shell";
import { LaneCalendar } from "../lane/lane-calendar";
import { LaneHeader } from "../lane/lane-header";
import { LaneMail } from "../lane/lane-mail";
import { MailShell } from "../mail/mail-shell";
import { SettingsPage } from "../settings/settings-page";
import { SettingsStore } from "../settings/settings-store";
import { NotificationRouter } from "./notification-router";
import { AREAS } from "./areas";
import { WorkspaceStore } from "./workspace-store";

/**
 * Angemeldeter Arbeitsbereich: schmale Leiste zum Umschalten und daneben Mail,
 * Kalender, Kontakte oder die Einstellungen (unten in der Leiste). In der neuen
 * Oberfläche („Zeitspur“) steht statt der Leiste eine Kopfzeile. Der Kalender
 * (mit FullCalendar) wird erst beim ersten Öffnen geladen, damit der Start
 * schnell bleibt.
 */
@Component({
  selector: "app-workspace",
  imports: [
    Icon,
    LaneHeader,
    LaneCalendar,
    LaneMail,
    MailShell,
    CalendarShell,
    ContactsShell,
    SettingsPage,
    ShortcutHelp,
  ],
  template: `
    @if (lane()) {
      <app-lane-header
        [areas]="areas"
        [area]="area()"
        [helpTitle]="helpTitle"
        (selected)="workspace.select($event)"
        (helpOpened)="shortcuts.setHelpOpen(true)"
      />
    } @else {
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
    }
    <app-shortcut-help [area]="helpArea()" />
    <div class="area">
      @switch (area()) {
        @case ("mail") {
          @if (lane()) {
            <app-lane-mail />
          } @else {
            <app-mail-shell />
          }
        }
        @case ("calendar") {
          @if (laneCalendar()) {
            @defer {
              <app-lane-calendar />
            } @loading (minimum 0ms) {
              <p class="loading">Kalender wird geladen …</p>
            }
          } @else {
            @defer {
              <app-calendar-shell />
            } @loading (minimum 0ms) {
              <p class="loading">Kalender wird geladen …</p>
            }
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
  host: { "[class.lane]": "lane()" },
  styles: `
    :host {
      display: grid;
      grid-template-columns: auto minmax(0, 1fr);
      height: 100%;
    }
    :host(.lane) {
      grid-template-columns: minmax(0, 1fr);
      grid-template-rows: auto minmax(0, 1fr);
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
  private readonly settings = inject(SettingsStore);
  protected readonly shortcuts = inject(ShortcutService);
  protected readonly areas = AREAS;
  protected readonly area = this.workspace.area;
  protected readonly lane = computed(() => this.settings.settings().general.layout === "lane");
  /** Tag und Woche als Zeitspur; den Monat zeigt auch in der neuen Oberfläche FullCalendar. */
  protected readonly laneCalendar = computed(
    () => this.lane() && this.settings.settings().calendar.view !== "dayGridMonth",
  );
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
