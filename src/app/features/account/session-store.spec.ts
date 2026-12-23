import { ApplicationRef } from "@angular/core";
import { TestBed } from "@angular/core/testing";

import { toCommandError } from "../../shared/command-error";
import { ACCOUNT, MockCommands, status } from "../../testing/mock-commands";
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

  it("lädt den Status", async () => {
    commands.returns("auth_status", status({ accounts: [ACCOUNT] }));

    const store = await createStore();

    expect(store.account()).toEqual(ACCOUNT);
  });

  it("meldet an und lädt danach den Status neu", async () => {
    commands.returns("auth_status", status());
    const store = await createStore();
    const signIn = commands.waits("sign_in");

    const done = store.signIn();
    expect(store.busy()).toBe("signingIn");

    commands.returns("auth_status", status({ accounts: [ACCOUNT] }));
    signIn.resolve(ACCOUNT);
    await done;
    await settle();

    expect(store.busy()).toBe("idle");
    expect(store.account()).toEqual(ACCOUNT);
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

  it("meldet ab und lädt den Status neu", async () => {
    commands.returns("auth_status", status({ accounts: [ACCOUNT] })).returns("sign_out", null);
    const store = await createStore();

    commands.returns("auth_status", status());
    await store.signOut(ACCOUNT.id);
    await settle();

    expect(store.account()).toBeNull();
    expect(commands.count("sign_out")).toBe(1);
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
