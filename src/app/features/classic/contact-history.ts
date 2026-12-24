import { Component, computed, inject, input, linkedSignal, resource } from "@angular/core";

import { Clock } from "../../shared/clock";
import { describeError } from "../../shared/command-error";
import { Icon } from "../../shared/icons/icon";
import { texts } from "../../texts/texts";
import { AccountTag } from "../account/account-tag";
import { SessionStore } from "../account/session-store";
import { describeWhen, eventTitle } from "../calendar/calendar-format";
import { CalendarStore } from "../calendar/calendar-store";
import type { ContactDetail } from "../contacts/contacts-api";
import type { EventSummary } from "../calendar/calendar-api";
import { PersonHistories } from "../lane/person-histories";
import { PersonMail, personSections } from "../lane/person-sections";
import { dayName } from "../lane/plan-format";
import type { MessageSummary } from "../mail/mail-api";
import { MailStore, resourceError } from "../mail/mail-store";
import { receivedFull, receivedLabel } from "../mail/received-label";
import { conversationSubject } from "../mail/subject";
import { NotificationRouter } from "../workspace/notification-router";
import { ClassicNavigator } from "./classic-navigator";

/** So viele Zeilen zeigt ein Abschnitt zuerst und mit jedem „Weitere anzeigen“ mehr. */
export const HISTORY_STEP = 5;

/** Nächste gemeinsame Termine und letzte Mails eines Kontakts, aus der lokalen Datenbank. */
@Component({
  selector: "app-contact-history",
  imports: [AccountTag, Icon],
  template: `
    @if (error(); as error) {
      <p class="none" role="alert">{{ describeError(error) }}</p>
    } @else if (sections(); as s) {
      <section aria-labelledby="history-events">
        <h3 id="history-events">Nächste Termine</h3>
        <ul>
          @for (row of s.events; track row.key) {
            <li>
              <button type="button" (click)="openEvent(row.event)">
                <dl-icon name="calendar" [size]="16" [style.color]="row.color" />
                <b>{{ row.title }} <app-account-tag [accountId]="row.accountId" /></b>
                <time [title]="row.whenFull">{{ row.when }}</time>
                <span class="detail">{{ row.detail }}</span>
              </button>
            </li>
          } @empty {
            <li class="none">Kein gemeinsamer Termin in Sicht.</li>
          }
        </ul>
        @if (s.moreEvents) {
          <button type="button" class="quiet more" (click)="more('events')">
            Weitere Termine anzeigen
          </button>
        }
      </section>
      <section aria-labelledby="history-mails">
        <h3 id="history-mails">Letzte Mails</h3>
        <ul>
          @for (row of s.mails; track row.key) {
            <li>
              <button type="button" (click)="openMail(row.message)">
                <dl-icon name="mail" [size]="16" />
                <b [class.unread]="!row.message.isRead">
                  {{ row.title }}
                  @if (row.count > 1) {
                    <span class="count" [title]="row.count + ' Mails'">{{ row.count }}</span>
                  }
                  <app-account-tag [accountId]="row.message.accountId" />
                </b>
                <time [title]="row.whenFull">{{ row.when }}</time>
                <span class="detail">{{ row.detail }}</span>
              </button>
            </li>
          } @empty {
            <li class="none">Noch keine Mails.</li>
          }
        </ul>
        @if (s.moreMails) {
          <button type="button" class="quiet more" (click)="more('mails')">
            Weitere Mails anzeigen
          </button>
        }
      </section>
    } @else if (addresses().length === 0) {
      <p class="none">
        Ohne Mailadresse lassen sich Mails und Termine nicht zuordnen. Ergänze sie unter „Bearbeiten“.
      </p>
    }
  `,
  styles: `
    :host {
      display: grid;
      flex: 1.3 1 20rem;
      align-content: start;
      gap: 1.4rem;
      min-width: 0;
    }
    h3 {
      margin: 0 0 0.3rem;
      font-size: 1rem;
    }
    ul {
      margin: 0 -0.6rem;
      padding: 0;
      list-style: none;
    }
    li button {
      display: grid;
      grid-template-columns: auto minmax(0, 1fr) auto;
      gap: 0.05rem 0.6rem;
      width: 100%;
      padding: 0.45rem 0.6rem;
      border: 0;
      background: none;
      line-height: 1.4;
      text-align: start;
    }
    li button:hover {
      background: var(--surface);
    }
    li button:focus-visible {
      outline-offset: -2px;
    }
    dl-icon {
      margin-top: 0.1rem;
      color: var(--muted);
    }
    b,
    .detail {
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
    }
    b {
      font-weight: 500;
    }
    b.unread {
      font-weight: 700;
    }
    .count,
    time,
    .detail,
    .none {
      color: var(--muted);
    }
    .count {
      margin-left: 0.2rem;
      font-size: 0.87em;
      font-weight: 500;
    }
    time {
      font-size: 0.93em;
    }
    .detail {
      grid-column: 2 / -1;
    }
    .none {
      margin: 0;
    }
    li.none {
      padding: 0.3rem 0.6rem;
    }
    .more {
      margin-left: -0.6rem;
      padding: 0.35rem 0.6rem;
      color: var(--accent);
    }
    .more:hover {
      background: var(--surface);
    }
  `,
})
export class ContactHistory {
  readonly contact = input.required<ContactDetail>();

  private readonly histories = inject(PersonHistories);
  private readonly calendar = inject(CalendarStore);
  private readonly mail = inject(MailStore);
  private readonly session = inject(SessionStore);
  private readonly navigator = inject(ClassicNavigator);
  private readonly clock = inject(Clock);
  private readonly router = inject(NotificationRouter);

  protected readonly describeError = describeError;

  protected readonly addresses = computed(
    () => this.contact().emailAddresses.flatMap((e) => (e.address ? [e.address] : [])),
    { equal: (a, b) => a.join("\n") === b.join("\n") },
  );
  private readonly key = computed(() => this.addresses().join("\n"));

  private readonly history = resource({
    params: () => {
      const accounts = this.session.shownIds();
      const addresses = this.addresses();
      return accounts.length > 0 && addresses.length > 0
        ? { accounts, addresses, revision: this.mail.revision(), events: this.calendar.sync.lastSync() }
        : undefined;
    },
    loader: async ({ params }) => ({
      of: params.addresses.join("\n"),
      ...(await this.histories.read(params.accounts, params.addresses)),
    }),
  });
  protected readonly error = computed(() => resourceError(this.history.error()));

  /** Bleibt beim Neulesen stehen, aber nicht für einen anderen Kontakt. */
  private readonly loaded = linkedSignal<
    ReturnType<typeof this.history.value>,
    ReturnType<typeof this.history.value>
  >({
    source: () => (this.history.hasValue() ? this.history.value() : undefined),
    computation: (current, previous) => current ?? previous?.value,
  });

  private readonly limits = linkedSignal({
    source: this.key,
    computation: () => ({ events: HISTORY_STEP, mails: HISTORY_STEP }),
  });

  protected readonly sections = computed(() => {
    const history = this.loaded();
    if (!history || history.of !== this.key()) {
      return null;
    }
    const now = this.clock.now();
    const hidden = this.calendar.hidden();
    // „Offen“ gibt es nur in der Zeitspur; ohne Beginn und Plätze zählt jede Mail zu „Bisher“.
    const { upcoming, past } = personSections(history, {
      now,
      inInbox: () => false,
      isRecent: () => false,
      planOf: () => undefined,
      colors: new Map([...this.calendar.colors()].filter(([id]) => !hidden.has(id))),
    });
    const mails = past.filter((item): item is PersonMail => item.kind === "mail");
    const limits = this.limits();
    return {
      events: upcoming.slice(0, limits.events).map(({ key, event, color }) => {
        const when = describeWhen(event);
        // Ganztägige beginnen um Mitternacht in UTC; es zählt nur ihr Datum.
        const day = new Date(event.isAllDay ? `${event.start.slice(0, 10)}T00:00:00` : event.start);
        return {
          key,
          color,
          event,
          accountId: this.calendar.accountOf(event),
          title: eventTitle(event),
          detail: [when.time, event.location].filter(Boolean).join(", "),
          when: dayName(day, now),
          whenFull: when.date,
        };
      }),
      moreEvents: upcoming.length > limits.events,
      mails: mails.slice(0, limits.mails).map(({ key, message, count, at }) => ({
        key,
        message,
        count,
        title: conversationSubject(message.subject) || texts.common.noSubject,
        detail: (this.session.isOwn(message) ? "Du: " : "") + (message.preview ?? ""),
        when: receivedLabel(at, now),
        whenFull: receivedFull(at),
      })),
      moreMails: mails.length > limits.mails,
    };
  });

  protected more(section: "events" | "mails"): void {
    this.limits.update((l) => ({ ...l, [section]: l[section] + HISTORY_STEP }));
  }

  protected openEvent(event: EventSummary): void {
    this.router.showEvent(event);
  }

  protected openMail(message: MessageSummary): void {
    this.navigator.openMail(message, this.addresses()[0]);
  }
}
