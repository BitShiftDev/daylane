import { ApplicationRef } from "@angular/core";
import { TestBed } from "@angular/core/testing";

import {
  ACCOUNT,
  MockCommands,
  message,
  status,
} from "../../testing/mock-commands";
import { toCommandError } from "./account-api";
import { SessionStore } from "./session-store";

describe("SessionStore", () => {
  let commands: MockCommands;

  beforeEach(() => {
    commands = new MockCommands();
  });

  afterEach(() => commands.clear());

  async function createStore(): Promise<SessionStore> {
    const store = TestBed.inject(SessionStore);
    await settle();
    return store;
  }

  /** Wartet, bis alle Resources geladen haben. */
  function settle(): Promise<void> {
    return TestBed.inject(ApplicationRef).whenStable();
  }

  it("lädt den Status und keinen Posteingang, solange niemand angemeldet ist", async () => {
    commands.returns("auth_status", status());

    const store = await createStore();

    expect(store.account()).toBeNull();
    expect(commands.count("inbox_messages")).toBe(0);
  });

  it("lädt den Posteingang aus der Datenbank, wenn ein Konto angemeldet ist", async () => {
    commands
      .returns("auth_status", status({ account: ACCOUNT }))
      .returns("inbox_messages", [message()]);

    const store = await createStore();

    expect(store.account()).toEqual(ACCOUNT);
    expect(store.inbox.value()).toEqual([message()]);
    expect(commands.calls.find((c) => c.cmd === "inbox_messages")?.args).toEqual({
      limit: 50,
    });
  });

  it("meldet an, lädt danach Status und Posteingang neu", async () => {
    commands.returns("auth_status", status());
    const store = await createStore();
    const signIn = commands.waits("sign_in");

    const done = store.signIn();
    expect(store.busy()).toBe("signingIn");

    commands
      .returns("auth_status", status({ account: ACCOUNT }))
      .returns("inbox_messages", []);
    signIn.resolve(ACCOUNT);
    await done;
    await settle();

    expect(store.busy()).toBe("idle");
    expect(store.account()).toEqual(ACCOUNT);
    expect(commands.count("inbox_messages")).toBe(1);
    expect(store.error()).toBeNull();
  });

  it("behandelt Abbrechen nicht als Fehler", async () => {
    commands
      .returns("auth_status", status())
      .fails("sign_in", { kind: "cancelled", message: "Anmeldung abgebrochen" });
    const store = await createStore();

    await store.signIn();

    expect(store.error()).toBeNull();
    expect(store.busy()).toBe("idle");
  });

  it("zeigt eine abgelehnte Anmeldung als Fehler", async () => {
    commands
      .returns("auth_status", status())
      .fails("sign_in", { kind: "denied", message: "Anmeldung abgelehnt" });
    const store = await createStore();

    await store.signIn();

    expect(store.error()).toEqual({ kind: "denied", message: "Anmeldung abgelehnt" });
    expect(store.busy()).toBe("idle");
  });

  it("ruft den Posteingang ab und lädt die Liste neu", async () => {
    commands
      .returns("auth_status", status({ account: ACCOUNT }))
      .returns("inbox_messages", [])
      .returns("sync_inbox", { foldersChanged: 5, messagesChanged: 3 });
    const store = await createStore();
    commands.returns("inbox_messages", [message()]);

    await store.syncInbox();
    await settle();

    expect(store.lastSync()).toEqual({ foldersChanged: 5, messagesChanged: 3 });
    expect(store.inbox.value()).toEqual([message()]);
  });

  it("meldet, wenn eine neue Anmeldung nötig ist", async () => {
    commands
      .returns("auth_status", status({ account: ACCOUNT }))
      .returns("inbox_messages", [])
      .fails("sync_inbox", { kind: "reauthRequired", message: "abgelaufen" });
    const store = await createStore();

    await store.syncInbox();

    expect(store.error()?.kind).toBe("reauthRequired");
    expect(store.lastSync()).toBeNull();
  });

  it("setzt beim Abmelden den Abrufstand zurück", async () => {
    commands
      .returns("auth_status", status({ account: ACCOUNT }))
      .returns("inbox_messages", [])
      .returns("sync_inbox", { foldersChanged: 1, messagesChanged: 1 })
      .returns("sign_out", null);
    const store = await createStore();
    await store.syncInbox();

    commands.returns("auth_status", status());
    await store.signOut();
    await settle();

    expect(store.account()).toBeNull();
    expect(store.lastSync()).toBeNull();
  });
});

describe("toCommandError", () => {
  it("übernimmt Fehler aus Rust unverändert", () => {
    expect(toCommandError({ kind: "network", message: "offline" })).toEqual({
      kind: "network",
      message: "offline",
    });
  });

  it("macht aus anderen Ablehnungen einen allgemeinen Fehler", () => {
    expect(toCommandError("command sign_in not allowed")).toEqual({
      kind: "other",
      message: "command sign_in not allowed",
    });
  });
});
