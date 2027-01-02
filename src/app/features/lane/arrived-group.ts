import { Component, computed, inject, input, output } from "@angular/core";

import { Clock } from "../../shared/clock";
import { Icon } from "../../shared/icons/icon";
import { withShortcut } from "../../shared/shortcuts/shortcut-catalog";
import { texts } from "../../texts/texts";
import { AccountTag } from "../account/account-tag";
import { avatarHue, initials } from "../contacts/contact-format";
import { MailCategories } from "../mail/mail-categories";
import { MailLabels } from "../mail/mail-labels";
import type { MessageSummary } from "../mail/mail-api";
import { MailActionsStore } from "../mail/mail-actions-store";
import { MailListEntry } from "../mail/mail-store";
import { receivedFull, receivedLabel } from "../mail/received-label";
import { entrySubject } from "./mail-undo";
import { startMailDrag } from "./mail-drag";
import { PlanStore } from "./plan-store";

/**
 * Eine Gruppe in „Angekommen“ oder die Mails eines Ordners. Ein Klick öffnet die Mail, das Kästchen links
 * (oder Strg+Klick) wählt sie aus, Umschalt+Klick wählt bis zu ihr. Tab
 * erreicht je Gruppe eine Zeile, weiter geht es mit den Pfeiltasten; was die
 * kleinen Knöpfe tun, geht mit der Tastatur über Leertaste, E und die Leiste
 * zur Auswahl. Eine Zeile lässt sich auf die Zeitspur darüber ziehen; ohne Maus
 * geht das Einplanen in der geöffneten Mail.
 */
@Component({
  selector: "app-arrived-group",
  imports: [AccountTag, Icon, MailCategories, MailLabels],
  template: `
    <ul [attr.aria-labelledby]="labelledBy()">
      @for (row of rows(); track row.key) {
        <li
          [attr.draggable]="!plain() && row.canChange ? true : null"
          (dragstart)="drag($event, row.plan)"
          [class.unread]="row.unread"
          [class.checked]="checked().has(row.key)"
          [class.small]="small()"
        >
          <label class="pick" [style.--hue]="row.hue">
            @if (row.canPick) {
              <input
                type="checkbox"
                tabindex="-1"
                [checked]="checked().has(row.key)"
                [attr.aria-label]="t.pick(row.subject)"
                (click)="pick($event, row.key)"
              />
            }
            @if (!small()) {
              <span class="avatar dl-hue" aria-hidden="true">{{ row.initials }}</span>
            }
          </label>
          <button
            type="button"
            class="open"
            [attr.data-key]="row.key"
            [attr.tabindex]="row.key === tabbable() ? 0 : -1"
            (click)="choose($event, row.key)"
            (focus)="focused.emit(row.key)"
          >
            <span class="subject">
              @if (row.unread) {
                <span class="visually-hidden">{{ list.unreadBefore }} </span>
              }
              <span class="text">{{ row.subject }}</span>
              @if (row.count) {
                <span class="count" [title]="count(row.count)">
                  {{ row.count }}
                </span>
              }
            </span>
            <span class="who">
              <app-account-tag [accountId]="row.accountId" />
              {{ row.from }}
              @if (row.folder) {
                <span class="folder">{{ row.folder }}</span>
              }
              <app-mail-categories [categories]="row.categories" [limit]="2" />
              <app-mail-labels [accountId]="row.accountId" [labels]="row.labels" [inList]="true" />
              @if (row.isDraft) {
                <dl-icon name="draft" [size]="14" [label]="list.draft" />
              }
              @if (row.hasAttachments) {
                <dl-icon name="attachment" [size]="14" [label]="list.attachment" />
              }
              @if (row.isFlagged) {
                <dl-icon class="flag" name="flag" [size]="14" [label]="t.flagged" />
              }
            </span>
            @if (!small() && row.preview) {
              <span class="preview">{{ row.preview }}</span>
            }
            <time [attr.datetime]="row.receivedAt" [title]="row.receivedFull">
              {{ row.received }}
            </time>
          </button>
          @if (!plain()) {
            <span class="quick">
              <button
                type="button"
                class="quiet"
                tabindex="-1"
                [title]="small() ? t.senderToPeople : t.senderToAutomatic"
                (click)="regrouped.emit(row.key)"
              >
                <dl-icon
                  [name]="small() ? 'chevron-left' : 'chevron-right'"
                  [size]="18"
                  [label]="small() ? t.toPeople(row.from) : t.toAutomatic(row.from)"
                />
              </button>
              @if (row.canChange) {
                <button
                  type="button"
                  class="quiet"
                  tabindex="-1"
                  [title]="doneHint"
                  (click)="done.emit(row.key)"
                >
                  <dl-icon name="check" [size]="20" [label]="t.done(row.subject)" />
                </button>
              }
            </span>
          }
        </li>
      }
    </ul>
  `,
  styleUrl: "./arrived-group.css",
})
export class ArrivedGroup {
  protected readonly t = texts.lane.arrived;
  protected readonly list = texts.mail.list;
  protected readonly count = texts.mail.reading.count;
  protected readonly doneHint = withShortcut(texts.lane.actions.done, "mailArchive");

  private readonly clock = inject(Clock);
  private readonly plans = inject(PlanStore);
  private readonly actions = inject(MailActionsStore);

  readonly entries = input.required<readonly MailListEntry[]>();
  readonly checked = input<ReadonlySet<string>>(new Set());
  readonly activeKey = input<string | null>(null);
  /** Kleine Zeilen ohne Namensbild und Vorschau, für automatische Mails. */
  readonly small = input(false);
  /** Zeilen eines Ordners oder der Suche: ohne Knöpfe und ohne Ziehen auf die Zeitspur. */
  readonly plain = input(false);
  /** Name des Ordners einer Mail, wenn die Zeilen aus verschiedenen Ordnern kommen. */
  readonly folderName = input<((message: MessageSummary) => string | null) | null>(null);
  readonly labelledBy = input.required<string>();

  readonly opened = output<string>();
  readonly toggled = output<string>();
  readonly extended = output<string>();
  readonly focused = output<string>();
  readonly done = output<string>();
  readonly regrouped = output<string>();

  protected readonly rows = computed(() => {
    const now = this.clock.now();
    return this.entries().map((entry) => {
      const { latest } = entry;
      const from = latest.fromName || latest.fromAddress || texts.mail.unknownSender;
      return {
        key: entry.key,
        accountId: latest.accountId,
        plan: this.plans.keyOf(latest),
        canChange: this.actions.canChange(latest),
        subject: entrySubject(entry),
        from,
        initials: initials(from),
        hue: avatarHue(latest.fromAddress?.toLowerCase() ?? from),
        preview: latest.preview ?? "",
        categories: latest.categories,
        labels: entry.labels,
        unread: entry.unreadCount > 0,
        count: entry.messageCount > 1 ? entry.messageCount : null,
        hasAttachments: entry.hasAttachments,
        isFlagged: entry.isFlagged,
        isDraft: entry.draft !== undefined,
        // Was sich ohnehin nur öffnen lässt, braucht keine Auswahl.
        canPick: !entry.draft || this.actions.canDeleteRow(entry),
        folder: this.folderName()?.(latest) ?? null,
        receivedAt: latest.receivedAt,
        received: receivedLabel(latest.receivedAt, now),
        receivedFull: receivedFull(latest.receivedAt),
      };
    });
  });

  protected readonly tabbable = computed(() => {
    const rows = this.rows();
    const active = this.activeKey();
    return (rows.find((r) => r.key === active) ?? rows[0])?.key;
  });

  protected drag(event: DragEvent, plan: string): void {
    startMailDrag(event, plan, (event.currentTarget as Element).querySelector(".subject"));
  }

  protected choose(event: MouseEvent, key: string): void {
    if (event.shiftKey) {
      this.extended.emit(key);
    } else if (event.ctrlKey || event.metaKey) {
      this.toggled.emit(key);
    } else {
      this.opened.emit(key);
    }
  }

  protected pick(event: MouseEvent, key: string): void {
    if (event.shiftKey) {
      this.extended.emit(key);
    } else {
      this.toggled.emit(key);
    }
  }
}
