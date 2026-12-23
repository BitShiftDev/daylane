import { render, screen } from "@testing-library/angular";

import {
  ACCOUNT,
  FOLDERS,
  MockCommands,
  conversation,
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

  it("sagt, wo die alte Datenbank liegt, wenn sie sich nicht öffnen ließ", async () => {
    commands.returns("auth_status", status({ setAside: "/home/test/daylane-alt-20261223.sqlite" }));

    await render(AccountHome);

    expect(
      await screen.findByRole("region", { name: "Daylane beginnt mit leeren Daten" }),
    ).toBeTruthy();
    expect(screen.getByText("/home/test/daylane-alt-20261223.sqlite")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Mit Microsoft anmelden" })).toBeTruthy();
  });

  it("meldet nach Klick an und zeigt dann „Angekommen“", async () => {
    commands.returns("auth_status", status()).returns("sign_in", ACCOUNT);
    const { fixture } = await render(AccountHome);

    const button = await screen.findByRole("button", { name: "Mit Microsoft anmelden" });
    commands
      .returns("auth_status", status({ accounts: [ACCOUNT] }))
      .returns("mail_folders", FOLDERS)
      .returns("folder_conversations", [conversation()])
      .returns("sync_mail", { foldersChanged: 0, messagesChanged: 0 })
      .returns("arrived_state", { since: "2000-01-01T00:00:00Z", doneFolderId: null, senders: [] });
    button.click();
    await fixture.whenStable();

    expect(await screen.findByRole("heading", { name: "Angekommen" })).toBeTruthy();
    expect(screen.getByText("Abstimmung Projektplan Q1")).toBeTruthy();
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
});
