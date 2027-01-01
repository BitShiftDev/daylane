import { DEFAULT_SETTINGS, Settings, SettingsState } from "../features/settings/settings-api";
import { DEMO_SETTINGS_KEY, forgetRequestedLanguage, requestedLanguage } from "./demo-language";
import { DEMO_SIGNATURES } from "./demo-signatures";

const DEMO_DEFAULTS: Settings = {
  ...DEFAULT_SETTINGS,
  mail: { ...DEFAULT_SETTINGS.mail, ...DEMO_SIGNATURES },
};

/**
 * Einstellungen im Demo-Modus, statt `settings.json` im `localStorage`.
 * Beim ersten Start gilt die Datei als neu, wie im Rust-Kern.
 */
export class DemoSettings {
  constructor(private readonly configured: boolean) {}

  state(): SettingsState {
    const stored = this.read();
    return {
      settings: withRequested(stored ?? DEMO_DEFAULTS),
      fresh: stored === null,
      problem: null,
      setup: {
        settingsPath: "~/.config/io.github.BitShiftDev.daylane/settings.json",
        configPath: "~/.config/io.github.BitShiftDev.daylane/config.json",
        clientId: this.configured ? "0b6f2c1e-1d2a-4c3b-9e8f-123456789abc" : null,
        tenant: this.configured ? "common" : null,
        people: true,
      },
    };
  }

  update(settings: Settings): Settings {
    const requested = requestedLanguage()?.language;
    if (requested && settings.general.language !== requested) {
      forgetRequestedLanguage();
    }
    // Was nur in der Adresse steht, gilt nicht über sie hinaus.
    const language = requestedLanguage()
      ? (this.read()?.general.language ?? null)
      : settings.general.language;
    const kept = { ...settings, general: { ...settings.general, language } };
    try {
      localStorage.setItem(DEMO_SETTINGS_KEY, JSON.stringify(kept));
    } catch {
      // Dann gilt die Wahl nur bis zum Neuladen.
    }
    return settings;
  }

  private read(): Settings | null {
    try {
      const text = localStorage.getItem(DEMO_SETTINGS_KEY);
      if (!text) {
        return null;
      }
      const parsed = JSON.parse(text) as Partial<Settings>;
      // Fehlende Abschnitte mit Vorgaben auffüllen, wie `#[serde(default)]`.
      return {
        general: { ...DEFAULT_SETTINGS.general, ...parsed.general },
        mail: { ...DEMO_DEFAULTS.mail, ...parsed.mail },
        calendar: { ...DEFAULT_SETTINGS.calendar, ...parsed.calendar },
        colors: { ...DEFAULT_SETTINGS.colors, ...parsed.colors },
        classic: { ...DEFAULT_SETTINGS.classic, ...parsed.classic },
        notifications: { ...DEFAULT_SETTINGS.notifications, ...parsed.notifications },
        background: { ...DEFAULT_SETTINGS.background, ...parsed.background },
      };
    } catch {
      return null;
    }
  }
}

/** Die Sprache aus der Adresse, als wäre sie in den Einstellungen gewählt. */
function withRequested(settings: Settings): Settings {
  const language = requestedLanguage()?.language ?? settings.general.language;
  return { ...settings, general: { ...settings.general, language } };
}
