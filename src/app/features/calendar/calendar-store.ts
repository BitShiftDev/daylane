import { Service, computed, inject, linkedSignal, resource, signal } from "@angular/core";

import { CommandError, toCommandError } from "../../shared/command-error";
import { FormDraft } from "../../shared/form-draft";
import { UnsavedQuestion } from "../../shared/unsaved-question";
import { onAccountEvent, onAnyAccountEvent } from "../account/account-events";
import { OwnAccount } from "../account/own-account";
import { Owned, OwnedId, loadOwned } from "../account/owned";
import { AccountErrors, PerAccount, PerView } from "../account/per-account";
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

/** Ein Kalender und das Konto, dem er gehört. */
export type OwnedCalendar = CalendarSummary & Owned;

/** Ein Termin eines eingeblendeten Kalenders mit dessen Farbe. */
export interface VisibleEvent {
  event: EventSummary;
  color: string;
  /** Adresse des Kontos; `null`, solange nur eines zu sehen ist. */
  account?: string | null;
  /** Adresse des Kontos, wenn der Termin gerade nicht zu sehen ist (`occupying`). */
  elsewhere?: string;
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
 *
 * Die IDs von Kalendern und Terminen sind hier überall Schlüssel aus
 * `OwnAccount.keyOf`: Unter „Alle Konten“ sagen sie auch, zu welchem Konto
 * etwas gehört. Erst auf dem Weg zum Kern werden daraus wieder dessen IDs.
 */
@Service()
export class CalendarStore {
  private readonly api = inject(CalendarApi);
  private readonly session = inject(OwnAccount);
  private readonly accounts = inject(SessionStore);
  private readonly settings = inject(SettingsStore);
  private readonly unsaved = inject(UnsavedQuestion);

  readonly calendars = resource({
    params: () => this.shownIds(),
    loader: async ({ params: ids }): Promise<OwnedCalendar[]> =>
      (await loadOwned(ids, (id) => this.api.calendars(id))).map((calendar) => ({
        ...calendar,
        id: this.session.keyOf(calendar.accountId, calendar.id),
      })),
  });

  private readonly calendarList = computed(() =>
    this.calendars.hasValue() ? this.calendars.value() : [],
  );

  /** Ausgeblendete Kalender; ihre IDs merken sich die Einstellungen, für alle Konten zusammen. */
  readonly hidden = computed<ReadonlySet<string>>(() => {
    const ids = this.settings.settings().calendar.hiddenCalendars;
    return new Set(
      this.session.shownIds().flatMap((account) => ids.map((id) => this.session.keyOf(account, id))),
    );
  });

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
      const ids = this.shownIds();
      const range = this.rangeState();
      return ids && range ? { ids, start: range.start, end: range.end } : undefined;
    },
    loader: ({ params: { ids, start, end } }) => this.loadEvents(ids, start, end),
  });

  /** Letzte geladene Termine; beim Blättern bleiben sie stehen, bis die neuen da sind. */
  private readonly loaded = linkedSignal<
    { view: string | undefined; events: CalendarEvents | null },
    CalendarEvents | null
  >({
    source: () => ({
      view: this.session.view(),
      events: this.events.hasValue() ? this.events.value() : null,
    }),
    computation: ({ view, events }, previous) =>
      events ?? (previous && previous.source.view === view ? previous.value : null),
  });

  /** Geladene Termine der sichtbaren Kalender mit deren Farbe. */
  readonly visibleEvents = computed<VisibleEvent[]>(() => {
    const hidden = this.hidden();
    const colors = this.colors();
    return (this.loaded()?.events ?? [])
      .filter((e) => !hidden.has(e.calendarId) && colors.has(e.calendarId))
      .map((event) => ({
        event,
        color: colors.get(event.calendarId)!,
        account: this.accountName(event),
      }));
  });

  /**
   * Termine der eigenen Konten, die gerade nicht zu sehen sind, im selben
   * Zeitraum: Auch sie belegen Zeit. Mit nur einem Konto gibt es keine.
   */
  readonly unseen = resource({
    params: () => {
      const ids = this.unseenIds();
      const range = this.rangeState();
      return ids.length > 0 && range ? { ids, start: range.start, end: range.end } : undefined;
    },
    loader: async ({ params: { ids, start, end } }) => {
      const loaded = ids.map(async (accountId) => {
        const { events } = await this.api.calendarEvents(accountId, start, end);
        return events.map((event) => ({ event, accountId }));
      });
      return (await Promise.all(loaded)).flat();
    },
  });
  private readonly unseenIds = computed(
    () => this.accounts.ownAccounts().map((a) => a.id).filter((id) => !this.session.shows(id)),
    { equal: (a, b) => a.join("\n") === b.join("\n") },
  );
  /** Alles, was Zeit belegen kann: die sichtbaren Termine und die aus den anderen eigenen Konten. */
  readonly occupying = computed<VisibleEvent[]>(() => {
    const hidden = new Set(this.settings.settings().calendar.hiddenCalendars);
    const unseen = this.unseen.hasValue() ? this.unseen.value() : [];
    return [
      ...this.visibleEvents(),
      ...unseen
        .filter(({ event }) => !hidden.has(event.calendarId))
        .map(({ event, accountId }) => ({
          event,
          color: "",
          elsewhere: this.accounts.find(accountId)?.email ?? "",
        })),
    ];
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
    const frozen = this.editor()?.mode === "edit";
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

  private readonly selectedId = linkedSignal<string | undefined, string | null>({
    source: () => this.session.view(),
    computation: () => null,
  });
  readonly selectedEventId = this.selectedId.asReadonly();

  /** Gewählter Termin; `null`, wenn es ihn im geladenen Zeitraum nicht mehr gibt. */
  readonly selectedEvent = computed<EventSummary | null>(() => {
    const id = this.selectedId();
    return id ? (this.loaded()?.events.find((e) => e.id === id) ?? null) : null;
  });

  readonly selectedCalendar = computed<OwnedCalendar | null>(() => {
    const event = this.selectedEvent();
    return event ? (this.calendarList().find((c) => c.id === event.calendarId) ?? null) : null;
  });

  private readonly detailParams = computed(
    () => {
      const key = this.selectedEvent()?.id;
      return key ? this.session.resolve(key) : undefined;
    },
    { equal: (a, b) => a?.accountId === b?.accountId && a?.id === b?.id },
  );

  /** Teilnehmende, Text und Besprechungslink des gewählten Termins. */
  readonly detail = resource({
    params: () => this.detailParams(),
    loader: ({ params }) => this.api.eventDetail(params.accountId, params.id),
  });

  readonly detailError = computed(() => resourceError(this.detail.error()));

  /** Eigene Änderungen, die noch nicht beim Anbieter sind. */
  readonly changes = resource({
    params: () => this.shownIds(),
    loader: ({ params: ids }) => loadOwned(ids, (id) => this.api.calendarChanges(id)),
  });

  /** Vom Anbieter abgelehnte Änderungen; sie warten auf „Erneut versuchen“ oder „Verwerfen“. */
  readonly failedChanges = computed<(CalendarChange & Owned)[]>(() =>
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

  private readonly editors = new PerView<EventEditor | null>(null, this.session);
  /** Offenes Formular; solange es offen ist, ersetzt es die Details. */
  readonly editor = this.editors.shown;
  /** Ungespeicherte Eingaben im offenen Formular. */
  readonly formDraft = new FormDraft<EventEditor, EventFormModel>(this.editor);

  private readonly actionErrors = new AccountErrors(this.session);
  /** Fehler der letzten Aktion im Detailbereich (löschen, antworten). */
  readonly actionError = this.actionErrors.shown;

  private readonly pending = new PerAccount(0, this.session);
  /** Ein Abgleich eines gezeigten Kontos läuft. */
  readonly syncing = computed(() => this.session.shownIds().some((id) => this.pending.of(id) > 0));

  private readonly errors = new AccountErrors(this.session);
  readonly error = this.errors.shown;
  /** Der Fehler samt dem Konto, bei dem er auftrat. */
  readonly problem = this.errors.shownFrom;

  /** Ergebnis des letzten Abgleichs; ein Kontowechsel setzt es zurück. */
  readonly lastSync = linkedSignal<string | undefined, CalendarSyncSummary | null>({
    source: () => this.session.view(),
    computation: () => null,
  });

  constructor() {
    onAccountEvent<CalendarSyncSummary>(CALENDAR_SYNCED_EVENT, (summary) => this.onBackgroundSync(summary), this.session);
    onAccountEvent(CALENDAR_CHANGES_EVENT, () => this.afterChange(), this.session);
    onAnyAccountEvent(CALENDAR_SYNCED_EVENT, (_, accountId) => {
      if (this.unseenIds().includes(accountId)) {
        this.unseen.reload();
      }
    });
    onAnyAccountEvent<CommandError>(CALENDAR_SYNC_FAILED_EVENT, (error, accountId) =>
      this.errors.noteSyncFailed(accountId, error),
    );
  }

  /** Alle Kalender und ihre Termine abgleichen. */
  async syncAll(): Promise<void> {
    await Promise.all((this.shownIds() ?? [undefined]).map((id) => this.sync(id)));
  }

  private async sync(account: string | undefined): Promise<void> {
    this.pending.update(account, (n) => n + 1);
    await this.errors.attempt(async (accountId) => {
      const summary = await this.api.syncCalendar(accountId);
      if (this.session.shows(accountId)) {
        this.lastSync.set(summary);
        this.calendars.reload();
        this.events.reload();
      }
    }, account);
    this.pending.update(account, (n) => n - 1);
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

  toggleCalendar(key: string): void {
    const { id } = this.session.resolve(key);
    const hidden = new Set(this.settings.settings().calendar.hiddenCalendars);
    if (!hidden.delete(id)) {
      hidden.add(id);
    }
    this.settings.update("calendar", { hiddenCalendars: [...hidden].sort() });
    if (hidden.has(id) && this.selectedEvent()?.calendarId === key) {
      this.selectedId.set(null);
    }
  }

  select(eventId: string | null): void {
    this.selectedId.set(eventId);
    this.actionErrors.setShown();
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
      this.editors.setShown({ mode: "create", start, end, allDay });
    });
  }

  /** Öffnet das Formular für den gewählten Termin bzw. seine Serie. */
  startEdit(scope: EditScope): void {
    const event = this.selectedEvent();
    if (!event) {
      return;
    }
    const detail = this.detail.hasValue() ? this.detail.value() : null;
    this.editors.setShown({ mode: "edit", event, detail, scope });
  }

  /** Schließt das Formular; sind Eingaben noch nicht gespeichert, erst nach Rückfrage. */
  closeEditor(): void {
    this.leaveEditor(() => undefined);
  }

  private leaveEditor(then: () => void): void {
    const view = this.session.view();
    this.unsaved.ask(this.formDraft.unsaved(), "Der Termin", () => {
      this.editors.set(view, null);
      then();
    });
  }

  /** Legt einen Termin im Konto seines Kalenders an und wählt ihn aus. Wirft den Fehler des Kerns. */
  async createEvent(input: EventInput): Promise<void> {
    const view = this.session.view();
    const accountId = input.calendarId
      ? this.session.resolve(input.calendarId).accountId
      : this.session.requireAccountId();
    const id = await this.api.createEvent(accountId, this.forCore(input));
    this.editors.set(view, null);
    if (this.session.view() === view) {
      this.selectedId.set(this.session.keyOf(accountId, id));
    }
    this.afterChange();
  }

  /** Ändert einen Termin oder seine Serie. Wirft den Fehler des Kerns. */
  async updateEvent(eventId: string, scope: EditScope, input: EventInput): Promise<void> {
    const view = this.session.view();
    const { accountId, id } = this.session.resolve(eventId);
    await this.api.updateEvent(accountId, id, scope, this.forCore(input));
    this.editors.set(view, null);
    this.afterChange();
  }

  /** Adresse des Kontos, in dem der Termin steht; `null`, solange nur eines zu sehen ist. */
  accountName(event: EventSummary): string | null {
    return this.accounts.shownName(this.accountOf(event));
  }

  accountOf(event: EventSummary): string {
    return this.session.resolve(event.id).accountId;
  }

  /** Termin aus dem Kern, wie ihn dieser Store nennt. */
  adopt(accountId: string, event: EventSummary): EventSummary {
    return {
      ...event,
      id: this.session.keyOf(accountId, event.id),
      calendarId: this.session.keyOf(accountId, event.calendarId),
    };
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
    const { accountId, id } = this.session.resolve(eventId);
    try {
      return await this.api.eventDetail(accountId, id);
    } catch (error) {
      this.errors.set(accountId, toCommandError(error));
      return null;
    }
  }

  /**
   * Speichert den neuen Platz eines gezogenen Termins; ein offenes Formular
   * bleibt offen. Bei einem Fehler springt er zurück, und der Fehler steht in `error`.
   */
  async moveEvent(eventId: string, scope: EditScope, input: EventInput): Promise<boolean> {
    const { accountId, id } = this.session.resolve(eventId);
    try {
      await this.api.updateEvent(accountId, id, scope, this.forCore(input));
    } catch (error) {
      this.resetMoved(eventId);
      this.errors.set(accountId, toCommandError(error));
      return false;
    }
    this.movePreview.update((p) => (p?.eventId === eventId ? { ...p, held: false } : p));
    this.afterChange();
    return true;
  }

  /** Löscht einen Termin oder seine Serie; Fehler stehen in `actionError`. */
  async deleteEvent(eventId: string, scope: EditScope): Promise<boolean> {
    const { accountId, id } = this.session.resolve(eventId);
    return this.act(accountId, async () => {
      await this.api.deleteEvent(accountId, id, scope);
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
    const { accountId, id } = this.session.resolve(eventId);
    return this.act(accountId, () =>
      this.api.respondToEvent(accountId, id, scope, response, comment, sendResponse),
    );
  }

  async retryChange({ accountId, id }: OwnedId): Promise<void> {
    await this.act(accountId, () => this.api.retryCalendarChange(accountId, id));
  }

  /** Verwirft eine Änderung; danach gilt wieder der Stand des Anbieters. */
  async discardChange({ accountId, id }: OwnedId): Promise<void> {
    await this.act(accountId, () => this.api.discardCalendarChange(accountId, id));
  }

  dismissActionError(): void {
    this.actionErrors.setShown();
  }

  private async act(accountId: string, action: () => Promise<void>): Promise<boolean> {
    const done = await this.actionErrors.attempt(action, accountId);
    this.afterChange();
    return done;
  }

  /** Abgeglichen ist nur, was es in allen Konten ist. */
  private async loadEvents(ids: readonly string[], start: Date, end: Date): Promise<CalendarEvents> {
    const loaded = await Promise.all(
      ids.map(async (accountId) => {
        const result = await this.api.calendarEvents(accountId, start, end);
        return { ...result, events: result.events.map((e) => this.adopt(accountId, e)) };
      }),
    );
    return loaded.reduce((all, one) => ({
      events: [...all.events, ...one.events].sort((a, b) => a.start.localeCompare(b.start)),
      syncedFrom: all.syncedFrom > one.syncedFrom ? all.syncedFrom : one.syncedFrom,
      syncedUntil: all.syncedUntil < one.syncedUntil ? all.syncedUntil : one.syncedUntil,
    }));
  }

  /** Die Eingaben eines Formulars mit der Kalender-ID des Kerns. */
  private forCore(input: EventInput): EventInput {
    return { ...input, calendarId: input.calendarId && this.session.resolve(input.calendarId).id };
  }

  /** `undefined` ohne Konto. */
  private shownIds(): readonly string[] | undefined {
    const ids = this.session.shownIds();
    return ids.length > 0 ? ids : undefined;
  }

  /** Nach eigenen Änderungen: Termine, Änderungen und Details neu laden. */
  private afterChange(): void {
    this.events.reload();
    this.changes.reload();
    this.detail.reload();
  }

  dismissError(): void {
    this.errors.setShown();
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
