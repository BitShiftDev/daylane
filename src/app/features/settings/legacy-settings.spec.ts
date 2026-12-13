import { LEGACY_KEYS, clearLegacy, importLegacy } from "./legacy-settings";
import { DEFAULT_SETTINGS } from "./settings-api";

describe("importLegacy", () => {
  beforeEach(() => localStorage.clear());
  afterEach(() => localStorage.clear());

  it("übernimmt Bereich, Gruppierung, Ansicht und ausgeblendete Kalender", () => {
    localStorage.setItem(LEGACY_KEYS.area, "contacts");
    localStorage.setItem(LEGACY_KEYS.threaded, "false");
    localStorage.setItem(LEGACY_KEYS.calendarView, "dayGridMonth");
    localStorage.setItem(LEGACY_KEYS.hiddenCalendars, JSON.stringify(["cal-2", 7, "cal-3"]));

    const imported = importLegacy(DEFAULT_SETTINGS, localStorage);

    expect(imported.general.lastArea).toBe("contacts");
    expect(imported.general.startArea).toBe("last");
    expect(imported.mail.threaded).toBe(false);
    expect(imported.mail.markReadOnOpen).toBe(true);
    expect(imported.calendar.view).toBe("dayGridMonth");
    expect(imported.calendar.hiddenCalendars).toEqual(["cal-2", "cal-3"]);
  });

  it("lässt unbrauchbare und fehlende Werte bei den Vorgaben", () => {
    localStorage.setItem(LEGACY_KEYS.area, "settings");
    localStorage.setItem(LEGACY_KEYS.calendarView, "listYear");
    localStorage.setItem(LEGACY_KEYS.hiddenCalendars, "{kaputt");

    expect(importLegacy(DEFAULT_SETTINGS, localStorage)).toEqual(DEFAULT_SETTINGS);
    expect(importLegacy(DEFAULT_SETTINGS, null)).toBe(DEFAULT_SETTINGS);
  });

  it("räumt die alten Schlüssel weg", () => {
    localStorage.setItem(LEGACY_KEYS.area, "calendar");
    localStorage.setItem("anderes", "bleibt");
    clearLegacy(localStorage);
    expect(localStorage.getItem(LEGACY_KEYS.area)).toBeNull();
    expect(localStorage.getItem("anderes")).toBe("bleibt");
  });
});
