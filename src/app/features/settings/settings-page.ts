import { NgTemplateOutlet } from "@angular/common";
import {
  Component,
  DOCUMENT,
  ElementRef,
  Injector,
  afterNextRender,
  computed,
  inject,
  linkedSignal,
  viewChild,
} from "@angular/core";

import { describeError } from "../../shared/command-error";
import { rescueFocus } from "../../shared/focus-rescue";
import { Icon } from "../../shared/icons/icon";
import { AccountList } from "../account/account-list";
import { OwnAccount } from "../account/own-account";
import { SessionStore } from "../account/session-store";
import { AutoReplySection } from "../auto-reply/auto-reply-section";
import { describeReminder } from "../calendar/calendar-format";
import { REMINDER_OPTIONS, reminderValue } from "../calendar/event-form-model";
import { RulesSection } from "../rules/rules-section";
import { WorkspaceStore } from "../workspace/workspace-store";
import { ColorSettings } from "./color-settings";
import { LayoutChoice } from "./layout-choice";
import { Layout, Settings, SettingsApi, StartArea, Theme } from "./settings-api";
import { SettingsStore } from "./settings-store";
import { SignatureEditor } from "./signature-editor";

interface Option<T> {
  value: T;
  label: string;
}

/** Abschnitte in der Reihenfolge der Leiste; zu sehen ist immer nur einer. */
const SECTIONS = [
  { id: "settings-account", label: "Konten" },
  { id: "settings-general", label: "Allgemein" },
  { id: "settings-colors", label: "Farben" },
  { id: "settings-mail", label: "Mail" },
  { id: "settings-absence", label: "Abwesenheit" },
  { id: "settings-rules", label: "Regeln" },
  { id: "settings-calendar", label: "Kalender" },
  { id: "settings-notifications", label: "Benachrichtigungen" },
  { id: "settings-background", label: "Hintergrund" },
] as const;

type SectionId = (typeof SECTIONS)[number]["id"];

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

/** Bis `MAX_SEND_DELAY_SECS` im Rust-Kern. */
const SEND_DELAYS: Option<number>[] = [
  { value: 0, label: "Keine, sofort senden" },
  ...[5, 10, 20, 30].map((secs) => ({ value: secs, label: sendDelayLabel(secs) })),
];

function sendDelayLabel(secs: number): string {
  return `${secs} Sekunden`;
}

function clockLabel(minutes: number): string {
  return `${Math.floor(minutes / 60)}:${String(minutes % 60).padStart(2, "0")} Uhr`;
}

/** Auswahl samt eines ungewöhnlichen Werts, der schon eingestellt ist (etwa von Hand). */
function withCurrent<T>(options: Option<T>[], current: T, label: (value: T) => string): Option<T>[] {
  return options.some((o) => o.value === current) ? options : [...options, { value: current, label: label(current) }];
}

/**
 * Einstellungen: Konten, Allgemein, Farben, Mail, Abwesenheit, Regeln, Kalender, Benachrichtigungen
 * und Abruf im Hintergrund, je Abschnitt eine Ansicht. Jede Änderung wirkt sofort und wird gespeichert;
 * einen Knopf zum Speichern haben nur der Editor für Regeln und die Abwesenheitsnotiz.
 */
@Component({
  selector: "app-settings-page",
  imports: [
    AccountList,
    AutoReplySection,
    ColorSettings,
    Icon,
    LayoutChoice,
    NgTemplateOutlet,
    RulesSection,
    SignatureEditor,
  ],
  templateUrl: "./settings-page.html",
  styleUrl: "./settings-page.css",
})
export class SettingsPage {
  protected readonly store = inject(SettingsStore);
  protected readonly session = inject(SessionStore);
  private readonly own = inject(OwnAccount);
  private readonly api = inject(SettingsApi);
  private readonly workspace = inject(WorkspaceStore);
  private readonly document = inject(DOCUMENT);
  private readonly injector = inject(Injector);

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
  protected readonly sendDelays = computed(() =>
    withCurrent(SEND_DELAYS, this.settings().mail.sendDelaySecs, sendDelayLabel),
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

  /** Wem Signatur, Notiz und Regeln gehören; `null` bei nur einem Konto. */
  protected readonly shownAddress = computed(() => {
    const account = this.session.account();
    return account && this.session.distinguishingName(account.id);
  });
  /** Die Abwesenheitsnotiz gehört immer zu einem Konto, nie zu einem geteilten Postfach. */
  protected readonly ownAddress = computed(() => {
    const account = this.own.account();
    return account && this.session.distinguishingName(account.id);
  });
  /** Geteilte Postfächer haben dafür eigene Schalter. */
  protected readonly mailboxHint = computed(() =>
    this.session.accounts().some((a) => a.mailbox)
      ? " Für geteilte Postfächer stellst du das unter „Konten“ ein."
      : "",
  );
  protected readonly from = computed(() => {
    const address = this.shownAddress();
    return address ? ` von ${address}` : "";
  });

  protected readonly reminderValue = reminderValue;

  private readonly title = viewChild<ElementRef<HTMLElement>>("title");
  private readonly content = viewChild.required<ElementRef<HTMLElement>>("content");

  /** Abschnitt, der gerade offen ist. Die anderen bleiben ausgeblendet bestehen, samt einer halb fertigen Regel. */
  protected readonly current = linkedSignal<SectionId>(() => {
    const section = this.workspace.settingsRequest()?.section;
    return SECTIONS.find((s) => s.id === section)?.id ?? SECTIONS[0].id;
  });

  constructor() {
    // Der Bereich davor ist mit dem Fokus verschwunden.
    rescueFocus(
      () => this.workspace.settingsRequest(),
      () => {
        const requested = this.workspace.settingsRequest()
          ? this.document.getElementById(`${this.current()}-title`)
          : null;
        (requested ?? this.title()?.nativeElement)?.focus();
      },
      () => true,
    );
  }

  protected open(id: SectionId): void {
    // Merkt es sich auch, damit ein Kontowechsel hier bleibt.
    this.workspace.openSettings(id);
    // Vorher ist der Abschnitt noch ausgeblendet und nimmt keinen Fokus an.
    afterNextRender(
      () => {
        this.content().nativeElement.scrollTop = 0;
        this.document.getElementById(`${id}-title`)?.focus({ preventScroll: true });
      },
      { injector: this.injector },
    );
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

  protected setMascot(shown: boolean): void {
    this.store.update("general", { mascotHidden: !shown });
  }

  protected setMail(
    key: "threaded" | "markReadOnOpen" | "signatureOnReplies",
    value: boolean,
  ): void {
    this.store.update("mail", { [key]: value });
  }

  protected setSendDelay(value: string): void {
    const secs = Number(value);
    if (Number.isInteger(secs)) {
      this.store.update("mail", { sendDelaySecs: secs });
    }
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
}
