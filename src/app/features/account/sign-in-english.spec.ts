import { render, screen } from "@testing-library/angular";

import { inEnglish } from "../../testing/language";
import { MockCommands, status } from "../../testing/mock-commands";
import { AccountHome } from "./account-home";

/** Deutsche Buchstaben und Wörter, die in keinem englischen Satz vorkommen. */
const GERMAN = /[äöüßÄÖÜ„]|\b(und|der|das|nicht|ist|mit|dein\w*|Anmeld\w*|Konto|Abbrechen)\b/;

describe("Anmeldung auf Englisch", () => {
  inEnglish();

  let commands: MockCommands;

  beforeEach(() => {
    commands = new MockCommands().returns("auth_status", status());
  });

  afterEach(() => commands.clear());

  const page = () => document.body.textContent!;

  it("lädt zur Anmeldung ein", async () => {
    await render(AccountHome);
    expect(await screen.findByRole("heading", { name: "Sign in" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Sign in with Microsoft" })).toBeTruthy();
    expect(screen.getByLabelText("Client ID")).toBeTruthy();
    expect(page()).not.toMatch(GERMAN);
  });

  it("wartet auf den Browser", async () => {
    commands.waits("sign_in");
    await render(AccountHome);
    (await screen.findByRole("button", { name: "Sign in with Microsoft" })).click();
    expect(await screen.findByText("Waiting for Microsoft…")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Cancel" })).toBeTruthy();
    expect(page()).not.toMatch(GERMAN);
  });

  it("erklärt, was die IT tun muss", async () => {
    commands.fails("sign_in", { kind: "adminConsentRequired", message: "AADSTS90094" });
    await render(AccountHome);
    (await screen.findByRole("button", { name: "Sign in with Microsoft" })).click();
    expect(
      await screen.findByRole("heading", { name: "Your organisation has to approve Daylane first" }),
    ).toBeTruthy();
    expect(screen.getByRole("button", { name: "Dismiss message" })).toBeTruthy();
    expect(page()).not.toMatch(GERMAN);
  });

  it("nennt einen festgelegten Tenant im Satz", async () => {
    commands.returns("auth_status", status({ fixedTenant: "contoso.example" }));
    await render(AccountHome);
    await screen.findByRole("heading", { name: "Sign in" });
    expect(page()).toContain("This installation only allows accounts from contoso.example.");
  });

  it("erklärt die Einrichtung ohne Client-ID", async () => {
    commands.returns("auth_status", status({ configured: false, problem: "No client ID set up" }));
    await render(AccountHome);
    expect(await screen.findByRole("heading", { name: "Client ID missing" })).toBeTruthy();
    expect(page()).toContain("DAYLANE_CLIENT_ID and DAYLANE_TENANT.");
    expect(page()).toContain("Reason: No client ID set up");
    expect(page()).not.toMatch(GERMAN);
  });
});
