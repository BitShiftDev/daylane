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
  joinUrl: string | null;
  categories: string[];
  responseRequested: boolean;
  reminderMinutes: number | null;
}

export interface CalendarSyncSummary {
  calendarsChanged: number;
  eventsChanged: number;
}

/** Wiederholung eines neuen Termins, ausgehend von seinem Beginn. */
export interface Recurrence {
  kind: "daily" | "weekly" | "monthly" | "yearly";
  interval: number;
  /** Letzter möglicher Tag `YYYY-MM-DD`; `null` ohne Ende. */
  until: string | null;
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
  syncCalendar(): Promise<CalendarSyncSummary> {
    return invoke("sync_calendar");
  }

  calendars(): Promise<CalendarSummary[]> {
    return invoke("calendars");
  }

  /** Termine aller Kalender, die `[start, end)` berühren. */
  calendarEvents(start: Date, end: Date): Promise<CalendarEvents> {
    return invoke("calendar_events", { start: start.toISOString(), end: end.toISOString() });
  }

  eventDetail(eventId: string): Promise<EventDetail> {
    return invoke("event_detail", { eventId });
  }

  /** Legt einen Termin an und gibt seine lokale ID zurück. */
  createEvent(event: EventInput): Promise<string> {
    return invoke("create_event", { event });
  }

  updateEvent(eventId: string, scope: EditScope, event: EventInput): Promise<void> {
    return invoke("update_event", { eventId, scope, event });
  }

  deleteEvent(eventId: string, scope: EditScope): Promise<void> {
    return invoke("delete_event", { eventId, scope });
  }

  respondToEvent(
    eventId: string,
    scope: EditScope,
    response: EventResponse,
    comment: string | null,
    sendResponse: boolean,
  ): Promise<void> {
    return invoke("respond_to_event", { eventId, scope, response, comment, sendResponse });
  }

  /** Eigene Änderungen, die noch nicht beim Anbieter sind, älteste zuerst. */
  calendarChanges(): Promise<CalendarChange[]> {
    return invoke("calendar_changes");
  }

  retryCalendarChange(id: string): Promise<void> {
    return invoke("retry_calendar_change", { id });
  }

  discardCalendarChange(id: string): Promise<void> {
    return invoke("discard_calendar_change", { id });
  }
}
