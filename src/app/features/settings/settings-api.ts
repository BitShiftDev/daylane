import { Service } from "@angular/core";
import { invoke } from "@tauri-apps/api/core";

/** Spiegel der Rust-Typen in `src-tauri/src/settings.rs` und `commands/settings.rs`. */
export type WorkArea = "mail" | "calendar" | "contacts";
export type StartArea = "last" | WorkArea;
export type Theme = "system" | "light" | "dark";
/** `lane` ist die Oberfläche rund um die Zeitspur, `classic` die mit der Leiste links. */
export type Layout = "lane" | "classic";
/** Ansichten, Namen wie in FullCalendar. */
export type CalendarView = "timeGridDay" | "timeGridWeek" | "dayGridMonth";

export interface Settings {
  general: {
    startArea: StartArea;
    /** Zuletzt geöffneter Bereich, für `startArea: "last"`. */
    lastArea: WorkArea;
    theme: Theme;
    layout: Layout;
    /** Die Einführung in „Angekommen“ ist weggeklickt. */
    introSeen: boolean;
  };
  mail: {
    threaded: boolean;
    markReadOnOpen: boolean;
    /** Regeln vorschlagen, wenn jemand Mails immer wieder gleich wegräumt. */
    suggestRules: boolean;
    /** Bedenkzeit nach „Senden“ in Sekunden; 0 sendet sofort. */
    sendDelaySecs: number;
    /** Signatur als HTML; leer, wenn es keine gibt. */
    signature: string;
    signatureOnReplies: boolean;
    /** Konto, das der Abwesenheitsnotiz schon zugestimmt hat; nur dafür fragt Daylane beim Start nach ihr. */
    autoReplyAccount: string | null;
  };
  calendar: {
    view: CalendarView;
    hiddenCalendars: string[];
    /** Erster Tag der Woche, 0 = Sonntag bis 6 = Samstag. */
    firstDay: number;
    /** Uhrzeit, bis zu der Tag und Woche beim Öffnen rollen, in Minuten nach Mitternacht. */
    dayStartMinutes: number;
    /** Minuten vor Beginn; `null` ohne Erinnerung. */
    defaultReminder: number | null;
    defaultAllDayReminder: number | null;
  };
  /** Spalten der klassischen Oberfläche, Breiten in Pixeln. */
  classic: {
    sideHidden: boolean;
    sideWidth: number;
    listWidth: number;
  };
  notifications: {
    newMail: boolean;
    reminders: boolean;
  };
  background: {
    syncIntervalSecs: number;
    /** Schließen versteckt das Fenster nur; ein zweiter Start holt es zurück. */
    keepRunning: boolean;
  };
}

/** Wie die Anmeldung eingerichtet ist (`config.json`); nur zur Anzeige. */
export interface SetupInfo {
  settingsPath: string;
  configPath: string;
  clientId: string | null;
  tenant: string | null;
  people: boolean;
}

export interface SettingsState {
  settings: Settings;
  /** Noch keine `settings.json`: Werte aus dem `localStorage` einmalig übernehmen. */
  fresh: boolean;
  /** Warum die Datei beim Start nicht gelesen werden konnte. */
  problem: string | null;
  setup: SetupInfo;
}

/** Vorgaben, gleich denen im Rust-Kern; gelten, bis die Datei gelesen ist. */
export const DEFAULT_SETTINGS: Settings = {
  general: {
    startArea: "last",
    lastArea: "mail",
    theme: "system",
    layout: "lane",
    introSeen: false,
  },
  mail: {
    threaded: true,
    markReadOnOpen: true,
    suggestRules: true,
    sendDelaySecs: 10,
    signature: "",
    signatureOnReplies: true,
    autoReplyAccount: null,
  },
  calendar: {
    view: "timeGridWeek",
    hiddenCalendars: [],
    firstDay: 1,
    dayStartMinutes: 7 * 60 + 30,
    defaultReminder: 15,
    defaultAllDayReminder: 24 * 60,
  },
  classic: { sideHidden: false, sideWidth: 216, listWidth: 360 },
  notifications: { newMail: true, reminders: true },
  background: { syncIntervalSecs: 60, keepRunning: false },
};

/** Tauri-Kommandos für die Einstellungen. */
@Service()
export class SettingsApi {
  settings(): Promise<SettingsState> {
    return invoke("settings");
  }

  /** Speichert alles auf einmal; zurück kommt, was gilt (zurechtgerückt). */
  update(settings: Settings): Promise<Settings> {
    return invoke("update_settings", { settings });
  }

  /** Beendet die App, auch wenn sie bei geschlossenem Fenster weiterliefe. */
  quit(): Promise<void> {
    return invoke("quit");
  }
}
