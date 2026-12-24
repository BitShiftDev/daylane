import { Component, computed, inject, input, output } from "@angular/core";

import { Clock } from "../../shared/clock";
import { Icon } from "../../shared/icons/icon";
import { withShortcut } from "../../shared/shortcuts/shortcut-catalog";
import { dateFormat } from "../../texts/format";
import { texts } from "../../texts/texts";
import { AccountSwitcher } from "../account/account-switcher";
import type { AreaItem } from "../workspace/areas";
import type { Area } from "../workspace/workspace-store";
import { LaneFinder } from "./lane-finder";

const DATE = dateFormat({ weekday: "long", day: "numeric", month: "long" });

/**
 * Kopfzeile der Zeitspur: das heutige Datum, die Bereiche, das
 * Suchfeld und rechts Einstellungen, Tastenkürzel und Konto. Ersetzt die Leiste links.
 */
@Component({
  selector: "app-lane-header",
  imports: [AccountSwitcher, Icon, LaneFinder],
  template: `
    <header>
      <h1 class="visually-hidden">Daylane</h1>
      <p class="date">{{ today() }}</p>
      <nav [attr.aria-label]="t.nav">
        <div class="areas">
          @for (item of mainAreas(); track item.area) {
            <button
              type="button"
              [attr.aria-current]="area() === item.area ? 'page' : null"
              [title]="item.title"
              [attr.aria-keyshortcuts]="item.keys"
              (click)="selected.emit(item.area)"
            >
              {{ item.label }}
            </button>
          }
        </div>
      </nav>
      <app-lane-finder />
      <div class="tools">
        @for (item of sideAreas(); track item.area) {
          <button
            type="button"
            class="symbol"
            [attr.aria-current]="area() === item.area ? 'page' : null"
            [title]="item.title"
            [attr.aria-keyshortcuts]="item.keys"
            (click)="selected.emit(item.area)"
          >
            <dl-icon [name]="item.icon" [size]="22" [label]="item.label" />
          </button>
        }
        <button
          type="button"
          class="symbol"
          [title]="helpTitle()"
          aria-keyshortcuts="?"
          (click)="helpOpened.emit()"
        >
          <dl-icon name="keyboard" [size]="22" [label]="t.shortcuts" />
        </button>
        <app-account-switcher [labelled]="true" />
      </div>
    </header>
  `,
  styleUrl: "./lane-header.css",
})
export class LaneHeader {
  protected readonly t = texts.workspace;
  private readonly clock = inject(Clock);

  readonly areas = input.required<readonly AreaItem[]>();
  readonly area = input.required<Area>();
  readonly helpTitle = input.required<string>();

  readonly selected = output<Area>();
  readonly helpOpened = output<void>();

  protected readonly today = computed(() => DATE.format(this.clock.now()));
  /** Statt der Kontakte gibt es hier Personen: dieselben Daten samt gemeinsamen Mails und Terminen. */
  protected readonly mainAreas = computed(() =>
    this.areas()
      .filter((a) => a.area !== "settings")
      .map((a) =>
        a.area === "contacts"
          ? { ...a, label: this.t.areas.people, title: withShortcut(this.t.areas.people, a.shortcut) }
          : a,
      ),
  );
  protected readonly sideAreas = computed(() => this.areas().filter((a) => a.area === "settings"));
}
