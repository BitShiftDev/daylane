import { TestBed } from "@angular/core/testing";

import { MockCommands, settingsState } from "../../testing/mock-commands";
import type { Settings } from "../settings/settings-api";
import { SettingsStore } from "../settings/settings-store";
import { WorkspaceStore } from "./workspace-store";

describe("WorkspaceStore", () => {
  let commands: MockCommands;

  beforeEach(() => (commands = new MockCommands()));
  afterEach(() => commands.clear());

  async function start(general: Partial<Settings["general"]>) {
    commands.returns("settings", settingsState({ general }));
    await TestBed.inject(SettingsStore).load();
    return TestBed.inject(WorkspaceStore);
  }

  it("öffnet den zuletzt genutzten Bereich", async () => {
    const store = await start({ lastArea: "calendar" });
    expect(store.area()).toBe("calendar");
  });

  it("öffnet den eingestellten Bereich statt des zuletzt genutzten", async () => {
    const store = await start({ startArea: "contacts", lastArea: "calendar" });
    expect(store.area()).toBe("contacts");
  });

  it("merkt sich Bereiche, aber nicht die Einstellungen", async () => {
    const store = await start({ lastArea: "mail" });

    store.select("settings");
    expect(store.area()).toBe("settings");
    expect(commands.count("update_settings")).toBe(0);

    store.select("contacts");
    await vi.waitFor(() => expect(commands.savedSettings()?.general.lastArea).toBe("contacts"));
  });
});
