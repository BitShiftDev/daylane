import { ApplicationRef } from "@angular/core";
import { TestBed } from "@angular/core/testing";

import {
  ACCOUNT,
  MockCommands,
  OTHER_ACCOUNT,
  settingsState,
  status,
} from "../../testing/mock-commands";
import type { Settings } from "./settings-api";
import { SettingsStore } from "./settings-store";
import { SignatureStore } from "./signature-store";

describe("SignatureStore", () => {
  let commands: MockCommands;

  beforeEach(() => {
    commands = new MockCommands().returns(
      "auth_status",
      status({ accounts: [ACCOUNT, OTHER_ACCOUNT] }),
    );
  });

  afterEach(() => commands.clear());

  async function create(mail: Partial<Settings["mail"]>): Promise<SignatureStore> {
    commands.returns("settings", settingsState({ mail }));
    await TestBed.inject(SettingsStore).load();
    const store = TestBed.inject(SignatureStore);
    await TestBed.inject(ApplicationRef).whenStable();
    return store;
  }

  it("hält eine Signatur je Konto", async () => {
    const store = await create({ signatures: { [ACCOUNT.id]: "<p>Arbeit</p>" } });
    store.set(OTHER_ACCOUNT.id, "<p>Privat</p>");

    expect(store.of(ACCOUNT.id)).toBe("<p>Arbeit</p>");
    expect(store.of(OTHER_ACCOUNT.id)).toBe("<p>Privat</p>");
  });

  it("gibt die bisherige Signatur dem ersten Konto", async () => {
    const store = await create({ signature: "<p>Bisher</p>" });

    expect(store.of(ACCOUNT.id)).toBe("<p>Bisher</p>");
    expect(store.of(OTHER_ACCOUNT.id)).toBe("");
    await vi.waitFor(() =>
      expect(commands.savedSettings()?.mail).toMatchObject({
        signature: "",
        signatures: { [ACCOUNT.id]: "<p>Bisher</p>" },
      }),
    );
  });

  it("holt eine gelöschte Signatur nicht zurück", async () => {
    const store = await create({ signature: "<p>Bisher</p>" });
    store.set(ACCOUNT.id, "");
    expect(store.of(ACCOUNT.id)).toBe("");
  });
});
