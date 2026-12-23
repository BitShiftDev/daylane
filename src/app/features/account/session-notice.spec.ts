import { TestBed } from "@angular/core/testing";
import { render, screen } from "@testing-library/angular";

import { ACCOUNT, MockCommands, OTHER_ACCOUNT, status } from "../../testing/mock-commands";
import { SettingsStore } from "../settings/settings-store";
import type { SignInRequest } from "./account-api";
import { SessionNotice } from "./session-notice";
import { SessionStore } from "./session-store";

const LINK = "https://login.microsoftonline.com";
const CLIENT_ID = "7c9e6679-7425-40de-944b-e07fc1f90ae7";

describe("SessionNotice", () => {
  let commands: MockCommands;

  beforeEach(() => {
    commands = new MockCommands().returns(
      "auth_status",
      status({ accounts: [ACCOUNT, OTHER_ACCOUNT] }),
    );
  });

  afterEach(() => commands.clear());

  async function signIn(kind: string, request: SignInRequest = {}) {
    commands.fails("sign_in", { kind, message: "Grund" } as never);
    const { fixture } = await render(SessionNotice);
    await TestBed.inject(SettingsStore).load();
    await fixture.whenStable();
    await TestBed.inject(SessionStore).signIn(request);
    await fixture.whenStable();
    return fixture;
  }

  const signIns = () => commands.calls.filter((c) => c.cmd === "sign_in").map((c) => c.args);

  it("erklärt, was die IT tun muss, samt Link für sie", async () => {
    await signIn("adminConsentRequired");
    expect(
      screen.getByRole("heading", { name: "Deine Organisation muss Daylane erst freigeben" }),
    ).toBeTruthy();
    expect(
      screen.getByText(
        `${LINK}/organizations/adminconsent?client_id=0b6f2c1e-1d2a-4c3b-9e8f-123456789abc`,
      ),
    ).toBeTruthy();
  });

  it("nennt im Link die eigene App-Registrierung, um die es ging", async () => {
    const registration = { clientId: CLIENT_ID, tenant: "firma.example" };
    const fixture = await signIn("adminConsentRequired", { registration });
    expect(
      screen.getByText(`${LINK}/firma.example/adminconsent?client_id=${CLIENT_ID}`),
    ).toBeTruthy();

    screen.getByRole("button", { name: "Noch einmal anmelden" }).click();
    await fixture.whenStable();
    expect(signIns().at(-1)).toMatchObject({ registration });
  });

  it("fragt nach, wenn sich statt des erwarteten ein anderes Konto anmeldet", async () => {
    const fixture = await signIn("otherAccount", { accountId: OTHER_ACCOUNT.id });
    expect(screen.getByRole("alert").textContent).toContain("Geändert hat sich nichts");

    screen.getByRole("button", { name: "Noch einmal" }).click();
    await fixture.whenStable();
    expect(signIns().at(-1)).toMatchObject({ accountId: OTHER_ACCOUNT.id });

    screen.getByRole("button", { name: "Als weiteres Konto hinzufügen" }).click();
    await fixture.whenStable();
    expect(signIns().at(-1)!["accountId"]).toBeNull();
  });

  it("zeigt beim Warten, wie es weitergeht, und lässt abbrechen", async () => {
    commands.returns("cancel_sign_in", null);
    commands.waits("sign_in");
    const { fixture } = await render(SessionNotice);
    await fixture.whenStable();
    void TestBed.inject(SessionStore).signIn();
    (await screen.findByRole("button", { name: "Abbrechen" })).click();
    await vi.waitFor(() => expect(commands.count("cancel_sign_in")).toBe(1));
  });
});
