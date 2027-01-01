import { TestBed } from "@angular/core/testing";

import { ACCOUNT, MockCommands, OTHER_ACCOUNT, settingsState } from "../../testing/mock-commands";
import type { Settings } from "./settings-api";
import { SettingsStore } from "./settings-store";
import { SignatureStore, signatureName } from "./signature-store";

const WORK = { id: "s-1", name: "Arbeit", html: "<p>Arbeit</p>" };
const SHORT = { id: "s-2", name: "Kurz", html: "<p>Alex</p>" };

describe("SignatureStore", () => {
  let commands: MockCommands;

  beforeEach(() => (commands = new MockCommands()));

  afterEach(() => commands.clear());

  async function create(mail: Partial<Settings["mail"]> = {}): Promise<SignatureStore> {
    commands.returns("settings", settingsState({ mail }));
    await TestBed.inject(SettingsStore).load();
    return TestBed.inject(SignatureStore);
  }

  it("macht nur die allererste Signatur zur Vorgabe, und nur für das gezeigte Konto", async () => {
    const store = await create();
    const first = store.add(ACCOUNT.id);
    const second = store.add(OTHER_ACCOUNT.id);

    expect(store.list().map((s) => s.id)).toEqual([first.id, second.id]);
    expect(first).toMatchObject({ name: "Neue Signatur", html: "" });
    expect(store.defaultsOf(ACCOUNT.id)).toEqual({ newMail: first.id, replies: first.id });
    expect(store.defaultsOf(OTHER_ACCOUNT.id)).toEqual({ newMail: null, replies: null });
  });

  it("teilt eine Signatur zwischen Konten, je Zweck eine eigene Vorgabe", async () => {
    const store = await create({ signatureList: [WORK, SHORT] });
    store.setDefault(ACCOUNT.id, "newMail", WORK.id);
    store.setDefault(ACCOUNT.id, "replies", SHORT.id);
    store.setDefault(OTHER_ACCOUNT.id, "newMail", SHORT.id);

    expect(store.defaultFor(ACCOUNT.id, "newMail")).toEqual(WORK);
    expect(store.defaultFor(ACCOUNT.id, "replies")).toEqual(SHORT);
    expect(store.defaultFor(OTHER_ACCOUNT.id, "newMail")).toEqual(SHORT);
    expect(store.defaultFor(OTHER_ACCOUNT.id, "replies")).toBeNull();
    expect(store.accountsWith(SHORT.id)).toEqual([ACCOUNT.id, OTHER_ACCOUNT.id]);
  });

  it("stellt beim Löschen überall auf „Keine“ und legt danach nichts wieder an", async () => {
    const store = await create({
      signatureList: [WORK, SHORT],
      signatureDefaults: {
        [ACCOUNT.id]: { newMail: WORK.id, replies: SHORT.id },
        [OTHER_ACCOUNT.id]: { newMail: null, replies: WORK.id },
      },
    });
    store.remove(WORK.id);
    store.change(WORK.id, { html: "<p>Zu spät</p>" });

    expect(store.list()).toEqual([SHORT]);
    expect(store.defaultsOf(ACCOUNT.id)).toEqual({ newMail: null, replies: SHORT.id });
    expect(store.defaultsOf(OTHER_ACCOUNT.id)).toEqual({ newMail: null, replies: null });
  });

  it("zeigt ohne Namen einen Ersatz", () => {
    expect(signatureName({ ...WORK, name: "  " })).toBe("(Ohne Namen)");
  });
});
