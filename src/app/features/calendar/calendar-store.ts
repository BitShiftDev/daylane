import {
  DestroyRef,
  Service,
  computed,
  inject,
  linkedSignal,
  resource,
  signal,
} from "@angular/core";
import { listen } from "@tauri-apps/api/event";

import { CommandError, toCommandError } from "../../shared/command-error";
import { SessionStore } from "../account/session-store";
import { resourceError } from "../mail/mail-store";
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
import { CalendarEntry, calendarColor, toCalendarEntry } from "./calendar-format";

/** Ereignisse des Abrufs im Hintergrund, Spiegel der Konstanten in `src-tauri/src/commands/calendar.rs`. */
export const CALENDAR_SYNCED_EVENT = "calendar-synced";
export const CALENDAR_SYNC_FAILED_EVENT = "calendar-sync-failed";
/** Eigene Änderungen an Terminen haben sich verändert (angenommen, verschoben, abgelehnt). */
export const CALENDAR_CHANGES_EVENT = "calendar-changes";

/** Ausgeblendete Kalender und gewählte Ansicht; gemerkt im `localStorage`. */
export const HIDDEN_CALENDARS_KEY = "daylane.calendar.hidden";
export const CALENDAR_VIEW_KEY = "daylane.calendar.view";

/** Ansichten, Namen wie in FullCalendar. */
export type CalendarView = "timeGridDay" | "timeGridWeek" | "dayGridMonth";
const VIEWS: readonly CalendarView[] = ["timeGridDay", "timeGridWeek", "dayGridMonth"];

/** Angezeigter Zeitraum, wie FullCalendar ihn meldet. */
export interface VisibleRange {
  start: Date;
  end: Date;
  /** Überschrift wie „7.–13. Dez. 2026“. */
  title: string;
  /** Tag, um den sich die Ansicht dreht; bestimmt den Monat im Mini-Kalender. */
  anchor: Date;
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

  readonly calendars = resource({
    params: () => this.session.account()?.id,
    loader: () => this.api.calendars(),
  });

  private readonly calendarList = computed(() =>
    this.calendars.hasValue() ? this.calendars.value() : [],
  );

  private readonly hiddenState = signal<ReadonlySet<string>>(readHidden());
  /** IDs der ausgeblendeten Kalender. */
  readonly hidden = this.hiddenState.asReadonly();

  /** Kalender, in denen sich Termine anlegen lassen; der Standardkalender zuerst. */
  readonly editableCalendars = computed(() => this.calendarList().filter((c) => c.canEdit));

  /** Farbe je Kalender-ID. */
  readonly colors = computed(
    () => new Map(this.calendarList().map((c) => [c.id, calendarColor(c)])),
  );

  private readonly viewState = signal<CalendarView>(readView());
  readonly view = this.viewState.asReadonly();

  private readonly rangeState = signal<VisibleRange | null>(null);
  readonly range = this.rangeState.asReadonly();

  /** Termine des sichtbaren Zeitraums aus der lokalen Datenbank. */
  readonly events = resource({
    params: () => {
      const range = this.rangeState();
      return this.session.account() && range ? { start: range.start, end: range.end } : undefined;
    },
    loader: ({ params }) => this.api.calendarEvents(params.start, params.end),
  });

  /** Letzte geladene Termine; beim Blättern bleiben sie stehen, bis die neuen da sind. */
  private readonly loaded = linkedSignal<CalendarEvents | undefined, CalendarEvents | null>({
    source: () => (this.events.hasValue() ? this.events.value() : undefined),
    computation: (current, previous) => current ?? previous?.value ?? null,
  });

  /** Einträge für FullCalendar: nur sichtbare Kalender, in deren Farbe. */
  readonly entries = computed<CalendarEntry[]>(() => {
    const hidden = this.hiddenState();
    const colors = this.colors();
    return (this.loaded()?.events ?? [])
      .filter((e) => !hidden.has(e.calendarId) && colors.has(e.calendarId))
      .map((e) => toCalendarEntry(e, colors.get(e.calendarId)!));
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

  /** Teilnehmende, Text und Besprechungslink des gewählten Termins. */
  readonly detail = resource({
    params: () => (this.session.account() ? this.selectedEvent()?.id : undefined),
    loader: ({ params }) => this.api.eventDetail(params),
  });

  readonly detailError = computed(() => resourceError(this.detail.error()));

  /** Eigene Änderungen, die noch nicht beim Anbieter sind. */
  readonly changes = resource({
    params: () => this.session.account()?.id,
    loader: () => this.api.calendarChanges(),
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

  private readonly editorState = signal<EventEditor | null>(null);
  /** Offenes Formular; solange es offen ist, ersetzt es die Details. */
  readonly editor = this.editorState.asReadonly();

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
    const listeners = [
      listen<CalendarSyncSummary>(CALENDAR_SYNCED_EVENT, (event) =>
        this.onBackgroundSync(event.payload),
      ),
      listen(CALENDAR_CHANGES_EVENT, () => this.afterChange()),
      listen<CommandError>(CALENDAR_SYNC_FAILED_EVENT, (event) => {
        // Netzfehler im Hintergrund bleiben still; nur eine abgelaufene Anmeldung zählt.
        if (event.payload.kind === "reauthRequired") {
          this.errorState.set(event.payload);
        }
      }),
    ];
    inject(DestroyRef).onDestroy(() => {
      for (const listener of listeners) {
        void listener.then((unlisten) => unlisten()).catch(() => undefined);
      }
    });
  }

  /** Alle Kalender und ihre Termine abgleichen. */
  async syncAll(): Promise<void> {
    this.pending.update((n) => n + 1);
    this.errorState.set(null);
    try {
      this.lastSync.set(await this.api.syncCalendar());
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
    this.viewState.set(view);
    store(CALENDAR_VIEW_KEY, view);
  }

  toggleCalendar(id: string): void {
    const hidden = new Set(this.hiddenState());
    if (!hidden.delete(id)) {
      hidden.add(id);
    }
    this.hiddenState.set(hidden);
    store(HIDDEN_CALENDARS_KEY, JSON.stringify([...hidden]));
    if (hidden.has(id) && this.selectedEvent()?.calendarId === id) {
      this.selectedId.set(null);
    }
  }

  select(eventId: string | null): void {
    this.selectedId.set(eventId);
    this.actionErrorState.set(null);
  }

  /** Öffnet das Formular für einen neuen Termin im Zeitraum `[start, end)`. */
  startCreate(start: Date, end: Date, allDay: boolean): void {
    this.select(null);
    this.editorState.set({ mode: "create", start, end, allDay });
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

  closeEditor(): void {
    this.editorState.set(null);
  }

  /** Legt einen Termin an und wählt ihn aus. Wirft den Fehler des Kerns. */
  async createEvent(input: EventInput): Promise<void> {
    const id = await this.api.createEvent(input);
    this.editorState.set(null);
    this.selectedId.set(id);
    this.afterChange();
  }

  /** Ändert einen Termin oder seine Serie. Wirft den Fehler des Kerns. */
  async updateEvent(eventId: string, scope: EditScope, input: EventInput): Promise<void> {
    await this.api.updateEvent(eventId, scope, input);
    this.editorState.set(null);
    this.afterChange();
  }

  /** Löscht einen Termin oder seine Serie; Fehler stehen in `actionError`. */
  async deleteEvent(eventId: string, scope: EditScope): Promise<boolean> {
    return this.act(async () => {
      await this.api.deleteEvent(eventId, scope);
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
      this.api.respondToEvent(eventId, scope, response, comment, sendResponse),
    );
  }

  async retryChange(id: string): Promise<void> {
    await this.act(() => this.api.retryCalendarChange(id));
  }

  /** Verwirft eine Änderung; danach gilt wieder der Stand des Anbieters. */
  async discardChange(id: string): Promise<void> {
    await this.act(() => this.api.discardCalendarChange(id));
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

function readHidden(): ReadonlySet<string> {
  try {
    const parsed: unknown = JSON.parse(localStorage.getItem(HIDDEN_CALENDARS_KEY) ?? "[]");
    return new Set(Array.isArray(parsed) ? parsed.filter((v) => typeof v === "string") : []);
  } catch {
    return new Set();
  }
}

function readView(): CalendarView {
  try {
    const stored = localStorage.getItem(CALENDAR_VIEW_KEY);
    return VIEWS.find((v) => v === stored) ?? "timeGridWeek";
  } catch {
    return "timeGridWeek";
  }
}

function store(key: string, value: string): void {
  try {
    localStorage.setItem(key, value);
  } catch {
    // Ohne Speicher gilt die Wahl nur bis zum Neustart.
  }
}
