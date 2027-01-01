import { ApplicationRef } from "@angular/core";
import { TestBed } from "@angular/core/testing";

import {
  ACCOUNT,
  MockCommands,
  OTHER_ACCOUNT,
  settingsState,
  status,
} from "../../testing/mock-commands";
import type { SignedInAccount } from "../account/account-api";
import type { Settings } from "./settings-api";
import { SettingsStore } from "./settings-store";
import { SignatureStore } from "./signature-store";

const GONE = "user-9";

describe("Umzug der Signaturen aus 0.5.0", () => {
  let commands: MockCommands;

  beforeEach(() => (commands = new MockCommands()));

  afterEach(() => commands.clear());

  /** Startet mit diesen Einstellungen, wie sie in der Datei stehen. */
  async function start(
    mail: Partial<Settings["mail"]>,
    accounts: SignedInAccount[] = [ACCOUNT, OTHER_ACCOUNT],
  ): Promise<SignatureStore> {
    TestBed.resetTestingModule();
    commands
      .returns("auth_status", status({ accounts }))
      .returns("settings", settingsState({ general: { theme: "dark" }, mail }));
    await TestBed.inject(SettingsStore).load();
    const store = TestBed.inject(SignatureStore);
    await TestBed.inject(ApplicationRef).whenStable();
    await TestBed.inject(SettingsStore).saved();
    return store;
  }

  const shown = (store: SignatureStore) => store.list().map(({ name, html }) => [name, html]);
  const texts = (store: SignatureStore, accountId: string) => [
    store.defaultFor(accountId, "newMail")?.html ?? "",
    store.defaultFor(accountId, "replies")?.html ?? "",
  ];
  /** Was danach in der Datei steht. */
  const saved = () => JSON.parse(JSON.stringify(commands.savedSettings())) as Settings;

  it("gibt die einzelne alte Signatur dem ersten Konto, für neue Mails und Antworten", async () => {
    const store = await start({ signature: "<p>Alex</p>" });
    expect(shown(store)).toEqual([["Signatur", "<p>Alex</p>"]]);
    expect(texts(store, ACCOUNT.id)).toEqual(["<p>Alex</p>", "<p>Alex</p>"]);
    expect(texts(store, OTHER_ACCOUNT.id)).toEqual(["", ""]);
  });

  it("benennt mehrere nach ihren Konten und lässt gleiche Texte getrennt", async () => {
    const store = await start({
      signatures: { [OTHER_ACCOUNT.id]: "<p>Alex</p>", [ACCOUNT.id]: "<p>Alex</p>" },
    });
    expect(shown(store)).toEqual([
      [ACCOUNT.email, "<p>Alex</p>"],
      [OTHER_ACCOUNT.email, "<p>Alex</p>"],
    ]);
    const [first] = store.list();
    store.change(first.id, { html: "<p>Alex, Arbeit</p>" });
    expect(texts(store, ACCOUNT.id)).toEqual(["<p>Alex, Arbeit</p>", "<p>Alex, Arbeit</p>"]);
    expect(texts(store, OTHER_ACCOUNT.id)).toEqual(["<p>Alex</p>", "<p>Alex</p>"]);
  });

  it("zieht die eigene Signatur des ersten Kontos der alten einzelnen vor", async () => {
    const store = await start({
      signature: "<p>Früher</p>",
      signatures: { [ACCOUNT.id]: "<p>Alex</p>" },
    });
    expect(shown(store)).toEqual([["Signatur", "<p>Alex</p>"]]);
  });

  it("lässt Antworten ohne, wenn die Signatur dort abgeschaltet war", async () => {
    const store = await start({
      signatures: { [ACCOUNT.id]: "<p>Alex</p>", [OTHER_ACCOUNT.id]: "<p>Privat</p>" },
      signatureOnReplies: false,
    });
    expect(texts(store, ACCOUNT.id)).toEqual(["<p>Alex</p>", ""]);
    expect(texts(store, OTHER_ACCOUNT.id)).toEqual(["<p>Privat</p>", ""]);
  });

  it("zählt die Signaturen abgemeldeter Konten durch; nach der Anmeldung passen sie wieder", async () => {
    const store = await start(
      { signatures: { [GONE]: "<p>Verein</p>", [ACCOUNT.id]: "<p>Alex</p>" } },
      [ACCOUNT],
    );
    expect(shown(store)).toEqual([
      [ACCOUNT.email, "<p>Alex</p>"],
      ["Signatur 2", "<p>Verein</p>"],
    ]);
    expect(texts(store, GONE)).toEqual(["<p>Verein</p>", "<p>Verein</p>"]);
  });

  it("geschieht in einem Schritt und nur einmal; alles übrige bleibt", async () => {
    const before = await start({
      threaded: false,
      signature: "<p>Früher</p>",
      signatures: { [OTHER_ACCOUNT.id]: "<p>Privat</p>" },
      signatureOnReplies: false,
    });
    expect(commands.count("update_settings")).toBe(1);
    const file = saved();
    expect(file.general.theme).toBe("dark");
    expect(file.mail).toEqual({
      ...settingsState().settings.mail,
      threaded: false,
      signatureList: before.list(),
      signatureDefaults: {
        [ACCOUNT.id]: { newMail: before.list()[0].id, replies: null },
        [OTHER_ACCOUNT.id]: { newMail: before.list()[1].id, replies: null },
      },
    });

    const again = await start(file.mail);
    expect(commands.count("update_settings")).toBe(1);
    expect(again.list()).toEqual(before.list());
  });

  it("verliert und verdoppelt nichts, wenn das Speichern scheitert", async () => {
    const old = { signatures: { [ACCOUNT.id]: "<p>Alex</p>" } };
    commands.fails("update_settings", { kind: "other", message: "Der Datenträger ist voll." });
    const store = await start(old);
    expect(shown(store)).toEqual([["Signatur", "<p>Alex</p>"]]);

    // In der Datei steht noch der alte Stand.
    commands.handles("update_settings", (args) => args["settings"]);
    expect(shown(await start(old))).toEqual([["Signatur", "<p>Alex</p>"]]);
    expect(saved().mail.signatureList).toHaveLength(1);
  });

  it("wartet, solange kein Konto bekannt ist", async () => {
    const store = await start({ signature: "<p>Alex</p>" }, []);
    expect(store.list()).toEqual([]);
    expect(commands.count("update_settings")).toBe(0);
  });
});
