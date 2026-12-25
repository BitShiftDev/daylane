import {
  Component,
  DOCUMENT,
  ElementRef,
  Injector,
  afterNextRender,
  afterRenderEffect,
  computed,
  inject,
  linkedSignal,
  viewChild,
} from "@angular/core";

import { describeError } from "../../shared/command-error";
import { rescueFocus } from "../../shared/focus-rescue";
import { Icon } from "../../shared/icons/icon";
import { dateFormat } from "../../texts/format";
import { texts } from "../../texts/texts";
import { AccountList } from "../account/account-list";
import { AutoReplyAccount, CalendarAccount, ContactsAccount } from "../account/own-account";
import { SessionStore } from "../account/session-store";
import { AutoReplySection } from "../auto-reply/auto-reply-section";
import { describeReminder } from "../calendar/calendar-format";
import { reminderOptions, reminderValue } from "../calendar/event-form-model";
import { RulesSection } from "../rules/rules-section";
import { WorkspaceStore } from "../workspace/workspace-store";
import { ColorSettings } from "./color-settings";
import { LanguageSelect } from "./language-select";
import { LanguageSwitch } from "./language-switch";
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
  { id: "settings-account", name: "accounts" },
  { id: "settings-general", name: "general" },
  { id: "settings-colors", name: "colors" },
  { id: "settings-mail", name: "mail" },
  { id: "settings-absence", name: "absence" },
  { id: "settings-rules", name: "rules" },
  { id: "settings-calendar", name: "calendar" },
  { id: "settings-notifications", name: "notifications" },
  { id: "settings-background", name: "background" },
] as const;

type SectionId = (typeof SECTIONS)[number]["id"];

const START_AREAS: readonly StartArea[] = ["last", "mail", "calendar", "contacts"];
const THEMES: readonly Theme[] = ["system", "light", "dark"];
/** Wie in `Settings.calendar.firstDay`, 0 = Sonntag. */
const FIRST_DAYS = [1, 0, 6];
/** 5:00 bis 12:00 in halben Stunden. */
const DAY_STARTS = Array.from({ length: 15 }, (_, i) => 5 * 60 + i * 30);
const SYNC_INTERVALS = [60, 120, 300, 900, 1800, 3600];
/** Bis `MAX_SEND_DELAY_SECS` im Rust-Kern. */
const SEND_DELAYS = [0, 5, 10, 20, 30];

function startAreaLabel(area: StartArea): string {
  return area === "last" ? texts.settings.general.lastArea : texts.workspace.areas[area];
}

function weekdayLabel(day: number): string {
  // Der 1. Januar 2023 war ein Sonntag.
  return dateFormat({ weekday: "long" }).format(new Date(2023, 0, 1 + day));
}

function clockLabel(minutes: number): string {
  return texts.settings.calendar.clock(new Date(2023, 0, 1, 0, minutes));
}

function syncIntervalLabel(secs: number): string {
  const { everyHour, everyMinutes } = texts.settings.background;
  return secs === 3600 ? everyHour : everyMinutes(Math.round(secs / 60));
}

function sendDelayLabel(secs: number): string {
  const { noSendDelay, seconds } = texts.settings.mail;
  return secs === 0 ? noSendDelay : seconds(secs);
}

function optionsOf<T>(values: readonly T[], label: (value: T) => string): Option<T>[] {
  return values.map((value) => ({ value, label: label(value) }));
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
    LanguageSelect,
    LayoutChoice,
    RulesSection,
    SignatureEditor,
  ],
  templateUrl: "./settings-page.html",
  styleUrl: "./settings-page.css",
})
export class SettingsPage {
  protected readonly t = texts.settings;
  protected readonly dismiss = texts.common.dismiss;
  protected readonly store = inject(SettingsStore);
  protected readonly session = inject(SessionStore);
  private readonly autoReply = inject(AutoReplyAccount);
  private readonly calendar = inject(CalendarAccount);
  private readonly contacts = inject(ContactsAccount);
  protected readonly language = inject(LanguageSwitch);
  private readonly api = inject(SettingsApi);
  private readonly workspace = inject(WorkspaceStore);
  private readonly document = inject(DOCUMENT);
  private readonly injector = inject(Injector);

  protected readonly describeError = describeError;
  protected readonly themes = optionsOf(THEMES, (theme) => this.t.general.themes[theme]);
  protected readonly firstDays = optionsOf(FIRST_DAYS, weekdayLabel);

  protected readonly settings = this.store.settings;

  /** Diese Einstellungen gelten für alle Konten; es genügt eines mit Kalender. */
  protected readonly hasCalendar = computed(
    () => this.unknown() || this.calendar.accounts().length > 0,
  );
  private readonly hasContacts = computed(
    () => this.unknown() || this.contacts.accounts().length > 0,
  );
  /** Die Konten sind noch nicht geladen. */
  private readonly unknown = computed(() => this.session.accountIds().length === 0);

  protected readonly sections = computed(() =>
    SECTIONS.filter(({ name }) => {
      switch (name) {
        case "calendar":
          return this.hasCalendar();
        case "absence":
          return this.unknown() || this.autoReply.available();
        default:
          return true;
      }
    }),
  );

  /** Die Kontakte heißen in der Zeitspur „Personen“, wie in ihrer Kopfzeile. */
  protected readonly startAreas = computed(() => {
    const lane = this.settings().general.layout === "lane";
    const areas = START_AREAS.filter(
      (area) =>
        (area !== "calendar" || this.hasCalendar()) && (area !== "contacts" || this.hasContacts()),
    );
    return optionsOf(areas, (area) =>
      area === "contacts" && lane ? texts.workspace.areas.people : startAreaLabel(area),
    );
  });

  protected readonly dayStarts = computed(() =>
    withCurrent(optionsOf(DAY_STARTS, clockLabel), this.settings().calendar.dayStartMinutes, clockLabel),
  );
  protected readonly sendDelays = computed(() =>
    withCurrent(optionsOf(SEND_DELAYS, sendDelayLabel), this.settings().mail.sendDelaySecs, sendDelayLabel),
  );
  protected readonly syncIntervals = computed(() =>
    withCurrent(
      optionsOf(SYNC_INTERVALS, syncIntervalLabel),
      this.settings().background.syncIntervalSecs,
      syncIntervalLabel,
    ),
  );
  protected readonly reminders = computed(() => {
    const calendar = this.settings().calendar;
    let options = reminderOptions();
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
    const account = this.autoReply.account();
    return account && this.session.distinguishingName(account.id);
  });
  /** Geteilte Postfächer haben dafür eigene Schalter. */
  protected readonly mailboxHint = computed(() =>
    this.session.accounts().some((a) => a.mailbox) ? ` ${this.t.mailboxesElsewhere}` : "",
  );

  protected readonly reminderValue = reminderValue;

  private readonly title = viewChild<ElementRef<HTMLElement>>("title");
  private readonly content = viewChild.required<ElementRef<HTMLElement>>("content");

  /** Abschnitt, der gerade offen ist. Die anderen bleiben ausgeblendet bestehen, samt einer halb fertigen Regel. */
  protected readonly current = linkedSignal<SectionId>(() => {
    const section = this.workspace.settingsRequest()?.section;
    return this.sections().find((s) => s.id === section)?.id ?? SECTIONS[0].id;
  });

  constructor() {
    // Die Meldung steht ganz oben; weiter unten sähe man sie nicht.
    afterRenderEffect(() => {
      if (this.store.error()) {
        this.content().nativeElement.scrollTop = 0;
      }
    });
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
    const startArea = START_AREAS.find((area) => area === value);
    if (startArea) {
      this.store.update("general", { startArea });
    }
  }

  protected setTheme(value: string): void {
    const theme = THEMES.find((t) => t === value);
    if (theme) {
      this.store.update("general", { theme });
    }
  }

  protected setLayout(layout: Layout): void {
    this.store.update("general", { layout });
  }

  protected setMascot(showMascot: boolean): void {
    this.store.update("general", { showMascot });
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
