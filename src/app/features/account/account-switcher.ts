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
import { texts } from "../../texts/texts";
import { WorkspaceStore } from "../workspace/workspace-store";
import { AccountMark } from "./account-mark";
import { AccountOverview } from "./account-overview";
import { JOINT_VIEW, SessionStore } from "./session-store";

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
        [title]="showing()"
      >
        <span class="mark">
          @if (session.joint()) {
            <span class="all"><dl-icon name="contacts" [size]="18" /></span>
          } @else {
            <app-account-mark [account]="current" />
          }
          @if (overview.attention()) {
            <span class="dot"></span>
          }
        </span>
        <span class="visually-hidden">{{ buttonLabel() }}</span>
        @if (labelled()) {
          <span class="address" aria-hidden="true">{{ session.joint() ? allAccounts : current.email }}</span>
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
        [attr.aria-label]="t.label"
        (itemSelected)="choose($event)"
      >
        @if (session.canJoin()) {
          @let sum = overview.unreadTogether();
          <div class="together" ngMenuItem [value]="everything" [searchTerm]="allAccounts">
            <span class="all"><dl-icon name="contacts" [size]="18" /></span>
            <span class="who">{{ allAccounts }}</span>
            @if (sum > 0) {
              <span class="unread">{{ sum }}<span class="visually-hidden">{{ t.unreadAfter }}</span></span>
            }
            <span class="check">
              @if (session.joint()) {
                <dl-icon name="check" [size]="16" [label]="t.shown" />
              }
            </span>
          </div>
        }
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
                <span class="detail">{{ sharedMailbox }}</span>
              }
              @if (overview.problem(account.id); as problem) {
                <span class="detail expired">{{ problem }}</span>
              }
            </span>
            @if (unread > 0) {
              <span class="unread">{{ unread }}<span class="visually-hidden">{{ t.unreadAfter }}</span></span>
            }
            <span class="check">
              @if (!session.joint() && session.shows(account.id)) {
                <dl-icon name="check" [size]="16" [label]="t.shown" />
              }
            </span>
          </div>
        }
        <div class="manage" ngMenuItem [value]="manage" [searchTerm]="t.manage">
          <span class="icon"><dl-icon name="settings" [size]="18" /></span>
          {{ t.manage }}
        </div>
      </div>
    }
  `,
  styleUrl: "./account-switcher.css",
})
export class AccountSwitcher {
  protected readonly t = texts.accounts.switcher;
  protected readonly allAccounts = texts.common.allAccounts;
  protected readonly sharedMailbox = texts.accounts.sharedMailbox;
  protected readonly session = inject(SessionStore);
  protected readonly overview = inject(AccountOverview);
  private readonly workspace = inject(WorkspaceStore);

  /** Zeigt neben der Marke auch die Adresse, soweit Platz ist. */
  readonly labelled = input(false);

  private readonly button = viewChild<ElementRef<HTMLElement>>("button");
  private readonly menu = viewChild(Menu);

  protected readonly manage = MANAGE;
  protected readonly everything = JOINT_VIEW;
  protected readonly showing = computed(() => {
    const account = this.session.account();
    return this.session.joint() || !account
      ? this.t.showingAll
      : this.t.showing(account.email);
  });
  protected readonly buttonLabel = computed(() =>
    this.overview.attention() ? this.t.withNews(this.showing()) : this.showing(),
  );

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
    } else if (value === JOINT_VIEW) {
      this.session.showAll();
    } else if (value) {
      this.session.show(value);
    }
  }
}
