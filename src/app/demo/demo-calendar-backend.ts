import type { ChangeAction, PendingChange } from "../features/areas/pending-changes-api";
import type {
  AttendeeTimes,
  BusyTime,
  CalendarEvents,
  EditScope,
  EventDetail,
  EventInput,
  EventResponse,
  EventSummary,
  Recurrence,
} from "../features/calendar/calendar-api";
import { WEEKDAYS } from "../features/calendar/calendar-api";
import { CALENDAR_CHANGES_EVENT } from "../features/calendar/calendar-store";
import { addDays, splitWall, wallToUtc } from "../features/calendar/calendar-time";
import { weekdayOf } from "../features/calendar/event-form-model";
import type { CommandError } from "../shared/command-error";
import type { DemoAccount } from "./demo-accounts";
import { demoEventDetail } from "./demo-calendar";
import { emitForAccount } from "./demo-events";
import { isRejected, say } from "./demo-text";

/** So lange „übermittelt“ die Demo eine Änderung an den Anbieter. */
const APPLY_DELAY_MS = 1500;
/** So viele Termine einer neuen Serie zeigt die Demo höchstens. */
const MAX_OCCURRENCES = 60;
/** Beitrittslink neuer Teams-Besprechungen, sobald sie „übermittelt“ sind. */
const JOIN_URL = "https://teams.example.org/l/meetup/demo-neu";

const RESPONSE_STATUS: Record<EventResponse, EventSummary["responseStatus"]> = {
  accept: "accepted",
  tentativelyAccept: "tentativelyAccepted",
  decline: "declined",
};

/** Zustand vor einer Änderung, damit „Verwerfen“ ihn wiederherstellt. */
interface Snapshot {
  events: EventSummary[];
  details: Map<string, EventDetail>;
}

/**
 * Kalender des Demo-Modus mit eigenen Änderungen wie im Rust-Kern: Sie wirken
 * sofort, warten kurz als „Wird abgeglichen …“ und gelten dann
 * als angenommen. Einen Titel mit „abgelehnt“ lehnt die Demo beim ersten
 * Versuch ab wie Graph, so lassen sich „Erneut versuchen“ und „Verwerfen“
 * prüfen. Offline bleiben
 * Änderungen in der Warteschlange.
 */
export class DemoCalendarBackend {
  private events: EventSummary[];
  private details = new Map<string, EventDetail>();
  /** Serie je Termin; Vorkommen derselben Serie teilen den Schlüssel. */
  private readonly series = new Map<string, string>();
  private readonly changes: (PendingChange & { snapshot: Snapshot; eventIds: string[] })[] = [];
  private nextId = 1;
  /** Der lokale Kalender eines IMAP-Kontos: Änderungen gelten sofort, ohne Anbieter. */
  private readonly local: boolean;

  constructor(
    private readonly data: DemoAccount,
    private readonly offline: boolean,
  ) {
    this.local = data.calendars.some((c) => c.isLocal);
    this.events = [...data.events];
    for (const e of this.events) {
      if (e.isRecurring) {
        this.series.set(e.id, e.id.replace(/-[^-]*$/, ""));
      }
    }
  }

  /** Termine, die `[start, end)` berühren; Zeitraum des Abgleichs wie im Kern. */
  calendarEvents(start: string, end: string): CalendarEvents {
    const from = new Date(start).getTime();
    const until = new Date(end).getTime();
    const now = new Date();
    const first = (months: number) =>
      new Date(Date.UTC(now.getUTCFullYear(), now.getUTCMonth() + months, 1))
        .toISOString()
        .replace(/\.\d{3}Z$/, "Z");
    const touches = (e: EventSummary) => {
      const s = new Date(e.start).getTime();
      const t = new Date(e.end).getTime();
      return s < until && (t > from || (s === t && s >= from));
    };
    return {
      // Kopien, wie sie über IPC ankämen.
      events: this.events
        .filter(touches)
        .sort((a, b) => a.start.localeCompare(b.start))
        .map((e) => ({ ...e })),
      syncedFrom: first(this.local ? -60 : -3),
      syncedUntil: first(this.local ? 61 : 13),
    };
  }

  hasEvents(): boolean {
    return this.events.length > 0;
  }

  /** Termine, an denen jemand teilnimmt, auf den `known` passt. */
  eventsWith(known: (address: string | null) => boolean): EventSummary[] {
    return this.events
      .filter((e) => {
        const { organizer, attendees } = this.eventDetail(e.id);
        return [organizer, ...attendees].some((p) => known(p?.address ?? null));
      })
      .sort((a, b) => a.start.localeCompare(b.start))
      .map((e) => ({ ...e }));
  }

  /**
   * Belegte Zeiten wie von `getSchedule`: die Termine der Demo, dazu erfundene
   * je Person. Außerhalb von `example.org` und `example.com` ist nichts zu sehen.
   */
  attendeeTimes(addresses: string[], start: string, end: string): AttendeeTimes[] {
    return addresses.map((address) => {
      const key = address.toLowerCase();
      if (!/@example\.(org|com)$/.test(key)) {
        return { address, busy: null };
      }
      const own = key === this.data.account.email.toLowerCase();
      const events = own
        ? this.events.filter((e) => e.calendarId === "cal-default" && e.responseStatus !== "declined")
        : this.eventsWith((a) => a?.toLowerCase() === key);
      const busy = [...events.flatMap(busyTime), ...(own ? [] : inventedTimes(key, start, end))]
        .filter((b) => b.start < toUtc(new Date(end)) && b.end > toUtc(new Date(start)))
        .sort((a, b) => a.start.localeCompare(b.start));
      return { address, busy };
    });
  }

  eventDetail(id: string): EventDetail {
    return structuredClone(this.details.get(id) ?? demoEventDetail(id, this.data.account));
  }

  createEvent(input: EventInput): string {
    const snapshot = this.snapshot();
    const id = `local:demo-${this.nextId++}`;
    const base: EventSummary = {
      id,
      calendarId: input.calendarId ?? "cal-default",
      subject: input.subject,
      start: input.startUtc,
      end: input.endUtc,
      isAllDay: input.isAllDay,
      location: input.location || null,
      showAs: input.showAs,
      responseStatus: "organizer",
      isCancelled: false,
      isRecurring: input.recurrence !== null,
      isOnlineMeeting: input.isOnlineMeeting,
      isOrganizer: true,
      isPrivate: input.isPrivate,
      isPending: !this.local,
    };
    const created = input.recurrence ? this.occurrences(base, input) : [base];
    this.events.push(...created);
    const detail: EventDetail = {
      organizer: { name: this.data.account.displayName, address: this.data.account.email },
      attendees: input.attendees.map((a) => ({
        name: a.name,
        address: a.address,
        kind: a.optional ? "optional" : "required",
        response: "none",
      })),
      body: input.bodyHtml ? { contentType: "html", content: input.bodyHtml } : null,
      ownHtml: null,
      joinUrl: null,
      categories: [],
      responseRequested: true,
      reminderMinutes: input.reminderMinutes,
    };
    for (const e of created) {
      this.details.set(e.id, detail);
      if (input.recurrence) {
        this.series.set(e.id, id);
      }
    }
    this.queue("create", input.subject, created.map((e) => e.id), snapshot);
    return created[0].id;
  }

  updateEvent(eventId: string, scope: EditScope, input: EventInput): void {
    const event = this.find(eventId);
    const snapshot = this.snapshot();
    const targets = this.targets(event, scope);
    const delta = new Date(input.startUtc).getTime() - new Date(event.start).getTime();
    const duration = new Date(input.endUtc).getTime() - new Date(input.startUtc).getTime();
    for (const e of targets) {
      Object.assign(e, {
        subject: input.subject,
        location: input.location || null,
        showAs: input.showAs,
        isPrivate: input.isPrivate,
        isOnlineMeeting: e.isOnlineMeeting || input.isOnlineMeeting,
        isPending: !this.local,
      });
      if (scope === "series") {
        const start = new Date(new Date(e.start).getTime() + delta);
        e.start = toUtc(start);
        e.end = toUtc(new Date(start.getTime() + duration));
      } else {
        Object.assign(e, { start: input.startUtc, end: input.endUtc, isAllDay: input.isAllDay });
      }
      const before = this.eventDetail(e.id);
      this.details.set(e.id, {
        ...before,
        attendees: input.attendees.map((a) => ({
          name: a.name,
          address: a.address,
          kind: a.optional ? "optional" : "required",
          response:
            before.attendees.find((b) => b.address?.toLowerCase() === a.address.toLowerCase())
              ?.response ?? "none",
        })),
        body: input.bodyHtml === null ? before.body : { contentType: "html", content: input.bodyHtml },
        reminderMinutes: input.reminderMinutes,
      });
    }
    this.queue("update", input.subject, targets.map((e) => e.id), snapshot);
  }

  deleteEvent(eventId: string, scope: EditScope): void {
    const event = this.find(eventId);
    const snapshot = this.snapshot();
    const gone = new Set(this.targets(event, scope).map((e) => e.id));
    this.events = this.events.filter((e) => !gone.has(e.id));
    this.queue("delete", event.subject ?? "", [], snapshot);
  }

  respondToEvent(eventId: string, scope: EditScope, response: EventResponse): void {
    const event = this.find(eventId);
    const snapshot = this.snapshot();
    const targets = this.targets(event, scope);
    for (const e of targets) {
      e.responseStatus = RESPONSE_STATUS[response];
      e.isPending = true;
    }
    this.queue("respond", event.subject ?? "", targets.map((e) => e.id), snapshot);
  }

  list(): PendingChange[] {
    return this.changes.map(({ snapshot: _snapshot, eventIds: _ids, ...change }) => change);
  }

  retry(id: string): void {
    const change = this.changes.find((c) => c.id === id);
    if (!change) {
      throw { kind: "notFound", message: say({
        de: "Die Änderung wartet nicht mehr.",
        en: "The change is no longer pending.",
      }) } satisfies CommandError;
    }
    change.status = "queued";
    change.lastError = null;
    this.later(change.id);
  }

  discard(id: string): void {
    const index = this.changes.findIndex((c) => c.id === id);
    if (index < 0) {
      return;
    }
    const [change] = this.changes.splice(index, 1);
    this.events = change.snapshot.events;
    this.details = change.snapshot.details;
  }

  private find(id: string): EventSummary {
    const event = this.events.find((e) => e.id === id);
    if (!event) {
      throw { kind: "notFound", message: say({
        de: "Diesen Termin gibt es nicht mehr.",
        en: "This event no longer exists.",
      }) } satisfies CommandError;
    }
    return event;
  }

  private targets(event: EventSummary, scope: EditScope): EventSummary[] {
    const key = this.series.get(event.id);
    return scope === "series" && key
      ? this.events.filter((e) => this.series.get(e.id) === key)
      : [event];
  }

  private snapshot(): Snapshot {
    return {
      events: this.events.map((e) => ({ ...e })),
      details: new Map(this.details),
    };
  }

  /** Vorkommen einer neuen Serie, wie sie der Abgleich vom Anbieter brächte. */
  private occurrences(first: EventSummary, input: EventInput): EventSummary[] {
    const recurrence = input.recurrence!;
    const until = recurrence.until ?? "9999";
    const duration = new Date(first.end).getTime() - new Date(first.start).getTime();
    const list: EventSummary[] = [];
    for (const start of starts(first, recurrence)) {
      const day = first.isAllDay ? toUtc(start).slice(0, 10) : splitWall(start).date;
      if (day > until || list.length >= (recurrence.count ?? MAX_OCCURRENCES)) {
        break;
      }
      list.push({
        ...first,
        id: list.length === 0 ? first.id : `${first.id}-${list.length}`,
        start: toUtc(start),
        end: toUtc(new Date(start.getTime() + duration)),
      });
    }
    return list;
  }

  private queue(
    action: ChangeAction,
    subject: string,
    eventIds: string[],
    snapshot: Snapshot,
  ): void {
    if (this.local) {
      return;
    }
    const now = new Date().toISOString();
    const change = {
      id: `demo-event-change-${this.nextId++}`,
      area: "calendar" as const,
      action,
      subject,
      folderName: null,
      folderRole: null,
      addedLabels: [],
      removedLabels: [],
      status: "queued" as const,
      attempts: 0,
      lastError: null,
      createdAt: now,
      nextAttemptAt: now,
      snapshot,
      eventIds,
    };
    this.changes.push(change);
    this.later(change.id);
  }

  /** Übermittelt eine Änderung nach kurzer Zeit, außer offline. */
  private later(id: string): void {
    if (this.offline) {
      return;
    }
    setTimeout(() => {
      const change = this.changes.find((c) => c.id === id);
      if (!change || change.status !== "queued") {
        return;
      }
      change.attempts += 1;
      // Abgelehnt wird nur der erste Versuch; „Erneut versuchen“ gelingt.
      if (isRejected(change.subject) && change.attempts === 1) {
        change.status = "failed";
        change.lastError =
          say({
            de: "HTTP 400 (ErrorInvalidRequest): Die Demo lehnt Termine mit „abgelehnt“ im Titel ab.",
            en: "HTTP 400 (ErrorInvalidRequest): The demo rejects events with “rejected” in their title.",
          });
      } else {
        this.changes.splice(this.changes.indexOf(change), 1);
        const waiting = new Set(this.changes.flatMap((c) => c.eventIds));
        for (const e of this.events) {
          if (change.eventIds.includes(e.id) && !waiting.has(e.id)) {
            e.isPending = false;
            const detail = this.eventDetail(e.id);
            if (e.isOnlineMeeting && !detail.joinUrl) {
              this.details.set(e.id, { ...detail, joinUrl: JOIN_URL });
            }
          }
        }
      }
      emitForAccount(this.data.account.id, CALENDAR_CHANGES_EVENT);
    }, APPLY_DELAY_MS);
  }
}

/**
 * Mögliche Anfänge einer Serie, nach Ortszeit wie beim Anbieter; ganztägige
 * liegen auf Mitternacht UTC. Endet nach `MAX_OCCURRENCES` von selbst.
 */
function* starts(first: EventSummary, { kind, interval, weekdays }: Recurrence): Generator<Date> {
  const begin = new Date(first.start);
  const wall = splitWall(begin);
  const date = first.isAllDay ? first.start.slice(0, 10) : wall.date;
  const at = (day: string) =>
    first.isAllDay ? new Date(`${day}T00:00:00Z`) : wallToUtc(day, wall.time)!;
  if (kind === "weekly") {
    const offset = WEEKDAYS.indexOf(weekdayOf(date)!);
    const monday = addDays(date, -offset);
    for (let week = 0, found = 0; found < MAX_OCCURRENCES; week += interval) {
      for (const day of weekdays.map((d) => WEEKDAYS.indexOf(d))) {
        if (week > 0 || day >= offset) {
          found++;
          yield at(addDays(monday, week * 7 + day));
        }
      }
    }
    return;
  }
  const [y, m, d] = date.split("-").map(Number);
  for (let n = 0; n < MAX_OCCURRENCES * interval; n += interval) {
    if (kind === "daily") {
      yield at(addDays(date, n));
      continue;
    }
    // Fehlt der Tag im Monat, gilt wie in Outlook der letzte.
    const month = m - 1 + (kind === "monthly" ? n : 12 * n);
    const last = new Date(Date.UTC(y, month + 1, 0)).getUTCDate();
    yield at(new Date(Date.UTC(y, month, Math.min(d, last))).toISOString().slice(0, 10));
  }
}

function busyTime(e: EventSummary): BusyTime[] {
  if (e.isCancelled || !e.showAs || e.showAs === "free" || e.showAs === "workingElsewhere") {
    return [];
  }
  // Ganztägige liegen auf Mitternacht UTC, belegt ist aber der Tag vor Ort.
  const at = (time: string) =>
    e.isAllDay ? toUtc(wallToUtc(time.slice(0, 10), "00:00")!) : time;
  return [{ start: at(e.start), end: at(e.end), status: e.showAs }];
}

/** Je Person und Werktag ein bis zwei erfundene Termine, bei jedem Aufruf dieselben. */
function inventedTimes(address: string, start: string, end: string): BusyTime[] {
  const seed = [...address].reduce((sum, c) => sum + c.charCodeAt(0), 0);
  const times: BusyTime[] = [];
  const last = splitWall(new Date(end)).date;
  for (let day = splitWall(new Date(start)).date; day <= last; day = addDays(day, 1)) {
    const date = new Date(`${day}T00:00:00Z`);
    if (date.getUTCDay() % 6 === 0) {
      continue;
    }
    const n = seed + date.getTime() / 86_400_000;
    const add = (from: number, hours: number, status: BusyTime["status"]) => {
      const begin = wallToUtc(day, `${String(from).padStart(2, "0")}:00`)!;
      times.push({
        start: toUtc(begin),
        end: toUtc(new Date(begin.getTime() + hours * 3_600_000)),
        status,
      });
    };
    if (n % 11 === 0) {
      add(0, 24, "oof");
      continue;
    }
    add(9 + (n % 4), 1 + (n % 2), "busy");
    if (n % 3 === 0) {
      add(14 + (n % 2), 1, "tentative");
    }
  }
  return times;
}

function toUtc(date: Date): string {
  return date.toISOString().replace(/\.\d{3}Z$/, "Z");
}
