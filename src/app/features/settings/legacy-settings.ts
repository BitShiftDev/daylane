import { CalendarView, Settings, WorkArea } from "./settings-api";

/**
 * Schlüssel, unter denen die Oberfläche bis Phase 4, Schritt 6 ihre Wahl im
 * `localStorage` gemerkt hat. Seitdem liegt alles in `settings.json`.
 */
export const LEGACY_KEYS = {
  area: "daylane.area",
  threaded: "daylane.mail.threaded",
  hiddenCalendars: "daylane.calendar.hidden",
  calendarView: "daylane.calendar.view",
} as const;

const AREAS: readonly WorkArea[] = ["mail", "calendar", "contacts"];
const VIEWS: readonly CalendarView[] = ["timeGridDay", "timeGridWeek", "dayGridMonth"];

/**
 * Übernimmt die alten Werte aus `storage` in `base`. Unbrauchbare Werte
 * bleiben unbeachtet; ohne Speicher (oder ohne Zugriff) bleibt `base`.
 */
export function importLegacy(base: Settings, storage: Storage | null): Settings {
  if (!storage) {
    return base;
  }
  const read = (key: string): string | null => {
    try {
      return storage.getItem(key);
    } catch {
      return null;
    }
  };

  const area = AREAS.find((a) => a === read(LEGACY_KEYS.area));
  const threaded = read(LEGACY_KEYS.threaded);
  const view = VIEWS.find((v) => v === read(LEGACY_KEYS.calendarView));
  const hidden = parseIds(read(LEGACY_KEYS.hiddenCalendars));

  return {
    ...base,
    general: { ...base.general, lastArea: area ?? base.general.lastArea },
    mail: {
      ...base.mail,
      threaded: threaded === null ? base.mail.threaded : threaded !== "false",
    },
    calendar: {
      ...base.calendar,
      view: view ?? base.calendar.view,
      hiddenCalendars: hidden ?? base.calendar.hiddenCalendars,
    },
  };
}

/** Entfernt die alten Schlüssel, damit nichts doppelt gepflegt aussieht. */
export function clearLegacy(storage: Storage | null): void {
  for (const key of Object.values(LEGACY_KEYS)) {
    try {
      storage?.removeItem(key);
    } catch {
      // Dann bleiben sie liegen; gelesen werden sie nicht mehr.
    }
  }
}

function parseIds(text: string | null): string[] | null {
  if (text === null) {
    return null;
  }
  try {
    const parsed: unknown = JSON.parse(text);
    return Array.isArray(parsed) ? parsed.filter((v): v is string => typeof v === "string") : null;
  } catch {
    return null;
  }
}

/** `localStorage`, sofern die Umgebung ihn hergibt. */
export function browserStorage(): Storage | null {
  try {
    return globalThis.localStorage ?? null;
  } catch {
    return null;
  }
}
