import { render, screen, within } from "@testing-library/angular";

import {
  ACCOUNT,
  FOLDERS,
  MockCommands,
  message,
  status,
} from "../../testing/mock-commands";
import { AccountHome } from "../account/account-home";

/** Die Mailansicht erscheint, sobald der Anmeldestatus ein Konto meldet. */
async function renderShell() {
  const result = await render(AccountHome);
  await screen.findByRole("navigation", { name: "Ordner" });
  await result.fixture.whenStable();
  return result;
}

describe("MailShell", () => {
  let commands: MockCommands;

  beforeEach(() => {
    commands = new MockCommands()
      .returns("auth_status", status({ account: ACCOUNT }))
      .returns("mail_folders", FOLDERS)
      .returns("folder_messages", [message()])
      .returns("sync_folder", 0)
      .returns("sync_mail", { foldersChanged: 5, messagesChanged: 3 });
  });

  afterEach(() => commands.clear());

  it("ruft beim Öffnen die Mails ab und zeigt Ordner und Posteingang", async () => {
    const { fixture } = await renderShell();

    expect(commands.count("sync_mail")).toBe(1);
    expect(screen.getByRole("heading", { name: "Posteingang" })).toBeTruthy();
    const nav = screen.getByRole("navigation", { name: "Ordner" });
    const current = within(nav).getByRole("button", { current: true });
    expect(current.textContent).toContain("Posteingang");
    expect(screen.getByRole("status").textContent).toContain("3 Änderungen an Mails");
    expect(await screen.findByText("Anna Berger")).toBeTruthy();
  });

  it("zeigt eine gewählte Mail im Lesebereich", async () => {
    const { fixture } = await renderShell();

    (await screen.findByText("Anna Berger")).closest("button")!.click();
    await fixture.whenStable();

    const reader = screen.getByRole("region", { name: "Lesebereich" });
    expect(within(reader).getByRole("heading").textContent).toBe(
      "Abstimmung Projektplan Q1",
    );
    expect(reader.textContent).toContain("anna.berger@example.org");
  });

  it("wechselt den Ordner per Klick", async () => {
    const { fixture } = await renderShell();

    screen.getByRole("button", { name: /Newsletter/ }).click();
    await fixture.whenStable();

    expect(screen.getByRole("heading", { name: "Newsletter" })).toBeTruthy();
    expect(commands.calls.at(-1)?.cmd).toBe("folder_messages");
    expect(commands.calls.some((c) => c.cmd === "sync_folder")).toBe(true);
  });

  it("klappt Unterordner ein", async () => {
    const { fixture } = await renderShell();
    expect(screen.getByRole("button", { name: /Projekte/ })).toBeTruthy();

    screen.getByRole("button", { name: "Zuklappen: Archiv" }).click();
    await fixture.whenStable();

    expect(screen.queryByRole("button", { name: /Projekte/ })).toBeNull();
    expect(
      screen.getByRole("button", { name: "Aufklappen: Archiv" }).getAttribute("aria-expanded"),
    ).toBe("false");
  });

  it("bietet bei abgelaufener Anmeldung eine neue an", async () => {
    commands.fails("sync_mail", { kind: "reauthRequired", message: "abgelaufen" });
    const { fixture } = await renderShell();

    expect(screen.getByRole("alert").textContent).toContain("Bitte melde dich erneut an");
    expect(screen.getByRole("button", { name: "Erneut anmelden" })).toBeTruthy();
  });
});
