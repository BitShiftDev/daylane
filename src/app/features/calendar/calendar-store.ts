import { Service, computed, inject, linkedSignal, resource, signal } from "@angular/core";

import { CommandError, toCommandError } from "../../shared/command-error";
import { FormDraft } from "../../shared/form-draft";
import { UnsavedQuestion } from "../../shared/unsaved-question";
import { onAccountEvent } from "../account/account-events";
import { SessionStore } from "../account/session-store";
import { resourceError } from "../mail/mail-store";
import { CalendarView } from "../settings/settings-api";
import { SettingsStore } from "../settings/settings-store";
import {
  CalendarApi,
  CalendarChange,
  CalendarEvents,
  CalendarSummary,
  CalendarSyncSummary,
  EditScope,
  EventDetail,
  EventInput,
  EventResponse,
  EventSummary,
} from "./calendar-api";
import { CalendarEntry, calendarColor, canChange, toCalendarEntry } from "./calendar-format";
import { splitWall } from "./calendar-time";
import type { EventFormModel } from "./event-form-model";
import type { EventTimes } from "./event-move";

/** Ereignisse des Abrufs im Hintergrund, Spiegel der Konstanten in `src-tauri/src/commands/calendar.rs`. */
export const CALENDAR_SYNCED_EVENT = "calendar-synced";
export const CALENDAR_SYNC_FAILED_EVENT = "calendar-sync-failed";
/** Eigene Änderungen an Terminen haben sich verändert (angenommen, verschoben, abgelehnt). */
export const CALENDAR_CHANGES_EVENT = "calendar-changes";

export type { CalendarView };

/** Angezeigter Zeitraum, wie FullCalendar ihn meldet. */
export interface VisibleRange {
  start: Date;
  end: Date;
  /** Überschrift wie „7.–13. Dez. 2026“. */
  title: string;
  /** Tag, um den sich die Ansicht dreht; bestimmt den Monat im Mini-Kalender. */
  anchor: Date;
}

/** Ein Termin eines eingeblendeten Kalenders mit dessen Farbe. */
export interface VisibleEvent {
  event: EventSummary;
  color: string;
}

/** Neuer Platz eines gezogenen Termins, solange die geladenen Termine ihn noch nicht kennen. */
interface MovePreview {
  eventId: string;
  times: EventTimes;
  /** Rückfrage oder Speichern läuft noch; neu geladene Termine ändern daran nichts. */
  held: boolean;
}

/** Formular im rechten Bereich: neuer Termin oder Änderung eines vorhandenen. */
export type EventEditor =
  | { mode: "create"; start: Date; end: Date; allDay: boolean }
  | { mode: "edit"; event: EventSummary; detail: EventDetail | null; scope: EditScope };

/**
 * Kalender, Termine des sichtbaren Zeitraums, Abgleich und eigene Änderungen
 * (anlegen, ändern, löschen, auf Einladungen antworten) für die Kalenderansicht.
 */
@Service()
export class CalendarStore {
  private readonly api = inject(CalendarApi);
  private readonly session = inject(SessionStore);
  private readonly settings = inject(SettingsStore);
  private readonly unsaved = inject(UnsavedQuestion);

  readonly calendars = resource({
    params: () => this.session.account()?.id,
    loader: ({ params: accountId }) => this.api.calendars(accountId),
  });

  private readonly calendarList = computed(() =>
    this.calendars.hasValue() ? this.calendars.value() : [],
  );

  /** IDs der ausgeblendeten Kalender; gemerkt in den Einstellungen. */
  readonly hidden = computed<ReadonlySet<string>>(
    () => new Set(this.settings.settings().calendar.hiddenCalendars),
  );

  /** Kalender, in denen sich Termine anlegen lassen; der Standardkalender zuerst. */
  readonly editableCalendars = computed(() => this.calendarList().filter((c) => c.canEdit));

  /** Farbe je Kalender-ID. */
  readonly colors = computed(
    () => new Map(this.calendarList().map((c) => [c.id, calendarColor(c)])),
  );

  /** Gewählte Ansicht; gemerkt in den Einstellungen. */
  readonly view = computed(() => this.settings.settings().calendar.view);

  private readonly rangeState = signal<VisibleRange | null>(null);
  readonly range = this.rangeState.asReadonly();

  /** Termine des sichtbaren Zeitraums aus der lokalen Datenbank. */
  readonly events = resource({
    params: () => {
      const accountId = this.session.account()?.id;
      const range = this.rangeState();
      return accountId && range ? { accountId, start: range.start, end: range.end } : undefined;
    },
    loader: ({ params }) => this.api.calendarEvents(params.accountId, params.start, params.end),
  });

  /** Letzte geladene Termine; beim Blättern bleiben sie stehen, bis die neuen da sind. */
  private readonly loaded = linkedSignal<CalendarEvents | undefined, CalendarEvents | null>({
    source: () => (this.events.hasValue() ? this.events.value() : undefined),
    computation: (current, previous) => current ?? previous?.value ?? null,
  });

  /** Geladene Termine der sichtbaren Kalender mit deren Farbe. */
  readonly visibleEvents = computed<VisibleEvent[]>(() => {
    const hidden = this.hidden();
    const colors = this.colors();
    return (this.loaded()?.events ?? [])
      .filter((e) => !hidden.has(e.calendarId) && colors.has(e.calendarId))
      .map((event) => ({ event, color: colors.get(event.calendarId)! }));
  });

  private readonly movePreview = linkedSignal<CalendarEvents | null, MovePreview | null>({
    source: this.loaded,
    computation: (_, previous) => (previous?.value?.held ? previous.value : null),
  });

  /** Dieselben Termine als Einträge für FullCalendar, ein gezogener schon am neuen Platz. */
  readonly entries = computed<CalendarEntry[]>(() => {
    const preview = this.movePreview();
    const calendars = new Map(this.calendarList().map((c) => [c.id, c]));
    // Ein offenes Formular würde den neuen Platz beim Speichern überschreiben.
    const frozen = this.editorState()?.mode === "edit";
    return this.visibleEvents().map(({ event, color }) => ({
      ...toCalendarEntry(
        preview?.eventId === event.id ? { ...event, ...preview.times } : event,
        color,
      ),
      editable: !frozen && canChange(event, calendars.get(event.calendarId)),
    }));
  });

  /** Der sichtbare Zeitraum liegt (teilweise) außerhalb des abgeglichenen. */
  readonly outsideSyncWindow = computed(() => {
    const range = this.rangeState();
    const loaded = this.loaded();
    if (!range || !loaded) {
      return false;
    }
    return range.start < new Date(loaded.syncedFrom) || range.end > new Date(loaded.syncedUntil);
  });

  private readonly selectedId = signal<string | null>(null);
  readonly selectedEventId = this.selectedId.asReadonly();

  /** Gewählter Termin; `null`, wenn es ihn im geladenen Zeitraum nicht mehr gibt. */
  readonly selectedEvent = computed<EventSummary | null>(() => {
    const id = this.selectedId();
    return id ? (this.loaded()?.events.find((e) => e.id === id) ?? null) : null;
  });

  readonly selectedCalendar = computed<CalendarSummary | null>(() => {
    const event = this.selectedEvent();
    return event ? (this.calendarList().find((c) => c.id === event.calendarId) ?? null) : null;
  });

  private readonly detailParams = computed(
    () => {
      const accountId = this.session.account()?.id;
      const eventId = this.selectedEvent()?.id;
      return accountId && eventId ? { accountId, eventId } : undefined;
    },
    { equal: (a, b) => a?.accountId === b?.accountId && a?.eventId === b?.eventId },
  );

  /** Teilnehmende, Text und Besprechungslink des gewählten Termins. */
  readonly detail = resource({
    params: () => this.detailParams(),
    loader: ({ params }) => this.api.eventDetail(params.accountId, params.eventId),
  });

  readonly detailError = computed(() => resourceError(this.detail.error()));

  /** Eigene Änderungen, die noch nicht beim Anbieter sind. */
  readonly changes = resource({
    params: () => this.session.account()?.id,
    loader: ({ params: accountId }) => this.api.calendarChanges(accountId),
  });

  /** Vom Anbieter abgelehnte Änderungen; sie warten auf „Erneut versuchen“ oder „Verwerfen“. */
  readonly failedChanges = computed<CalendarChange[]>(() =>
    this.changes.hasValue() ? this.changes.value().filter((c) => c.status === "failed") : [],
  );

  /**
   * Zahl der Änderungen, die schon vergeblich versucht wurden und auf die
   * Verbindung warten. Frische Änderungen zählen nicht; sie gehen gleich raus.
   */
  readonly deferredChanges = computed(() =>
    this.changes.hasValue()
      ? this.changes.value().filter((c) => c.status === "queued" && c.attempts > 0).length
      : 0,
  );

  private readonly editorState = linkedSignal<unknown, EventEditor | null>({
    source: () => this.session.account()?.id,
    computation: () => null,
  });
  /** Offenes Formular; solange es offen ist, ersetzt es die Details. */
  readonly editor = this.editorState.asReadonly();
  /** Ungespeicherte Eingaben im offenen Formular. */
  readonly formDraft = new FormDraft<EventEditor, EventFormModel>(this.editor);

  private readonly actionErrorState = signal<CommandError | null>(null);
  /** Fehler der letzten Aktion im Detailbereich (löschen, antworten). */
  readonly actionError = this.actionErrorState.asReadonly();

  private readonly pending = signal(0);
  readonly syncing = computed(() => this.pending() > 0);

  private readonly errorState = signal<CommandError | null>(null);
  readonly error = this.errorState.asReadonly();

  /** Ergebnis des letzten Abgleichs; ein Kontowechsel setzt es zurück. */
  readonly lastSync = linkedSignal<string | undefined, CalendarSyncSummary | null>({
    source: () => this.session.account()?.id,
    computation: () => null,
  });

  constructor() {
    onAccountEvent<CalendarSyncSummary>(CALENDAR_SYNCED_EVENT, (summary) =>
      this.onBackgroundSync(summary),
    );
    onAccountEvent(CALENDAR_CHANGES_EVENT, () => this.afterChange());
    onAccountEvent<CommandError>(CALENDAR_SYNC_FAILED_EVENT, (error) => {
      // Netzfehler im Hintergrund bleiben still; nur eine abgelaufene Anmeldung zählt.
      if (error.kind === "reauthRequired") {
        this.errorState.set(error);
      }
    });
  }

  /** Alle Kalender und ihre Termine abgleichen. */
  async syncAll(): Promise<void> {
    this.pending.update((n) => n + 1);
    this.errorState.set(null);
    try {
      const accountId = this.session.requireAccountId();
      const summary = await this.api.syncCalendar(accountId);
      if (!this.session.shows(accountId)) {
        return;
      }
      this.lastSync.set(summary);
      this.calendars.reload();
      this.events.reload();
    } catch (error) {
      this.errorState.set(toCommandError(error));
    } finally {
      this.pending.update((n) => n - 1);
    }
  }

  /** Meldet FullCalendar einen neuen Zeitraum, werden dessen Termine geladen. */
  setRange(range: VisibleRange): void {
    const current = this.rangeState();
    if (
      current &&
      current.start.getTime() === range.start.getTime() &&
      current.end.getTime() === range.end.getTime() &&
      current.title === range.title &&
      current.anchor.getTime() === range.anchor.getTime()
    ) {
      return;
    }
    this.rangeState.set(range);
  }

  setView(view: CalendarView): void {
    this.settings.update("calendar", { view });
  }

  toggleCalendar(id: string): void {
    const hidden = new Set(this.hidden());
    if (!hidden.delete(id)) {
      hidden.add(id);
    }
    this.settings.update("calendar", { hiddenCalendars: [...hidden].sort() });
    if (hidden.has(id) && this.selectedEvent()?.calendarId === id) {
      this.selectedId.set(null);
    }
  }

  select(eventId: string | null): void {
    this.selectedId.set(eventId);
    this.actionErrorState.set(null);
  }

  private readonly focusState = signal<string | null>(null);
  /**
   * Tag, zu dem die Ansicht springen soll, wie FullCalendar ihn versteht
   * (`YYYY-MM-DD` oder UTC-Zeit); die Ansicht holt ihn mit `focusReached` ab.
   */
  readonly focusDate = this.focusState.asReadonly();

  /**
   * Öffnet einen Termin aus einer Erinnerung: Die Ansicht springt zu seinem
   * Tag, und der Termin ist gewählt. Ein offenes Formular bleibt offen, damit
   * nichts Eingegebenes verloren geht.
   */
  openEvent(eventId: string, start: string, allDay: boolean): void {
    this.select(eventId);
    // Ganztägige beginnen um Mitternacht in UTC; der Tag zählt, nicht die Uhrzeit.
    this.focusState.set(allDay ? start.slice(0, 10) : start);
  }

  /** Die Ansicht springt zu `day`, auch wenn sie erst danach geöffnet wird. */
  showDay(day: Date): void {
    this.focusState.set(splitWall(day).date);
  }

  focusReached(): void {
    this.focusState.set(null);
  }

  /** Wählt einen Termin aus der Ansicht; ein offenes Formular schließt sich, nach Rückfrage. */
  pick(eventId: string): void {
    this.leaveEditor(() => this.select(eventId));
  }

  /** Öffnet das Formular für einen neuen Termin im Zeitraum `[start, end)`. */
  startCreate(start: Date, end: Date, allDay: boolean): void {
    this.leaveEditor(() => {
      this.select(null);
      this.editorState.set({ mode: "create", start, end, allDay });
    });
  }

  /** Öffnet das Formular für den gewählten Termin bzw. seine Serie. */
  startEdit(scope: EditScope): void {
    const event = this.selectedEvent();
    if (!event) {
      return;
    }
    const detail = this.detail.hasValue() ? this.detail.value() : null;
    this.editorState.set({ mode: "edit", event, detail, scope });
  }

  /** Schließt das Formular; sind Eingaben noch nicht gespeichert, erst nach Rückfrage. */
  closeEditor(): void {
    this.leaveEditor(() => undefined);
  }

  private leaveEditor(then: () => void): void {
    this.unsaved.ask(this.formDraft.unsaved(), "Der Termin", () => {
      this.editorState.set(null);
      then();
    });
  }

  /** Legt einen Termin an und wählt ihn aus. Wirft den Fehler des Kerns. */
  async createEvent(input: EventInput): Promise<void> {
    const id = await this.api.createEvent(this.session.requireAccountId(), input);
    this.editorState.set(null);
    this.selectedId.set(id);
    this.afterChange();
  }

  /** Ändert einen Termin oder seine Serie. Wirft den Fehler des Kerns. */
  async updateEvent(eventId: string, scope: EditScope, input: EventInput): Promise<void> {
    await this.api.updateEvent(this.session.requireAccountId(), eventId, scope, input);
    this.editorState.set(null);
    this.afterChange();
  }

  /** Geladener Termin, wie er zuletzt gespeichert war. */
  event(id: string): EventSummary | null {
    return this.loaded()?.events.find((e) => e.id === id) ?? null;
  }

  /** Zeigt einen gezogenen Termin am neuen Platz; gespeichert ist damit noch nichts. */
  showMoved(eventId: string, times: EventTimes): void {
    this.movePreview.set({ eventId, times, held: true });
  }

  /** Der gezogene Termin steht wieder an seinem gespeicherten Platz. */
  resetMoved(eventId: string): void {
    this.movePreview.update((p) => (p?.eventId === eventId ? null : p));
  }

  /** Details eines Termins; `null` bei einem Fehler, der dann in `error` steht. */
  async readDetail(eventId: string): Promise<EventDetail | null> {
    try {
      return await this.api.eventDetail(this.session.requireAccountId(), eventId);
    } catch (error) {
      this.errorState.set(toCommandError(error));
      return null;
    }
  }

  /**
   * Speichert den neuen Platz eines gezogenen Termins; ein offenes Formular
   * bleibt offen. Bei einem Fehler springt er zurück, und der Fehler steht in `error`.
   */
  async moveEvent(eventId: string, scope: EditScope, input: EventInput): Promise<boolean> {
    try {
      await this.api.updateEvent(this.session.requireAccountId(), eventId, scope, input);
    } catch (error) {
      this.resetMoved(eventId);
      this.errorState.set(toCommandError(error));
      return false;
    }
    this.movePreview.update((p) => (p?.eventId === eventId ? { ...p, held: false } : p));
    this.afterChange();
    return true;
  }

  /** Löscht einen Termin oder seine Serie; Fehler stehen in `actionError`. */
  async deleteEvent(eventId: string, scope: EditScope): Promise<boolean> {
    return this.act(async () => {
      await this.api.deleteEvent(this.session.requireAccountId(), eventId, scope);
      if (this.selectedId() === eventId) {
        this.selectedId.set(null);
      }
    });
  }

  /** Antwortet auf eine Einladung; Fehler stehen in `actionError`. */
  async respond(
    eventId: string,
    scope: EditScope,
    response: EventResponse,
    comment: string | null,
    sendResponse: boolean,
  ): Promise<boolean> {
    return this.act(() =>
      this.api.respondToEvent(
        this.session.requireAccountId(),
        eventId,
        scope,
        response,
        comment,
        sendResponse,
      ),
    );
  }

  async retryChange(id: string): Promise<void> {
    await this.act(() => this.api.retryCalendarChange(this.session.requireAccountId(), id));
  }

  /** Verwirft eine Änderung; danach gilt wieder der Stand des Anbieters. */
  async discardChange(id: string): Promise<void> {
    await this.act(() => this.api.discardCalendarChange(this.session.requireAccountId(), id));
  }

  dismissActionError(): void {
    this.actionErrorState.set(null);
  }

  private async act(action: () => Promise<void>): Promise<boolean> {
    this.actionErrorState.set(null);
    try {
      await action();
      return true;
    } catch (error) {
      this.actionErrorState.set(toCommandError(error));
      return false;
    } finally {
      this.afterChange();
    }
  }

  /** Nach eigenen Änderungen: Termine, Änderungen und Details neu laden. */
  private afterChange(): void {
    this.events.reload();
    this.changes.reload();
    this.detail.reload();
  }

  dismissError(): void {
    this.errorState.set(null);
  }

  private onBackgroundSync(summary: CalendarSyncSummary): void {
    this.lastSync.set(summary);
    if (summary.calendarsChanged > 0) {
      this.calendars.reload();
    }
    if (summary.calendarsChanged > 0 || summary.eventsChanged > 0) {
      this.events.reload();
      this.detail.reload();
    }
  }
}
