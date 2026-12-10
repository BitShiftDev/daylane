import { render, screen } from "@testing-library/angular";

import {
  ACCOUNT,
  MockCommands,
  message,
  status,
} from "../../testing/mock-commands";
import { AccountHome } from "./account-home";

describe("AccountHome", () => {
  let commands: MockCommands;

  beforeEach(() => {
    commands = new MockCommands();
  });

  afterEach(() => commands.clear());

  it("erklärt ohne Client-ID, wo sie einzutragen ist", async () => {
    commands.returns(
      "auth_status",
      status({ configured: false, problem: "Keine Client-ID eingerichtet" }),
    );

    await render(AccountHome);

    expect(await screen.findByRole("heading", { name: "Client-ID fehlt" })).toBeTruthy();
    expect(screen.getByText(/io\.github\.BitShiftDev\.daylane\/config\.json/)).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Mit Microsoft anmelden" })).toBeNull();
  });

  it("meldet nach Klick an und zeigt dann den Posteingang", async () => {
    commands.returns("auth_status", status()).returns("sign_in", ACCOUNT);
    const { fixture } = await render(AccountHome);

    const button = await screen.findByRole("button", { name: "Mit Microsoft anmelden" });
    commands
      .returns("auth_status", status({ account: ACCOUNT }))
      .returns("inbox_messages", [message()]);
    button.click();
    await fixture.whenStable();

    expect(await screen.findByRole("heading", { name: "Posteingang" })).toBeTruthy();
    expect(screen.getByText("Abstimmung Projektplan Q1")).toBeTruthy();
    expect(screen.getByText("alex.neumann@example.org")).toBeTruthy();
    expect(commands.count("sign_in")).toBe(1);
  });

  it("sperrt die Anmeldung, wenn der Schlüsselbund fehlt", async () => {
    commands.returns(
      "auth_status",
      status({ problem: "Schlüsselbund nicht verfügbar: kein Secret Service" }),
    );

    await render(AccountHome);

    const button = await screen.findByRole("button", { name: "Mit Microsoft anmelden" });
    expect((button as HTMLButtonElement).disabled).toBe(true);
    expect(screen.getByText(/kein Secret Service/)).toBeTruthy();
  });

  it("bietet bei abgelaufener Anmeldung eine neue an", async () => {
    commands
      .returns("auth_status", status({ account: ACCOUNT }))
      .returns("inbox_messages", [])
      .fails("sync_inbox", { kind: "reauthRequired", message: "abgelaufen" });
    const { fixture } = await render(AccountHome);

    (await screen.findByRole("button", { name: "Abrufen" })).click();
    await fixture.whenStable();

    expect(screen.getByRole("alert").textContent).toContain("Bitte melde dich erneut an");
    expect(screen.getByRole("button", { name: "Erneut anmelden" })).toBeTruthy();
  });
});
