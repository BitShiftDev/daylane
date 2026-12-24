import { DOCUMENT } from "@angular/core";
import { TestBed } from "@angular/core/testing";

import { MockCommands } from "../../testing/mock-commands";
import { LanguageSwitch } from "./language-switch";
import { SettingsStore } from "./settings-store";

describe("LanguageSwitch", () => {
  let commands: MockCommands;
  const reload = vi.fn();

  beforeEach(() => {
    commands = new MockCommands();
    reload.mockReset();
    // jsdom lädt nicht neu und lässt `location` nicht ersetzen.
    TestBed.overrideProvider(DOCUMENT, { useValue: { location: { reload } } });
  });

  afterEach(() => commands.clear());

  it("speichert die Wahl und lädt erst danach neu", async () => {
    const saving = commands.waits("update_settings");
    const switching = TestBed.inject(LanguageSwitch).switchTo("en");
    await vi.waitFor(() => expect(commands.savedSettings()?.general.language).toBe("en"));
    expect(reload).not.toHaveBeenCalled();

    saving.resolve(commands.savedSettings());
    await switching;
    expect(reload).toHaveBeenCalledOnce();
  });

  it("lädt nicht neu, wenn sich die Wahl nicht speichern lässt", async () => {
    commands.fails("update_settings", { kind: "other", message: "Platte voll" });
    await TestBed.inject(LanguageSwitch).switchTo("en");
    expect(reload).not.toHaveBeenCalled();
    expect(TestBed.inject(SettingsStore).error()?.message).toBe("Platte voll");
  });
});
