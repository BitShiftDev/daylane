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
}
