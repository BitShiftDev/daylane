import { Component, computed, inject, input, output, resource } from "@angular/core";

import { Clock } from "../../shared/clock";
import { describeError } from "../../shared/command-error";
import { pause } from "../../shared/pause";
import { texts } from "../../texts/texts";
import { CalendarAccount } from "../account/own-account";
import { SessionStore } from "../account/session-store";
import { resourceError } from "../mail/mail-store";
import { parseRecipients } from "../mail/recipients";
import { SettingsStore } from "../settings/settings-store";
import {
  Block,
  Invitee,
  OriginalEvent,
  Span,
  barPlace,
  commonTimes,
  dayScale,
  describeAvailability,
  describeSpan,
  inviteeTimes,
  queryWindow,
  summarize,
} from "./attendee-times-model";
import { AttendeeTimes, CalendarApi } from "./calendar-api";
import { systemTimeZone } from "./calendar-time";
import { busyTimes } from "./own-busy";

/** So lange nach der letzten Eingabe fragt das Formular nach. */
const QUERY_DELAY_MS = 500;

/**
 * Wer von den Eingeladenen zur Zeit des Termins kann: je Person eine Zeile mit
 * dem Tag als Balken, und andere Zeiten, wenn es nicht passt. Fragt den
 * Anbieter erst, wenn jemand eingeladen ist; geht das nicht, bleibt der Rest
 * des Formulars davon unberührt. In der eigenen Zeile zählen auch die Termine
 * der anderen eigenen Konten.
 */
@Component({
  selector: "app-attendee-times",
  templateUrl: "./attendee-times.html",
  styleUrl: "./attendee-times.css",
})
export class AttendeeTimesPanel {
  protected readonly t = texts.calendar.times;
  protected readonly retryLabel = texts.common.retry;

  private readonly api = inject(CalendarApi);
  private readonly session = inject(CalendarAccount);
  private readonly accounts = inject(SessionStore);
  private readonly settings = inject(SettingsStore);
  private readonly clock = inject(Clock);

  /** Konto, aus dem eingeladen wird; ohne Angabe das gezeigte. */
  readonly accountId = input<string>();
  /** Empfängerzeilen aus dem Formular. */
  readonly required = input.required<string>();
  readonly optional = input.required<string>();
  /** Beginn und Ende als Zeitpunkte; `null`, solange die Angaben unvollständig sind. */
  readonly event = input.required<Span | null>();
  readonly timeZone = input(systemTimeZone());
  /** Der Termin vor der Änderung; `null` bei einem neuen. */
  readonly original = input<OriginalEvent | null>(null);
  /** Andere Zeiten vorschlagen; aus, wenn sich der Tag nicht ändern lässt. */
  readonly suggest = input(true);
  /** Der Termin wiederholt sich; geprüft wird nur der eine. */
  readonly repeats = input(false);

  /** Eine vorgeschlagene Zeit wurde gewählt. */
  readonly picked = output<Span>();

  private readonly account = computed(() => {
    const id = this.accountId();
    return (id && this.accounts.find(id)) || this.session.account();
  });

  /** Eingeladene ohne Doppelte, davor das eigene Konto; leer, solange niemand eingeladen ist. */
  private readonly people = computed<Invitee[]>(
    () => {
      const own = this.account()?.email;
      const seen = new Set(own ? [own.toLowerCase()] : []);
      const others: Invitee[] = [];
      for (const line of [this.required(), this.optional()]) {
        for (const { name, address } of parseRecipients(line).recipients) {
          if (address && !seen.has(address.toLowerCase())) {
            seen.add(address.toLowerCase());
            others.push({ address, name: name ?? address, self: false });
          }
        }
      }
      return own && others.length > 0
        ? [{ address: own, name: this.t.you, self: true }, ...others]
        : others;
    },
    { equal: sameJson },
  );

  /** Was zu fragen ist; bleibt gleich, solange sich nur die Uhrzeit ändert. */
  private readonly query = computed(
    () => {
      const accountId = this.account()?.id;
      const event = this.event();
      const window = event && queryWindow(event, this.timeZone());
      const addresses = this.people().map((p) => p.address);
      return accountId && window && addresses.length > 0
        ? { accountId, addresses, window, others: this.otherIds() }
        : undefined;
    },
    { equal: sameJson },
  );

  protected readonly answers = resource({
    params: () => this.query(),
    loader: async ({ params, abortSignal }) => {
      await pause(QUERY_DELAY_MS, abortSignal);
      const { accountId, addresses, window, others } = params;
      const [answers, own] = await Promise.all([
        this.api.attendeeTimes(accountId, addresses, window.start, window.end),
        Promise.all(others.map((id) => this.busyIn(id, window))),
      ]);
      return { answers, own };
    },
  });

  protected readonly error = computed(() => {
    const error = resourceError(this.answers.error());
    return error && describeError(error);
  });

  private readonly times = computed(() => {
    const event = this.event();
    if (!event || !this.answers.hasValue()) {
      return null;
    }
    const { answers, own } = this.answers.value();
    return inviteeTimes(this.people(), answers, event, this.original(), own);
  });

  protected readonly summary = computed(() => {
    const times = this.times();
    return times && summarize(times);
  });

  protected readonly scale = computed(() => {
    const event = this.event();
    return event && this.query() ? dayScale(event, this.timeZone()) : null;
  });

  protected readonly eventBar = computed(() => {
    const [event, scale] = [this.event(), this.scale()];
    return event && scale && barPlace(event, scale);
  });

  protected readonly rows = computed(() => {
    const [event, scale, times] = [this.event(), this.scale(), this.times()];
    if (!event || !scale) {
      return [];
    }
    return this.people().map((person, i) => {
      const known = times?.[i];
      return {
        address: person.address,
        name: person.name,
        availability: known?.availability ?? "loading",
        text: known ? describeAvailability(known, event, this.timeZone()) : "",
        bars: (known?.blocks ?? []).flatMap((block: Block) => {
          const place = barPlace(block, scale);
          return place ? [{ ...place, status: block.status }] : [];
        }),
      };
    });
  });

  /** Andere Zeiten, nur wenn die gewählte nicht allen passt; `null` ohne Anlass. */
  protected readonly alternatives = computed(() => {
    const [event, times] = [this.event(), this.times()];
    if (
      !event ||
      !times ||
      !this.suggest() ||
      times.every((p) => p.availability === "free" || p.availability === "hidden")
    ) {
      return null;
    }
    return commonTimes(times, event, this.timeZone(), this.clock.now()).map((span) => ({
      span,
      label: describeSpan(span, this.timeZone()),
    }));
  });

  protected retry(): void {
    this.answers.reload();
  }

  /** Die übrigen eigenen Konten mit Kalender: Auch wer dort einen Termin hat, kann nicht. */
  private otherIds(): string[] {
    const accountId = this.account()?.id;
    return this.session.accounts().map((a) => a.id).filter((id) => id !== accountId);
  }

  /** Was in einem anderen eigenen Konto belegt ist, aus der lokalen Datenbank. */
  private async busyIn(accountId: string, { start, end }: Span): Promise<AttendeeTimes> {
    const { events } = await this.api.calendarEvents(accountId, start, end);
    const hidden = this.settings.settings().calendar.hiddenCalendars;
    return {
      address: this.accounts.find(accountId)?.email ?? "",
      busy: busyTimes(events.filter((e) => !hidden.includes(e.calendarId))),
    };
  }
}

function sameJson(a: unknown, b: unknown): boolean {
  return JSON.stringify(a) === JSON.stringify(b);
}
