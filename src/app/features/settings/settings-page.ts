import { Component, ElementRef, computed, inject, signal, viewChild } from "@angular/core";

import { describeError } from "../../shared/command-error";
import { rescueFocus } from "../../shared/focus-rescue";
import { Icon } from "../../shared/icons/icon";
import { StepFocus } from "../../shared/step-focus";
import { SessionStore } from "../account/session-store";
import { describeReminder } from "../calendar/calendar-format";
import { REMINDER_OPTIONS, reminderValue } from "../calendar/event-form-model";
import { RuleBackup } from "../rules/rule-backup";
import { RulesSection } from "../rules/rules-section";
import { RulesStore } from "../rules/rules-store";
import { LayoutChoice } from "./layout-choice";
import { Layout, Settings, SettingsApi, StartArea, Theme } from "./settings-api";
import { SettingsStore } from "./settings-store";

interface Option<T> {
  value: T;
  label: string;
}

/** Abschnitte der Seite, in dieser Reihenfolge auch in der Leiste. */
const SECTIONS = [
  { id: "settings-account", label: "Konto" },
  { id: "settings-general", label: "Allgemein" },
  { id: "settings-mail", label: "Mail" },
  { id: "settings-rules", label: "Regeln" },
  { id: "settings-calendar", label: "Kalender" },
  { id: "settings-notifications", label: "Benachrichtigungen" },
  { id: "settings-background", label: "Hintergrund" },
] as const;

const START_AREAS: Option<StartArea>[] = [
  { value: "last", label: "Zuletzt genutzter Bereich" },
  { value: "mail", label: "Mail" },
  { value: "calendar", label: "Kalender" },
  { value: "contacts", label: "Kontakte" },
];

const THEMES: Option<Theme>[] = [
  { value: "system", label: "Wie im System" },
  { value: "light", label: "Hell" },
  { value: "dark", label: "Dunkel" },
];

const FIRST_DAYS: Option<number>[] = [
  { value: 1, label: "Montag" },
  { value: 0, label: "Sonntag" },
  { value: 6, label: "Samstag" },
];

/** 5:00 bis 12:00 in halben Stunden. */
const DAY_STARTS: Option<number>[] = Array.from({ length: 15 }, (_, i) => {
  const minutes = 5 * 60 + i * 30;
  return { value: minutes, label: clockLabel(minutes) };
});

const SYNC_INTERVALS: Option<number>[] = [
  { value: 60, label: "Jede Minute" },
  { value: 120, label: "Alle 2 Minuten" },
  { value: 300, label: "Alle 5 Minuten" },
  { value: 900, label: "Alle 15 Minuten" },
  { value: 1800, label: "Alle 30 Minuten" },
  { value: 3600, label: "Jede Stunde" },
];

function clockLabel(minutes: number): string {
  return `${Math.floor(minutes / 60)}:${String(minutes % 60).padStart(2, "0")} Uhr`;
}

/** Auswahl samt eines ungewöhnlichen Werts, der schon eingestellt ist (etwa von Hand). */
function withCurrent<T>(options: Option<T>[], current: T, label: (value: T) => string): Option<T>[] {
  return options.some((o) => o.value === current) ? options : [...options, { value: current, label: label(current) }];
}

/**
 * Einstellungen: Konto, Allgemein, Mail, Regeln, Kalender, Benachrichtigungen
 * und Abruf im Hintergrund. Jede Änderung wirkt sofort und wird gespeichert;
 * einen Knopf zum Speichern hat nur der Editor für Regeln.
 */
@Component({
  selector: "app-settings-page",
  imports: [Icon, LayoutChoice, RuleBackup, RulesSection, StepFocus],
  templateUrl: "./settings-page.html",
  styleUrl: "./settings-page.css",
})
export class SettingsPage {
  protected readonly store = inject(SettingsStore);
  protected readonly session = inject(SessionStore);
  protected readonly rules = inject(RulesStore);
  private readonly api = inject(SettingsApi);

  protected readonly describeError = describeError;
  protected readonly sections = SECTIONS;
  protected readonly themes = THEMES;
  protected readonly firstDays = FIRST_DAYS;

  protected readonly settings = this.store.settings;

  /** Die Kontakte heißen in der Zeitspur „Personen“, wie in ihrer Kopfzeile. */
  protected readonly startAreas = computed(() =>
    this.settings().general.layout === "lane"
      ? START_AREAS.map((o) => (o.value === "contacts" ? { ...o, label: "Personen" } : o))
      : START_AREAS,
  );

  protected readonly dayStarts = computed(() =>
    withCurrent(DAY_STARTS, this.settings().calendar.dayStartMinutes, clockLabel),
  );
  protected readonly syncIntervals = computed(() =>
    withCurrent(SYNC_INTERVALS, this.settings().background.syncIntervalSecs, (secs) =>
      `Alle ${Math.round(secs / 60)} Minuten`,
    ),
  );
  protected readonly reminders = computed(() => {
    const calendar = this.settings().calendar;
    let options = REMINDER_OPTIONS;
    for (const minutes of [calendar.defaultReminder, calendar.defaultAllDayReminder]) {
      options = withCurrent(options, reminderValue(minutes), (v) => describeReminder(Number(v)));
    }
    return options;
  });

  /** Rückfrage vor dem Abmelden, weil es die lokalen Daten löscht. */
  protected readonly confirmingSignOut = signal(false);

  protected readonly reminderValue = reminderValue;

  private readonly title = viewChild<ElementRef<HTMLElement>>("title");
  private readonly content = viewChild.required<ElementRef<HTMLElement>>("content");

  /** Abschnitt, der gerade zu sehen ist; die Leiste hebt ihn hervor. */
  protected readonly current = signal<string>(SECTIONS[0].id);
  /** Aus der Leiste angesprungen: Der gilt, bis jemand selbst rollt, auch wenn er nicht bis nach oben kommt. */
  protected readonly jumped = signal(false);

  constructor() {
    // Der Bereich davor ist mit dem Fokus verschwunden.
    rescueFocus(
      () => null,
      () => this.title()?.nativeElement.focus(),
      () => true,
    );
  }

  protected jumpTo(id: string): void {
    this.current.set(id);
    this.jumped.set(true);
    document.getElementById(`${id}-title`)?.focus({ preventScroll: true });
    document.getElementById(id)?.scrollIntoView({ block: "start" });
  }

  protected followScroll(): void {
    if (this.jumped()) {
      return;
    }
    const content = this.content().nativeElement;
    const atEnd = content.scrollTop + content.clientHeight >= content.scrollHeight - 2;
    const line = content.getBoundingClientRect().top + content.clientHeight / 3;
    const passed = SECTIONS.filter(
      ({ id }) => (document.getElementById(id)?.getBoundingClientRect().top ?? Infinity) <= line,
    );
    this.current.set((atEnd ? SECTIONS.at(-1) : passed.at(-1))?.id ?? SECTIONS[0].id);
  }

  protected setStartArea(value: string): void {
    const startArea = START_AREAS.find((o) => o.value === value)?.value;
    if (startArea) {
      this.store.update("general", { startArea });
    }
  }

  protected setTheme(value: string): void {
    const theme = THEMES.find((o) => o.value === value)?.value;
    if (theme) {
      this.store.update("general", { theme });
    }
  }

  protected setLayout(layout: Layout): void {
    this.store.update("general", { layout });
  }

  protected setMail(key: keyof Settings["mail"], value: boolean): void {
    this.store.update("mail", { [key]: value });
  }

  protected setNotification(key: keyof Settings["notifications"], value: boolean): void {
    this.store.update("notifications", { [key]: value });
  }

  protected setCalendarNumber(key: "firstDay" | "dayStartMinutes", value: string): void {
    const n = Number(value);
    if (Number.isInteger(n)) {
      this.store.update("calendar", { [key]: n });
    }
  }

  protected setReminder(key: "defaultReminder" | "defaultAllDayReminder", value: string): void {
    const minutes = value === "none" ? null : Number(value);
    if (minutes === null || Number.isInteger(minutes)) {
      this.store.update("calendar", { [key]: minutes });
    }
  }

  protected setSyncInterval(value: string): void {
    const secs = Number(value);
    if (Number.isInteger(secs)) {
      this.store.update("background", { syncIntervalSecs: secs });
    }
  }

  protected setKeepRunning(keepRunning: boolean): void {
    this.store.update("background", { keepRunning });
  }

  protected quit(): void {
    void this.api.quit();
  }

  protected async signOut(): Promise<void> {
    this.confirmingSignOut.set(false);
    await this.session.signOut();
  }
}
