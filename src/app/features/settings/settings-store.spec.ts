import { TestBed } from "@angular/core/testing";

import { MockCommands, settingsState } from "../../testing/mock-commands";
import { LEGACY_KEYS } from "./legacy-settings";
import { DEFAULT_SETTINGS, Settings } from "./settings-api";
import { SettingsStore } from "./settings-store";

describe("SettingsStore", () => {
  let commands: MockCommands;

  beforeEach(() => {
    localStorage.clear();
    commands = new MockCommands();
  });

  afterEach(() => {
    commands.clear();
    localStorage.clear();
    document.documentElement.style.colorScheme = "";
  });

  it("gilt mit Vorgaben, bis die Datei gelesen ist", async () => {
    commands.returns("settings", settingsState({ mail: { threaded: false } }));
    const store = TestBed.inject(SettingsStore);
    expect(store.settings()).toEqual(DEFAULT_SETTINGS);

    await store.load();

    expect(store.settings().mail.threaded).toBe(false);
    expect(store.setup()?.clientId).toBe("0b6f2c1e-1d2a-4c3b-9e8f-123456789abc");
    expect(commands.count("update_settings")).toBe(0);
  });

  it("übernimmt beim ersten Start die Werte aus dem localStorage einmalig", async () => {
    localStorage.setItem(LEGACY_KEYS.threaded, "false");
    localStorage.setItem(LEGACY_KEYS.area, "calendar");
    commands.returns("settings", settingsState({}, { fresh: true }));
    const store = TestBed.inject(SettingsStore);

    await store.load();

    expect(store.settings().mail.threaded).toBe(false);
    expect(commands.savedSettings()?.general.lastArea).toBe("calendar");
    expect(localStorage.getItem(LEGACY_KEYS.threaded)).toBeNull();
    expect(localStorage.getItem(LEGACY_KEYS.area)).toBeNull();
  });

  it("liest bei vorhandener Datei den localStorage nicht mehr", async () => {
    localStorage.setItem(LEGACY_KEYS.threaded, "false");
    const store = TestBed.inject(SettingsStore);
    await store.load();
    expect(store.settings().mail.threaded).toBe(true);
    expect(commands.count("update_settings")).toBe(0);
  });

  it("speichert Änderungen der Reihe nach und übernimmt die zurechtgerückten Werte", async () => {
    const answers: ((settings: Settings) => void)[] = [];
    commands.handles(
      "update_settings",
      (args) =>
        new Promise<Settings>((resolve) => {
          const sent = args["settings"] as Settings;
          answers.push(() => resolve({ ...sent, background: { ...sent.background, syncIntervalSecs: 60 } }));
        }),
    );
    const store = TestBed.inject(SettingsStore);

    store.update("background", { syncIntervalSecs: 5 });
    store.update("mail", { threaded: false });
    expect(store.settings().mail.threaded).toBe(false);
    await Promise.resolve();
    expect(commands.count("update_settings")).toBe(1);

    answers[0](DEFAULT_SETTINGS);
    await vi.waitFor(() => expect(commands.count("update_settings")).toBe(2));
    // Der ältere Stand überschreibt den neueren nicht.
    expect(store.settings().background.syncIntervalSecs).toBe(5);
    expect(store.settings().mail.threaded).toBe(false);

    answers[1](DEFAULT_SETTINGS);
    await vi.waitFor(() => expect(store.settings().background.syncIntervalSecs).toBe(60));
    expect(store.settings().mail.threaded).toBe(false);
  });

  it("speichert nichts, wenn sich nichts ändert", () => {
    const store = TestBed.inject(SettingsStore);
    store.update("calendar", { hiddenCalendars: [], firstDay: 1 });
    expect(commands.count("update_settings")).toBe(0);
  });

  it("meldet, wenn das Speichern fehlschlägt, und behält die Wahl", async () => {
    commands.fails("update_settings", { kind: "other", message: "Einstellungen nicht gespeichert: voll" });
    const store = TestBed.inject(SettingsStore);

    store.update("mail", { markReadOnOpen: false });

    await vi.waitFor(() => expect(store.error()?.message).toContain("voll"));
    expect(store.settings().mail.markReadOnOpen).toBe(false);
  });

  it("setzt das Farbschema nach dem Design", async () => {
    const store = TestBed.inject(SettingsStore);
    TestBed.tick();
    expect(document.documentElement.style.colorScheme).toBe("");

    store.update("general", { theme: "dark" });
    TestBed.tick();
    expect(document.documentElement.style.colorScheme).toBe("dark");
  });
});
