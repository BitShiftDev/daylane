import { Menu, MenuItem, MenuTrigger } from "@angular/aria/menu";
import {
  Component,
  ElementRef,
  afterRenderEffect,
  computed,
  inject,
  input,
  viewChild,
} from "@angular/core";

import { Icon } from "../../shared/icons/icon";
import { hideMenu, showMenu } from "../../shared/menu-popover";
import { WorkspaceStore } from "../workspace/workspace-store";
import { AccountMark } from "./account-mark";
import { AccountOverview } from "./account-overview";
import { SessionStore } from "./session-store";

/** Wert des Menüeintrags zu den Einstellungen; Konto-IDs sehen anders aus. */
const MANAGE = "manage";

/**
 * Knopf mit dem gezeigten Konto und Menü zum Umschalten, auch zu geteilten
 * Postfächern; erst ab zwei Einträgen zu sehen.
 */
@Component({
  selector: "app-account-switcher",
  imports: [AccountMark, Icon, Menu, MenuItem, MenuTrigger],
  template: `
    @if (session.several() && session.account(); as current) {
      <button
        #button
        type="button"
        class="trigger"
        ngMenuTrigger
        [menu]="menu"
        [title]="'Konto wechseln, gezeigt wird ' + current.email"
      >
        <span class="mark">
          <app-account-mark [account]="current" />
          @if (overview.attention()) {
            <span class="dot"></span>
          }
        </span>
        <span class="visually-hidden">{{ buttonLabel() }}</span>
        @if (labelled()) {
          <span class="address" aria-hidden="true">{{ current.email }}</span>
          <dl-icon name="chevron-down" [size]="16" />
        }
      </button>
      <!-- Als Popover, sonst läge es hinter der Seite darunter. -->
      <div
        ngMenu
        #menu="ngMenu"
        popover="manual"
        class="menu"
        [class.open]="menu.visible()"
        aria-label="Konto wechseln"
        (itemSelected)="choose($event)"
      >
        @for (account of session.accounts(); track account.id) {
          @let unread = overview.unread(account.id);
          <div ngMenuItem [value]="account.id" [searchTerm]="account.email">
            <app-account-mark [account]="account" />
            <span class="who">
              <span>{{ account.displayName ?? account.email }}</span>
              @if (account.displayName) {
                <span class="detail">{{ account.email }}</span>
              }
              @if (account.mailbox) {
                <span class="detail">Geteiltes Postfach</span>
              }
              @if (overview.problem(account.id); as problem) {
                <span class="detail expired">{{ problem }}</span>
              }
            </span>
            @if (unread > 0) {
              <span class="unread">{{ unread }}<span class="visually-hidden"> ungelesen</span></span>
            }
            <span class="check">
              @if (session.shows(account.id)) {
                <dl-icon name="check" [size]="16" label="wird gezeigt" />
              }
            </span>
          </div>
        }
        <div class="manage" ngMenuItem [value]="manage" searchTerm="Konten verwalten">
          <span class="icon"><dl-icon name="settings" [size]="18" /></span>
          Konten verwalten
        </div>
      </div>
    }
  `,
  styleUrl: "./account-switcher.css",
})
export class AccountSwitcher {
  protected readonly session = inject(SessionStore);
  protected readonly overview = inject(AccountOverview);
  private readonly workspace = inject(WorkspaceStore);

  /** Zeigt neben der Marke auch die Adresse, soweit Platz ist. */
  readonly labelled = input(false);

  private readonly button = viewChild<ElementRef<HTMLElement>>("button");
  private readonly menu = viewChild(Menu);

  protected readonly manage = MANAGE;
  protected readonly buttonLabel = computed(() => {
    const more = this.overview.attention() ? ". In einem anderen Konto gibt es Neues" : "";
    return `Konto wechseln, gezeigt wird ${this.session.account()?.email}${more}`;
  });

  constructor() {
    // Erst nach dem Zeichnen hat das Menü seine Größe.
    afterRenderEffect(() => {
      const menu = this.menu();
      const button = this.button()?.nativeElement;
      if (!menu || !button) {
        return;
      }
      if (menu.visible()) {
        showMenu(menu.element, button);
      } else {
        hideMenu(menu.element);
      }
    });
  }

  protected choose(value: string | undefined): void {
    if (value === MANAGE) {
      this.workspace.openSettings("settings-account");
    } else if (value) {
      this.session.show(value);
    }
  }
}
