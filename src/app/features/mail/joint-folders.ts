import { Component, inject, output } from "@angular/core";

import { Icon } from "../../shared/icons/icon";
import { texts } from "../../texts/texts";
import { AccountMark } from "../account/account-mark";
import { AccountOverview } from "../account/account-overview";
import { SessionStore } from "../account/session-store";
import { MailStore } from "./mail-store";

/**
 * Statt des Ordnerbaums unter „Alle Konten“: der gemeinsame Posteingang und
 * darunter jedes Konto. Ordner hat jedes für sich; der Weg dorthin führt zu ihm.
 */
@Component({
  selector: "app-joint-folders",
  imports: [AccountMark, Icon],
  template: `
    @if (mail.selectedFolder(); as inbox) {
      <button
        type="button"
        class="row"
        [class.selected]="!mail.searching()"
        [attr.aria-current]="mail.searching() ? null : 'true'"
        (click)="inboxPicked.emit()"
      >
        <dl-icon name="inbox" [size]="18" />
        <span class="name">{{ inbox.name }}</span>
        @if (inbox.unreadCount > 0) {
          <span class="unread">
            {{ inbox.unreadCount }}<span class="visually-hidden"> {{ t.unreadAfter }}</span>
          </span>
        }
      </button>
    }
    <h3 id="joint-folders">{{ t.perAccount }}</h3>
    <ul aria-labelledby="joint-folders">
      @for (account of session.jointAccounts(); track account.id) {
        @let unread = overview.unread(account.id);
        <li>
          <button
            type="button"
            class="row"
            [title]="t.showOnly(account.email)"
            (click)="accountPicked.emit(account.id)"
          >
            <app-account-mark [account]="account" />
            <span class="name">{{ account.email }}</span>
            @if (unread > 0) {
              <span class="unread">{{ unread }}<span class="visually-hidden"> {{ t.unreadAfter }}</span></span>
            }
          </button>
        </li>
      }
    </ul>
  `,
  styleUrl: "./joint-folders.css",
})
export class JointFolders {
  protected readonly t = texts.mail.folders;

  protected readonly mail = inject(MailStore);
  protected readonly session = inject(SessionStore);
  protected readonly overview = inject(AccountOverview);

  readonly inboxPicked = output<void>();
  /** ID des Kontos, das jemand für sich sehen will. */
  readonly accountPicked = output<string>();
}
