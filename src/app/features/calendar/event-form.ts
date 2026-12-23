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
import { FormField, FormRoot, disabled, form, submit, validate } from "@angular/forms/signals";

import { CommandError, describeError, toCommandError } from "../../shared/command-error";
import { Icon } from "../../shared/icons/icon";
import { MailEditor } from "../mail/mail-editor";
import { RecipientField } from "../mail/recipient-field";
import { parseRecipients } from "../mail/recipients";
import { SettingsStore } from "../settings/settings-store";
import { describeReminder } from "./calendar-format";
import { CalendarStore, EventEditor } from "./calendar-store";
import { addDays, splitWall, systemTimeZone } from "./calendar-time";
import {
  EventFormModel,
  REMINDER_OPTIONS,
  ReminderDefaults,
  SHOW_AS_OPTIONS,
  formTimes,
  initialModel,
  repeatOptions,
  timeError,
  toEventInput,
} from "./event-form-model";

/** Fehler für eine Zeile mit unverständlichen Adressen. */
function recipientError(line: string) {
  const { invalid } = parseRecipients(line);
  return invalid.length === 0
    ? undefined
    : { kind: "recipients", message: `Keine gültige Mailadresse: ${invalid.join(", ")}` };
}

/**
 * Formular für einen neuen Termin oder die Änderung eines vorhandenen bzw.
 * seiner ganzen Serie. Zeiten gelten in der Zeitzone des Systems; ändert
 * sich der Beginn, wandert das Ende mit. Speichern legt die Änderung in die
 * allgemeine Outbox; der Termin steht sofort im Kalender.
 */
@Component({
  selector: "app-event-form",
  imports: [FormField, FormRoot, Icon, MailEditor, RecipientField],
  templateUrl: "./event-form.html",
  styleUrl: "./event-form.css",
})
export class EventForm {
  private readonly store = inject(CalendarStore);
  private readonly settings = inject(SettingsStore);

  readonly editor = input.required<EventEditor>();
  /** Zeitzone für Beginn und Ende; Vorgabe ist die des Systems. */
  readonly timeZone = input(systemTimeZone());

  private readonly subjectField = viewChild<ElementRef<HTMLInputElement>>("subjectField");

  protected readonly calendars = this.store.editableCalendars;
  protected readonly showAsOptions = SHOW_AS_OPTIONS;
  protected readonly describeError = describeError;

  private readonly defaultCalendarId = computed(
    () => this.calendars().find((c) => c.isDefault)?.id ?? this.calendars()[0]?.id ?? "",
  );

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
      return "Neuer Termin";
    }
    return editor.scope === "series" ? "Serie bearbeiten" : "Termin bearbeiten";
  });

  protected readonly repeatOptions = computed(() => repeatOptions(this.model().startDate));

  /** Erinnerungen zur Auswahl, samt einer ungewöhnlichen, die schon eingestellt ist. */
  protected readonly reminderOptions = computed(() => {
    const current = this.model().reminder;
    if (REMINDER_OPTIONS.some((o) => o.value === current)) {
      return REMINDER_OPTIONS;
    }
    return [...REMINDER_OPTIONS, { value: current, label: describeReminder(Number(current)) }];
  });

  /** Hinweis unter den Feldern, wer was erfährt. */
  protected readonly inviteNote = computed(() => {
    const m = this.model();
    const invited = parseRecipients(m.required).recipients.length + parseRecipients(m.optional).recipients.length;
    if (invited === 0) {
      return null;
    }
    return this.isCreate()
      ? "Die Teilnehmenden bekommen eine Einladung."
      : "Die Teilnehmenden bekommen die Änderung.";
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
        valueOf(p.repeat) !== "none" && value() && value() < valueOf(p.startDate)
          ? { kind: "until", message: "Die Serie endet vor ihrem ersten Termin." }
          : undefined,
      );
      disabled(p.startDate, { when: () => this.isSeries() });
      disabled(p.endDate, { when: () => this.isSeries() });
      disabled(p.allDay, { when: () => this.isSeries() });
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

  /** Strg+Enter speichert. */
  protected saveNow(event: Event): void {
    event.preventDefault();
    void submit(this.f);
  }

  protected close(): void {
    this.store.closeEditor();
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
    const input = toEventInput(
      this.model(),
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
