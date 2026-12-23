import { Service } from "@angular/core";
import { invoke } from "@tauri-apps/api/core";

import type { MessageBody, Recipient } from "../mail/mail-api";

/** Spiegel der Rust-Typen in `src-tauri/src/commands/calendar.rs`. */
export interface CalendarSummary {
  id: string;
  name: string;
  /** Farbname des Anbieters wie `lightBlue` oder `auto`. */
  color: string | null;
  /** Vom Benutzer gewählte Farbe `#rrggbb`. */
  hexColor: string | null;
  isDefault: boolean;
  canEdit: boolean;
  /** Teams-Besprechungen lassen sich darin anlegen. */
  teamsMeetings: boolean;
}

/** Antwort auf eine Einladung, wie Graph sie nennt. */
export type ResponseStatus =
  | "none"
  | "organizer"
  | "tentativelyAccepted"
  | "accepted"
  | "declined"
  | "notResponded";

export type ShowAs = "free" | "tentative" | "busy" | "oof" | "workingElsewhere" | "unknown";

export interface EventSummary {
  id: string;
  calendarId: string;
  subject: string | null;
  /** UTC, `YYYY-MM-DDTHH:MM:SSZ`; ganztägig Mitternacht UTC des ersten Tags. */
  start: string;
  /** Ende, ausschließlich; ganztägig Mitternacht UTC nach dem letzten Tag. */
  end: string;
  isAllDay: boolean;
  location: string | null;
  showAs: ShowAs | null;
  responseStatus: ResponseStatus | null;
  isCancelled: boolean;
  /** Vorkommen oder Ausnahme einer Serie. */
  isRecurring: boolean;
  isOnlineMeeting: boolean;
  isOrganizer: boolean;
  isPrivate: boolean;
  /** Eine eigene Änderung an diesem Termin oder seiner Serie wartet noch auf den Anbieter. */
  isPending: boolean;
}

export interface CalendarEvents {
  events: EventSummary[];
  /** Zeitraum, für den Termine abgeglichen werden; außerhalb gibt es keine. */
  syncedFrom: string;
  syncedUntil: string;
}

export interface Attendee {
  name: string | null;
  address: string | null;
  kind: "required" | "optional" | "resource" | null;
  response: ResponseStatus | null;
}

export interface EventDetail {
  organizer: Recipient | null;
  attendees: Attendee[];
  /** Unverändert vom Anbieter; HTML ist noch nicht bereinigt. */
  body: MessageBody | null;
  /**
   * HTML der Beschreibung ohne die Einwahl einer Online-Besprechung, zum
   * Bearbeiten; `null`, wenn keine darin steht. Der Kern hängt sie wieder an.
   */
  ownHtml: string | null;
  joinUrl: string | null;
  categories: string[];
  responseRequested: boolean;
  reminderMinutes: number | null;
}

/** Eine belegte Zeit einer Person, ohne Titel und Ort. */
export interface BusyTime {
  /** UTC, `YYYY-MM-DDTHH:MM:SSZ`; Ende ausschließlich. */
  start: string;
  end: string;
  /** `unknown`: belegt, aber der Anbieter sagt nicht, wie. */
  status: "tentative" | "busy" | "oof" | "unknown";
}

/** Spiegel von `AttendeeTimes` in `src-tauri/src/commands/availability.rs`. */
export interface AttendeeTimes {
  address: string;
  /** `null`, wenn der Anbieter die Zeiten nicht zeigt. */
  busy: BusyTime[] | null;
}

export interface CalendarSyncSummary {
  calendarsChanged: number;
  eventsChanged: number;
}

/** Wochentage, wie Graph sie schreibt, Montag zuerst. */
export const WEEKDAYS = [
  "monday",
  "tuesday",
  "wednesday",
  "thursday",
  "friday",
  "saturday",
  "sunday",
] as const;
export type Weekday = (typeof WEEKDAYS)[number];

/** Wiederholung eines neuen Termins, ausgehend von seinem Beginn. */
export interface Recurrence {
  kind: "daily" | "weekly" | "monthly" | "yearly";
  /** Jeder wievielte Tag, jede wievielte Woche usw. */
  interval: number;
  /** Tage einer wöchentlichen Serie samt dem des Beginns; sonst leer. */
  weekdays: Weekday[];
  /** Letzter möglicher Tag `YYYY-MM-DD`. */
  until: string | null;
  /** Anzahl der Termine, statt `until`; ohne beides endet die Serie nicht. */
  count: number | null;
}

export interface AttendeeInput {
  name: string | null;
  address: string;
  optional: boolean;
}

/** Ein Termin zum Anlegen oder Ändern, Spiegel von `EventInput` im Kern. */
export interface EventInput {
  /** Kalender für neue Termine; `null` für den Standardkalender. */
  calendarId: string | null;
  subject: string;
  isAllDay: boolean;
  /** Ortszeit `YYYY-MM-DDTHH:MM:SS` in `timeZone`; ganztägig Mitternacht, Ende am Tag danach. */
  start: string;
  end: string;
  /** Dieselben Zeitpunkte in UTC für die lokale Kopie. */
  startUtc: string;
  endUtc: string;
  /** IANA-Name wie `Europe/Berlin`. */
  timeZone: string;
  location: string;
  /** HTML der Beschreibung; `null` heißt beim Ändern „unverändert“. */
  bodyHtml: string | null;
  attendees: AttendeeInput[];
  showAs: Exclude<ShowAs, "unknown">;
  isPrivate: boolean;
  /** Minuten vor Beginn; `null` ohne Erinnerung. */
  reminderMinutes: number | null;
  /** Nur beim Anlegen. */
  recurrence: Recurrence | null;
  /** Als Teams-Besprechung; abschalten lässt sie sich nachträglich nicht. */
  isOnlineMeeting: boolean;
}

/** Was eine Änderung an einem Serientermin betrifft. */
export type EditScope = "occurrence" | "series";

/** Antwort auf eine Einladung. */
export type EventResponse = "accept" | "tentativelyAccept" | "decline";

/** Eine eigene Änderung, die noch nicht beim Anbieter ist. */
export interface CalendarChange {
  id: string;
  kind: "create" | "update" | "delete" | "respond";
  subject: string;
  status: "queued" | "failed";
  attempts: number;
  lastError: string | null;
  createdAt: string;
  nextAttemptAt: string;
}

/** Zugriff auf die Kalender-Kommandos des Rust-Kerns. */
@Service()
export class CalendarApi {
  /** Gleicht alle Kalender und ihre Termine ab. */
  syncCalendar(accountId: string): Promise<CalendarSyncSummary> {
    return invoke("sync_calendar", { accountId });
  }

  calendars(accountId: string): Promise<CalendarSummary[]> {
    return invoke("calendars", { accountId });
  }

  /** Termine aller Kalender, die `[start, end)` berühren. */
  calendarEvents(accountId: string, start: Date, end: Date): Promise<CalendarEvents> {
    return invoke("calendar_events", {
      accountId,
      start: start.toISOString(),
      end: end.toISOString(),
    });
  }

  eventDetail(accountId: string, eventId: string): Promise<EventDetail> {
    return invoke("event_detail", { accountId, eventId });
  }

  /** Belegte Zeiten im Zeitraum `[start, end)`, je Adresse eine Antwort; nur online. */
  attendeeTimes(
    accountId: string,
    addresses: string[],
    start: Date,
    end: Date,
  ): Promise<AttendeeTimes[]> {
    return invoke("attendee_times", {
      accountId,
      addresses,
      start: start.toISOString(),
      end: end.toISOString(),
    });
  }

  /** Legt einen Termin an und gibt seine lokale ID zurück. */
  createEvent(accountId: string, event: EventInput): Promise<string> {
    return invoke("create_event", { accountId, event });
  }

  updateEvent(
    accountId: string,
    eventId: string,
    scope: EditScope,
    event: EventInput,
  ): Promise<void> {
    return invoke("update_event", { accountId, eventId, scope, event });
  }

  deleteEvent(accountId: string, eventId: string, scope: EditScope): Promise<void> {
    return invoke("delete_event", { accountId, eventId, scope });
  }

  respondToEvent(
    accountId: string,
    eventId: string,
    scope: EditScope,
    response: EventResponse,
    comment: string | null,
    sendResponse: boolean,
  ): Promise<void> {
    return invoke("respond_to_event", {
      accountId,
      eventId,
      scope,
      response,
      comment,
      sendResponse,
    });
  }

  /** Eigene Änderungen, die noch nicht beim Anbieter sind, älteste zuerst. */
  calendarChanges(accountId: string): Promise<CalendarChange[]> {
    return invoke("calendar_changes", { accountId });
  }

  retryCalendarChange(accountId: string, id: string): Promise<void> {
    return invoke("retry_calendar_change", { accountId, id });
  }

  discardCalendarChange(accountId: string, id: string): Promise<void> {
    return invoke("discard_calendar_change", { accountId, id });
  }
}
