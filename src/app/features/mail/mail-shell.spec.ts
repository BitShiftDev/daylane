import { render, screen, within } from "@testing-library/angular";

import {
  ACCOUNT,
  FOLDERS,
  MockCommands,
  detail,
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
      .returns("sync_mail", { foldersChanged: 5, messagesChanged: 3 })
      .returns("message_detail", detail());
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
    expect(reader.textContent).toContain("An: Alex Neumann");
    expect(commands.calls.find((c) => c.cmd === "message_detail")?.args).toEqual({
      messageId: "msg-1",
    });
    const frame = within(reader).getByTitle("Mailtext");
    expect(frame.getAttribute("srcdoc")).toContain("Hallo zusammen,");
  });

  it("zeigt offline ohne gespeicherten Text die Vorschau und einen neuen Versuch", async () => {
    commands.fails("message_detail", { kind: "network", message: "offline" });
    const { fixture } = await renderShell();

    (await screen.findByText("Anna Berger")).closest("button")!.click();
    await fixture.whenStable();

    const reader = screen.getByRole("region", { name: "Lesebereich" });
    expect(within(reader).getByRole("alert").textContent).toContain("offline");
    expect(reader.textContent).toContain("Hallo zusammen, anbei der Entwurf.");

    commands.returns("message_detail", detail());
    within(reader).getByRole("button", { name: "Erneut versuchen" }).click();
    await fixture.whenStable();

    expect(within(reader).getByTitle("Mailtext")).toBeTruthy();
    expect(commands.count("message_detail")).toBe(2);
  });

  it("öffnet angeklickte Links im Systembrowser", async () => {
    commands.returns("open_link", null);
    const { fixture } = await renderShell();
    (await screen.findByText("Anna Berger")).closest("button")!.click();
    await fixture.whenStable();

    const frame = screen.getByTitle("Mailtext") as HTMLIFrameElement;
    frame.contentDocument!.body.innerHTML = '<a href="https://example.org/plan">Entwurf</a>';
    frame.dispatchEvent(new Event("load"));
    frame.contentDocument!.querySelector("a")!.click();
    await fixture.whenStable();

    expect(commands.calls.find((c) => c.cmd === "open_link")?.args).toEqual({
      url: "https://example.org/plan",
    });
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
