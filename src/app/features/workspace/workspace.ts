import { NgTemplateOutlet } from "@angular/common";
import { Component, DOCUMENT, ElementRef, computed, inject, viewChild } from "@angular/core";

import { Icon } from "../../shared/icons/icon";
import { ShortcutGroup, ShortcutId, ariaShortcuts, withShortcut } from "../../shared/shortcuts/shortcut-catalog";
import { ShortcutHelp } from "../../shared/shortcuts/shortcut-help";
import { ShortcutService, registerShortcuts } from "../../shared/shortcuts/shortcut-service";
import { texts } from "../../texts/texts";
import { AccountSwitcher } from "../account/account-switcher";
import { SessionStore } from "../account/session-store";
import { CalendarShell } from "../calendar/calendar-shell";
import { PaneStore } from "../classic/pane-store";
import { QuickFind } from "../classic/quick-find";
import { ContactsShell } from "../contacts/contacts-shell";
import { LaneCalendar } from "../lane/lane-calendar";
import { LaneHeader } from "../lane/lane-header";
import { LaneMail } from "../lane/lane-mail";
import { LanePeople } from "../lane/lane-people";
import { FolderDialog } from "../mail/folder-dialog";
import { LabelDialog } from "../mail/label-dialog";
import { MailShell } from "../mail/mail-shell";
import { RuleDialog } from "../rules/rule-dialog";
import { SettingsPage } from "../settings/settings-page";
import { SettingsStore } from "../settings/settings-store";
import { NotificationRouter } from "./notification-router";
import { areaItems } from "./areas";
import { WorkspaceStore } from "./workspace-store";

/**
 * Angemeldeter Arbeitsbereich: schmale Leiste zum Umschalten und daneben Mail,
 * Kalender, Kontakte oder die Einstellungen (unten in der Leiste). In der Zeitspur,
 * der Vorgabe, steht statt der Leiste eine Kopfzeile. Der Kalender
 * (mit FullCalendar) wird erst beim ersten Öffnen geladen, damit der Start
 * schnell bleibt.
 */
@Component({
  selector: "app-workspace",
  imports: [
    AccountSwitcher,
    Icon,
    LaneHeader,
    LaneCalendar,
    LaneMail,
    LanePeople,
    MailShell,
    NgTemplateOutlet,
    QuickFind,
    CalendarShell,
    ContactsShell,
    FolderDialog,
    LabelDialog,
    RuleDialog,
    SettingsPage,
    ShortcutHelp,
  ],
  template: `
    @if (lane()) {
      <app-lane-header
        [areas]="areas()"
        [area]="area()"
        [helpTitle]="helpTitle"
        (selected)="workspace.select($event)"
        (helpOpened)="shortcuts.setHelpOpen(true)"
      />
    } @else {
      <nav class="rail" [attr.aria-label]="t.nav">
        @if (area() !== "settings") {
          <h1 class="visually-hidden">Daylane</h1>
        }
        <app-account-switcher />
        <button
          #sideToggle
          type="button"
          class="quiet"
          [title]="sideTitle"
          [attr.aria-keyshortcuts]="sideKeys"
          [attr.aria-pressed]="!panes.sideHidden()"
          [disabled]="area() === 'settings'"
          (click)="panes.toggleSide()"
        >
          <dl-icon name="sidebar" [size]="22" [label]="t.sidebar" />
        </button>
        <button
          type="button"
          class="quiet"
          [title]="findTitle"
          [attr.aria-keyshortcuts]="findKeys"
          (click)="quickFind.open()"
        >
          <dl-icon name="search" [size]="22" [label]="t.search" />
        </button>
        @for (item of areas(); track item.area) {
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
          <dl-icon name="keyboard" [size]="22" [label]="t.shortcuts" />
        </button>
      </nav>
      <app-quick-find #quickFind />
    }
    <app-shortcut-help [area]="helpArea()" [idle]="idleShortcuts()" />
    <app-rule-dialog />
    <app-folder-dialog />
    <app-label-dialog />
    <!-- Die Einstellungen bringen ihr <main> selbst mit. -->
    @if (area() !== "settings") {
      <main class="area"><ng-container [ngTemplateOutlet]="content" /></main>
    } @else {
      <div class="area"><ng-container [ngTemplateOutlet]="content" /></div>
    }
    <ng-template #content>
      <!-- Für jedes Konto und für alle zusammen entsteht die Ansicht neu, damit nichts vom vorigen stehen bleibt. -->
      @for (id of shownView(); track id) {
        @switch (area()) {
          @case ("mail") {
            @if (lane()) {
              <app-lane-mail />
            } @else {
              <app-mail-shell />
            }
          }
          @case ("calendar") {
            @if (lane()) {
              @defer {
                <app-lane-calendar />
              } @loading (minimum 0ms) {
                <p class="loading">{{ t.calendarLoading }}</p>
              }
            } @else {
              @defer {
                <app-calendar-shell />
              } @loading (minimum 0ms) {
                <p class="loading">{{ t.calendarLoading }}</p>
              }
            }
          }
          @case ("contacts") {
            @if (lane()) {
              <app-lane-people />
            } @else {
              <app-contacts-shell />
            }
          }
          @case ("settings") {
            <app-settings-page />
          }
        }
      }
    </ng-template>
  `,
  host: { "[class.lane]": "lane()" },
  styles: `
    :host {
      display: grid;
      grid-template-columns: auto minmax(0, 1fr);
      height: 100%;
      background: var(--ground);
    }
    :host(.lane) {
      background: none;
      grid-template-columns: minmax(0, 1fr);
      grid-template-rows: auto minmax(0, 1fr);
    }
    .rail {
      display: flex;
      flex-direction: column;
      gap: 0.4rem;
      padding: 0.8rem 0.45rem;
    }
    .rail > button {
      display: flex;
      padding: 0.55rem;
      border-radius: 10px;
      color: var(--muted);
    }
    .rail > button:hover:not(:disabled, .active) {
      background: color-mix(in srgb, var(--text) 6%, transparent);
    }
    .rail > button.bottom {
      margin-top: auto;
    }
    .rail > button.active {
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
  protected readonly t = texts.workspace;
  protected readonly workspace = inject(WorkspaceStore);
  /** Hört ab jetzt auf Klicks auf Meldungen. */
  private readonly notifications = inject(NotificationRouter);
  private readonly settings = inject(SettingsStore);
  private readonly session = inject(SessionStore);
  /** Labels gibt es nur bei Google. */
  protected readonly idleShortcuts = computed<ShortcutId[]>(() =>
    this.session.accounts().some((a) => a.capabilities.labels) ? [] : ["mailLabel"],
  );
  protected readonly shortcuts = inject(ShortcutService);
  protected readonly panes = inject(PaneStore);
  private readonly document = inject(DOCUMENT);
  private readonly sideToggle = viewChild<ElementRef<HTMLElement>>("sideToggle");
  private readonly allAreas = areaItems();
  protected readonly areas = computed(() =>
    this.allAreas.filter(({ area }) => this.workspace.has(area)),
  );
  protected readonly area = this.workspace.area;
  protected readonly shownView = computed(() => {
    const view = this.session.view();
    return view === undefined ? [] : [view];
  });
  protected readonly lane = computed(() => this.settings.settings().general.layout === "lane");
  protected readonly helpTitle = withShortcut(this.t.shortcuts, "help");
  protected readonly sideTitle = withShortcut(this.t.toggleSidebar, "toggleSide");
  protected readonly findTitle = withShortcut(this.t.searchEverything, "find");
  protected readonly findKeys = ariaShortcuts("find");
  protected readonly sideKeys = ariaShortcuts("toggleSide");

  /** Abschnitt der Übersicht für den offenen Bereich; die Einstellungen haben keinen. */
  protected readonly helpArea = computed<ShortcutGroup | null>(() => {
    const area = this.area();
    return area === "settings" ? null : area;
  });

  constructor() {
    registerShortcuts({
      help: () => this.shortcuts.setHelpOpen(!this.shortcuts.helpOpen()),
      toggleSide: () => this.toggleSide(),
      areaMail: () => this.workspace.select("mail"),
      areaCalendar: () => this.workspace.select("calendar"),
      areaContacts: () => this.workspace.select("contacts"),
      areaSettings: () => this.workspace.select("settings"),
    });
  }

  /** Verschwindet die Spalte mit dem Fokus, geht er auf den Knopf, der sie zurückholt. */
  private toggleSide(): boolean {
    if (this.lane() || this.area() === "settings") {
      return false;
    }
    if (this.document.activeElement?.closest(".sidebar, app-pane-divider.side")) {
      this.sideToggle()?.nativeElement.focus();
    }
    this.panes.toggleSide();
    return true;
  }
}
