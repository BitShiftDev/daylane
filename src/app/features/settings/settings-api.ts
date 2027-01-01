import { Service } from "@angular/core";
import { invoke } from "@tauri-apps/api/core";

import type { Language } from "../../texts/texts";

/** Spiegel der Rust-Typen in `src-tauri/src/settings.rs` und `commands/settings.rs`. */
export type WorkArea = "mail" | "calendar" | "contacts";
export type StartArea = "last" | WorkArea;
export type Theme = "system" | "light" | "dark";
/** `lane` ist die Oberfläche rund um die Zeitspur, `classic` die mit der Leiste links. */
export type Layout = "lane" | "classic";
/** Gewählte Sprache; `system` folgt dem System. */
export type LanguageChoice = "system" | Language;
/** Ansichten, Namen wie in FullCalendar. */
export type CalendarView = "timeGridDay" | "timeGridWeek" | "dayGridMonth";

/** Eigene Farben (`#rrggbb`) je Farbrolle ohne `--`; ohne Eintrag gilt die Vorgabe aus `colors.css`. */
export type CustomColors = Readonly<Record<string, string>>;

export interface Signature {
  id: string;
  /** Darf leer sein oder doppelt vorkommen. */
  name: string;
  html: string;
}

/** IDs aus `signatureList`; `null` heißt „Keine“. */
export interface SignatureDefaults {
  newMail: string | null;
  /** Für Antworten und Weiterleitungen. */
  replies: string | null;
}

export interface Settings {
  general: {
    startArea: StartArea;
    /** Zuletzt geöffneter Bereich, für `startArea: "last"`. */
    lastArea: WorkArea;
    /** ID des zuletzt gezeigten Kontos; `null`, solange niemand umgeschaltet hat. */
    lastAccount: string | null;
    /** Statt eines Kontos zeigt die Oberfläche alle zusammen. */
    allAccounts: boolean;
    /**
     * `null` ohne Angabe, bei Installationen aus der Zeit vor der Sprachwahl. Dann
     * gilt Deutsch; was sonst gilt, entscheidet der Kern (`language.rs`).
     */
    language: LanguageChoice | null;
    theme: Theme;
    layout: Layout;
    /** Dayli, das Maskottchen, zeigen; sonst stehen an ihren Stellen Symbole. */
    showMascot: boolean;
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
    signatureList: readonly Signature[];
    /** Je Konto-ID, auch abgemeldeter; ohne Eintrag gilt „Keine“. */
    signatureDefaults: Readonly<Record<string, SignatureDefaults>>;
    /** Bis 0.5.0 die Signatur je Konto-ID; `SignatureStore` zieht sie samt den beiden folgenden um. */
    signatures?: Readonly<Record<string, string>>;
    /** Noch davor die Signatur des einzigen Kontos. */
    signature?: string;
    /** Ohne Angabe standen die alten Signaturen auch unter Antworten. */
    signatureOnReplies?: boolean;
    /** Konten, die der Abwesenheitsnotiz schon zugestimmt haben; nur für sie fragt Daylane beim Start nach ihr. */
    autoReplyAccounts: string[];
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
  /** Eigene Farben, getrennt für das helle und das dunkle Design. */
  colors: {
    light: CustomColors;
    dark: CustomColors;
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
    lastAccount: null,
    allAccounts: false,
    language: null,
    theme: "system",
    layout: "lane",
    showMascot: true,
    introSeen: false,
  },
  mail: {
    threaded: true,
    markReadOnOpen: true,
    suggestRules: true,
    sendDelaySecs: 10,
    signatureList: [],
    signatureDefaults: {},
    autoReplyAccounts: [],
  },
  calendar: {
    view: "timeGridWeek",
    hiddenCalendars: [],
    firstDay: 1,
    dayStartMinutes: 7 * 60 + 30,
    defaultReminder: 15,
    defaultAllDayReminder: 24 * 60,
  },
  colors: {
    light: {},
    dark: {},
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
