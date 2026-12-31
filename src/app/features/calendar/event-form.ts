import {
  Component,
  ElementRef,
  afterNextRender,
  computed,
  effect,
  inject,
  input,
  linkedSignal,
  signal,
  untracked,
  viewChild,
} from "@angular/core";
import { FormField, FormRoot, disabled, form, hidden, max, min, submit, validate } from "@angular/forms/signals";

import { CommandError, describeError, toCommandError } from "../../shared/command-error";
import { Icon } from "../../shared/icons/icon";
import { chordLabel } from "../../shared/shortcuts/key-chord";
import { texts } from "../../texts/texts";
import { CalendarAccount } from "../account/own-account";
import { groupBy } from "../account/owned";
import { SessionStore } from "../account/session-store";
import { MailEditor } from "../mail/mail-editor";
import { RecipientField } from "../mail/recipient-field";
import { parseRecipients } from "../mail/recipients";
import { SettingsStore } from "../settings/settings-store";
import { AttendeeTimesPanel } from "./attendee-times";
import type { OriginalEvent, Span } from "./attendee-times-model";
import { describeReminder } from "./calendar-format";
import type { Weekday } from "./calendar-api";
import { CalendarStore, EventEditor } from "./calendar-store";
import { addDays, splitWall, systemTimeZone, wallToUtc } from "./calendar-time";
import {
  EventFormModel,
  MAX_COUNT,
  MAX_INTERVAL,
  ReminderDefaults,
  describeSeries,
  formTimes,
  initialModel,
  reminderOptions,
  repeatEndOptions,
  repeatOptions,
  showAsOptions,
  timeError,
  toEventInput,
  weekdayOf,
  weekdayOptions,
} from "./event-form-model";

/** Fehler für eine Zeile mit unverständlichen Adressen. */
function recipientError(line: string) {
  const { invalid } = parseRecipients(line);
  return invalid.length === 0
    ? undefined
    : { kind: "recipients", message: texts.compose.invalidRecipients(invalid.join(", ")) };
}

/** Fehler für ein Zahlenfeld, das leer ist oder außerhalb von 1 bis `limit` liegt. */
function numberError(limit: number) {
  return { kind: "number", message: texts.calendar.form.wholeNumber(limit) };
}

/**
 * Formular für einen neuen Termin oder die Änderung eines vorhandenen bzw.
 * seiner ganzen Serie. Zeiten gelten in der Zeitzone des Systems; ändert
 * sich der Beginn, wandert das Ende mit. Speichern legt die Änderung in die
 * allgemeine Outbox; der Termin steht sofort im Kalender.
 */
@Component({
  selector: "app-event-form",
  imports: [AttendeeTimesPanel, FormField, FormRoot, Icon, MailEditor, RecipientField],
  templateUrl: "./event-form.html",
  styleUrl: "./event-form.css",
})
export class EventForm {
  protected readonly t = texts.calendar.form;
  protected readonly series = texts.calendar.series;
  protected readonly common = texts.common;
  protected readonly saveKeys = chordLabel("Ctrl+Enter").join("+");

  private readonly store = inject(CalendarStore);
  private readonly session = inject(SessionStore);
  private readonly own = inject(CalendarAccount);
  private readonly settings = inject(SettingsStore);

  readonly editor = input.required<EventEditor>();
  /** Zeitzone für Beginn und Ende; Vorgabe ist die des Systems. */
  readonly timeZone = input(systemTimeZone());

  private readonly subjectField = viewChild<ElementRef<HTMLInputElement>>("subjectField");

  protected readonly calendars = this.store.editableCalendars;
  protected readonly showAsOptions = showAsOptions();
  protected readonly weekdayOptions = weekdayOptions();
  protected readonly repeatEndOptions = repeatEndOptions();
  protected readonly describeError = describeError;

  /** Unter „Alle Konten“ nach Konto, sonst eine Gruppe ohne Namen. */
  protected readonly calendarGroups = computed(() =>
    groupBy(this.calendars(), (c) => c.accountId).map((calendars) => ({
      account: this.session.shownName(calendars[0].accountId),
      calendars,
    })),
  );

  /** Der Standardkalender, unter „Alle Konten“ der des Kontos, von dem auch neue Mails kommen. */
  private readonly defaultCalendarId = computed(() => {
    const calendars = this.calendars();
    const defaults = calendars.filter((c) => c.isDefault);
    const accountId = this.own.account()?.id;
    const chosen = defaults.find((c) => c.accountId === accountId) ?? defaults[0] ?? calendars[0];
    return chosen?.id ?? "";
  });

  /** Kalender, in dem der Termin steht oder stehen wird. */
  private readonly chosenCalendar = computed(() => {
    const editor = this.editor();
    const key = editor.mode === "edit" ? editor.event.calendarId : this.model().calendarId;
    return this.calendars().find((c) => c.id === key);
  });
  /** Konto, in dem der Termin steht oder stehen wird. */
  protected readonly accountId = computed(
    () => this.chosenCalendar()?.accountId ?? this.own.account()?.id,
  );
  /** Aus dem lokalen Kalender lässt sich niemand einladen. */
  protected readonly canInvite = computed(() => !this.chosenCalendar()?.isLocal);

  /** Erinnerungen neuer Termine aus den Einstellungen. */
  private readonly reminderDefaults = computed<ReminderDefaults>(() => {
    const calendar = this.settings.settings().calendar;
    return { reminder: calendar.defaultReminder, allDayReminder: calendar.defaultAllDayReminder };
  });

  private readonly initial = computed<EventFormModel>(() =>
    initialModel(
      this.editor(),
      untracked(this.defaultCalendarId),
      this.timeZone(),
      untracked(this.reminderDefaults),
    ),
  );
  protected readonly model = linkedSignal<EventFormModel>(() => {
    const editor = this.editor();
    return untracked(() => this.store.formDraft.read(editor)) ?? this.initial();
  });
  /** Beschreibung beim Öffnen, um Änderungen daran zu erkennen. */
  private readonly initialBody = computed(() =>
    initialModel(this.editor(), "", this.timeZone()).body,
  );

  protected readonly isCreate = computed(() => this.editor().mode === "create");
  /** Änderung einer ganzen Serie: nur Uhrzeit und Dauer, nicht der Tag. */
  protected readonly isSeries = computed(() => {
    const editor = this.editor();
    return editor.mode === "edit" && editor.scope === "series";
  });

  protected readonly heading = computed(() => {
    const editor = this.editor();
    if (editor.mode === "create") {
      return texts.calendar.newEvent;
    }
    return editor.scope === "series" ? this.t.editSeriesTitle : this.t.editTitle;
  });

  protected readonly repeatOptions = computed(() => repeatOptions(this.model().startDate));

  /** Ein neuer Termin, der sich wiederholt. */
  protected readonly repeats = computed(() => this.isCreate() && this.model().repeat !== "none");
  /** Einheit hinter dem Abstand, etwa „Wochen“. */
  protected readonly repeatUnit = computed(() => {
    const { repeat, repeatInterval } = this.model();
    return repeat === "none" ? "" : this.series.units[repeat](repeatInterval ?? 2);
  });
  /** Wochentag des ersten Termins; er gehört immer zur Serie. */
  protected readonly firstWeekday = computed(() => weekdayOf(this.model().startDate));
  protected readonly seriesText = computed(() => describeSeries(this.model()));

  /**
   * Schalter für Teams: `on`, wenn der Termin schon online stattfindet (das
   * lässt sich nicht zurücknehmen), `series` bei einem einzelnen Termin aus
   * einer Serie, `null`, wenn der Kalender keine Teams-Besprechungen kennt.
   */
  protected readonly teams = computed<"free" | "on" | "series" | null>(() => {
    const editor = this.editor();
    if (editor.mode === "edit" && editor.event.isOnlineMeeting) {
      return "on";
    }
    const calendar = this.chosenCalendar();
    if (calendar && !calendar.teamsMeetings) {
      return null;
    }
    return editor.mode === "edit" && editor.event.isRecurring && editor.scope === "occurrence"
      ? "series"
      : "free";
  });

  /** Das Enddatum fehlt erst, wenn jemand das Feld verlassen oder gespeichert hat. */
  protected readonly untilWrong = computed(() => {
    const field = this.f.repeatUntil();
    return field.invalid() && (field.touched() || field.value() !== "");
  });

  /** Erinnerungen zur Auswahl, samt einer ungewöhnlichen, die schon eingestellt ist. */
  protected readonly reminderOptions = computed(() => {
    const current = this.model().reminder;
    const options = reminderOptions();
    if (options.some((o) => o.value === current)) {
      return options;
    }
    return [...options, { value: current, label: describeReminder(Number(current)) }];
  });

  /** Hinweis unter den Feldern, wer was erfährt. */
  protected readonly inviteNote = computed(() => {
    const m = this.model();
    const invited = parseRecipients(m.required).recipients.length + parseRecipients(m.optional).recipients.length;
    if (invited === 0 || !this.canInvite()) {
      return null;
    }
    return this.isCreate()
      ? this.t.sendsInvitation
      : this.t.sendsUpdate;
  });

  /** Beginn und Ende als Zeitpunkte, ganztägig von Mitternacht zu Mitternacht. */
  protected readonly eventSpan = computed(() => this.spanOf(this.model()));

  /** Der Termin vor der Änderung: Er steht bei den schon Eingeladenen im Kalender. */
  protected readonly original = computed<OriginalEvent | null>(() => {
    const editor = this.editor();
    const span = editor.mode === "edit" ? this.spanOf(this.initial()) : null;
    if (editor.mode !== "edit" || !span) {
      return null;
    }
    const people = [editor.detail?.organizer, ...(editor.detail?.attendees ?? [])];
    return {
      ...span,
      addresses: new Set(people.flatMap((p) => (p?.address ? [p.address.toLowerCase()] : []))),
    };
  });

  protected readonly saveError = signal<CommandError | null>(null);

  protected readonly f = form(
    this.model,
    (p) => {
      validate(p.endTime, ({ valueOf }) => {
        const message = timeError(
          {
            ...this.model(),
            startDate: valueOf(p.startDate),
            startTime: valueOf(p.startTime),
            endDate: valueOf(p.endDate),
            endTime: valueOf(p.endTime),
            allDay: valueOf(p.allDay),
          },
          this.timeZone(),
        );
        return message ? { kind: "time", message } : undefined;
      });
      validate(p.required, ({ value }) => recipientError(value()));
      validate(p.optional, ({ value }) => recipientError(value()));
      validate(p.repeatUntil, ({ value, valueOf }) =>
        value() < valueOf(p.startDate)
          ? {
              kind: "until",
              message: value()
                ? this.t.seriesTooShort
                : this.t.untilMissing,
            }
          : undefined,
      );
      // Was gerade nicht zu sehen ist, soll das Speichern nicht aufhalten.
      hidden(p.repeatInterval, { when: () => !this.repeats() });
      hidden(p.repeatUntil, { when: () => !this.repeats() || this.model().repeatEnd !== "until" });
      hidden(p.repeatCount, { when: () => !this.repeats() || this.model().repeatEnd !== "count" });
      for (const [path, limit] of [
        [p.repeatInterval, MAX_INTERVAL],
        [p.repeatCount, MAX_COUNT],
      ] as const) {
        const error = numberError(limit);
        min(path, 1, { error });
        max(path, limit, { error });
        validate(path, ({ value }) => {
          const n = value();
          // Zu klein und zu groß melden schon `min` und `max`.
          return n === null || (!Number.isInteger(n) && n > 1 && n < limit) ? error : undefined;
        });
      }
      hidden(p.required, { when: () => !this.canInvite() });
      hidden(p.optional, { when: () => !this.canInvite() });
      disabled(p.startDate, { when: () => this.isSeries() });
      disabled(p.endDate, { when: () => this.isSeries() });
      disabled(p.allDay, { when: () => this.isSeries() });
      disabled(p.online, { when: () => this.teams() !== "free" });
    },
    { submission: { action: async () => this.save() } },
  );

  constructor() {
    afterNextRender(() => this.subjectField()?.nativeElement.focus());
    effect(() => {
      const [editor, model, initial] = [this.editor(), this.model(), this.initial()];
      untracked(() => this.store.formDraft.update(editor, model, initial));
    });

    // Verschiebt sich der Beginn, wandert das Ende mit; die Dauer bleibt.
    let previous: { editor: EventEditor; allDay: boolean; start: number } | null = null;
    effect(() => {
      const editor = this.editor();
      const m = this.model();
      const times = formTimes(m, this.timeZone());
      if (!times) {
        return;
      }
      const before = previous;
      previous = { editor, allDay: m.allDay, start: times.start.getTime() };
      if (!before || before.editor !== editor || before.allDay !== m.allDay) {
        return;
      }
      const delta = times.start.getTime() - before.start;
      if (delta !== 0) {
        untracked(() => this.shiftEnd(delta));
      }
    });
  }

  /** Nimmt einen Wochentag in die Serie auf oder heraus. */
  protected toggleDay(day: Weekday, on: boolean): void {
    this.model.update((m) => ({
      ...m,
      repeatDays: on ? [...m.repeatDays, day] : m.repeatDays.filter((d) => d !== day),
    }));
  }

  /** Strg+Enter speichert. */
  protected saveNow(event: Event): void {
    event.preventDefault();
    void submit(this.f);
  }

  protected close(): void {
    this.store.closeEditor();
  }

  /** Legt den Beginn auf `start`; das Ende wandert mit wie bei einer Eingabe. */
  protected moveTo(start: Date): void {
    const { date, time } = splitWall(start, this.timeZone());
    this.model.update((m) => ({ ...m, startDate: date, startTime: m.allDay ? m.startTime : time }));
  }

  private spanOf(m: EventFormModel): Span | null {
    if (!m.allDay) {
      return formTimes(m, this.timeZone());
    }
    const start = wallToUtc(m.startDate, "00:00", this.timeZone());
    const last = wallToUtc(m.endDate, "00:00", this.timeZone());
    return start && last
      ? { start, end: wallToUtc(addDays(m.endDate, 1), "00:00", this.timeZone())! }
      : null;
  }

  private shiftEnd(deltaMs: number): void {
    this.model.update((m) => {
      if (m.allDay) {
        return { ...m, endDate: addDays(m.endDate, Math.round(deltaMs / 86_400_000)) };
      }
      const times = formTimes(m, this.timeZone());
      if (!times) {
        return m;
      }
      const end = splitWall(new Date(times.end.getTime() + deltaMs), this.timeZone());
      return { ...m, endDate: end.date, endTime: end.time };
    });
  }

  private async save(): Promise<undefined> {
    this.saveError.set(null);
    const editor = this.editor();
    const model = this.model();
    const input = toEventInput(
      // Ein Wechsel des Kalenders kann Schalter und Teilnehmende wieder genommen haben.
      {
        ...model,
        online: model.online && this.teams() !== null,
        ...(this.canInvite() ? {} : { required: "", optional: "" }),
      },
      this.timeZone(),
      editor.mode,
      this.initialBody(),
    );
    if (!input) {
      return undefined;
    }
    try {
      if (editor.mode === "create") {
        await this.store.createEvent(input);
      } else {
        await this.store.updateEvent(editor.event.id, editor.scope, input);
      }
    } catch (error) {
      this.saveError.set(toCommandError(error));
    }
    return undefined;
  }
}
