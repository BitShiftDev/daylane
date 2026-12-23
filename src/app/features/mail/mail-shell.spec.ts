import { Component, inject } from "@angular/core";
import { render, screen, within } from "@testing-library/angular";

import {
  ACCOUNT,
  FOLDERS,
  MockCommands,
  conversation,
  detail,
  message,
  status,
} from "../../testing/mock-commands";
import { SessionStore } from "../account/session-store";
import { MailShell } from "./mail-shell";

/** Wie in der App: Die Mailansicht erscheint, sobald der Anmeldestatus ein Konto meldet. */
@Component({
  imports: [MailShell],
  template: `
    @if (session.account()) {
      <app-mail-shell />
    }
  `,
})
class Host {
  protected readonly session = inject(SessionStore);
}

async function renderShell() {
  const result = await render(Host);
  await screen.findByRole("navigation", { name: "Ordner" });
  await result.fixture.whenStable();
  return result;
}

describe("MailShell", () => {
  let commands: MockCommands;

  beforeEach(() => {
    localStorage.clear();
    commands = new MockCommands()
      .returns("auth_status", status({ accounts: [ACCOUNT] }))
      .returns("mail_folders", FOLDERS)
      .returns("folder_conversations", [conversation()])
      .returns("folder_messages", [message()])
      .returns("sync_folder", 0)
      .returns("sync_mail", { foldersChanged: 5, messagesChanged: 3 })
      .returns("message_detail", detail())
      .returns("outbox_items", [])
      .returns("pending_changes", [])
      .returns("apply_mail_action", 1);
  });

  afterEach(() => commands.clear());

  it("ruft beim Öffnen die Mails ab und zeigt Ordner und Posteingang", async () => {
    const { fixture } = await renderShell();

    expect(commands.count("sync_mail")).toBe(1);
    expect(screen.getByRole("heading", { name: "Posteingang" })).toBeTruthy();
    const nav = screen.getByRole("navigation", { name: "Ordner" });
    const current = within(nav).getByRole("button", { current: true });
    expect(current.textContent).toContain("Posteingang");
    const list = screen.getByRole("region", { name: "Posteingang" });
    expect(within(list).getByRole("status").textContent).toContain("3 Änderungen an Mails");
    expect(await screen.findByText("Anna Berger")).toBeTruthy();
  });

  it("zeigt eine gewählte Mail im Lesebereich", async () => {
    const { fixture } = await renderShell();

    (await screen.findByText("Anna Berger")).closest<HTMLElement>('[role="option"]')!.click();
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

    (await screen.findByText("Anna Berger")).closest<HTMLElement>('[role="option"]')!.click();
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
    (await screen.findByText("Anna Berger")).closest<HTMLElement>('[role="option"]')!.click();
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

    screen.getByRole("button", { name: /^Newsletter/ }).click();
    await fixture.whenStable();

    expect(screen.getByRole("heading", { name: "Newsletter" })).toBeTruthy();
    expect(commands.calls.at(-1)?.cmd).toBe("folder_conversations");
    expect(commands.calls.some((c) => c.cmd === "sync_folder")).toBe(true);
  });

  it("klappt Unterordner ein", async () => {
    const { fixture } = await renderShell();
    expect(screen.getByRole("button", { name: /^Projekte/ })).toBeTruthy();

    screen.getByRole("button", { name: "Zuklappen: Archiv" }).click();
    await fixture.whenStable();

    expect(screen.queryByRole("button", { name: /^Projekte/ })).toBeNull();
    expect(
      screen.getByRole("button", { name: "Aufklappen: Archiv" }).getAttribute("aria-expanded"),
    ).toBe("false");
  });

  describe("Konversationen", () => {
    const thread = [
      message({
        id: "frage",
        subject: "Abstimmung Projektplan Q1",
        isRead: true,
        receivedAt: "2026-12-07T08:00:00Z",
        preview: "Wann passt es euch?",
      }),
      message({
        id: "antwort",
        folderId: "sent-id",
        subject: "AW: Abstimmung Projektplan Q1",
        fromName: "Alex Neumann",
        fromAddress: "alex.neumann@example.org",
        isRead: true,
        receivedAt: "2026-12-07T09:00:00Z",
        preview: "Dienstag geht.",
      }),
      message({ subject: "AW: AW: Abstimmung Projektplan Q1" }),
    ];

    beforeEach(() => {
      commands
        .returns("folder_conversations", [
          conversation(thread[2], { messageCount: 3, unreadCount: 1 }),
        ])
        .returns("conversation_messages", thread);
    });

    async function openThread() {
      const result = await renderShell();
      (await screen.findByText("Anna Berger")).closest<HTMLElement>('[role="option"]')!.click();
      await result.fixture.whenStable();
      return {
        ...result,
        reader: screen.getByRole("region", { name: "Lesebereich" }),
      };
    }

    it("zeigt den Verlauf mit der neuesten Mail aufgeklappt", async () => {
      const { reader } = await openThread();

      expect(within(reader).getByRole("heading").textContent).toBe(
        "Abstimmung Projektplan Q1",
      );
      expect(reader.textContent).toContain("3 Mails in dieser Konversation");
      expect(within(reader).getAllByRole("listitem")).toHaveLength(3);
      expect(within(reader).getAllByTitle("Mailtext")).toHaveLength(1);
      expect(commands.calls.filter((c) => c.cmd === "message_detail").map((c) => c.args)).toEqual([
        { messageId: "msg-1" },
      ]);
      expect(reader.textContent).toContain("Dienstag geht.");
    });

    it("nennt den Ordner von Mails aus anderen Ordnern", async () => {
      const { reader } = await openThread();

      const reply = within(reader).getAllByRole("listitem")[1];
      expect(reply.querySelector(".folder")?.textContent).toBe("Gesendete Elemente");
      expect(within(reader).getAllByRole("listitem")[2].querySelector(".folder")).toBeNull();
    });

    it("klappt ältere Mails per Klick auf und wieder zu", async () => {
      const { reader, fixture } = await openThread();
      const first = within(reader).getAllByRole("listitem")[0];
      const head = within(first).getByRole("button", { expanded: false });

      head.click();
      await fixture.whenStable();

      expect(head.getAttribute("aria-expanded")).toBe("true");
      expect(within(reader).getAllByTitle("Mailtext")).toHaveLength(2);
      expect(commands.calls).toContainEqual({
        cmd: "message_detail",
        accountId: "user-1",
        args: { messageId: "frage" },
      });

      head.click();
      await fixture.whenStable();

      expect(within(reader).getAllByTitle("Mailtext")).toHaveLength(1);
    });

    it("lässt sich auf einzelne Mails umschalten", async () => {
      const { fixture } = await renderShell();
      const toggle = screen.getByRole("button", { name: "Nach Konversation gruppieren" });
      expect(toggle.getAttribute("aria-pressed")).toBe("true");

      toggle.click();
      await fixture.whenStable();

      expect(toggle.getAttribute("aria-pressed")).toBe("false");
      expect(commands.calls.at(-1)?.cmd).toBe("folder_messages");
    });
  });

  it("meldet eine verschwundene Mail im Lesebereich", async () => {
    commands
      .returns("folder_conversations", [conversation(message(), { messageCount: 2 })])
      .fails("conversation_messages", { kind: "notFound", message: "weg" });
    const { fixture } = await renderShell();

    (await screen.findByText("Anna Berger")).closest<HTMLElement>('[role="option"]')!.click();
    await fixture.whenStable();

    const reader = screen.getByRole("region", { name: "Lesebereich" });
    expect(within(reader).getByRole("alert").textContent).toBe("Diese Mail gibt es nicht mehr.");
  });

  it("bietet bei abgelaufener Anmeldung eine neue an", async () => {
    commands.fails("sync_mail", { kind: "reauthRequired", message: "abgelaufen" });
    const { fixture } = await renderShell();

    expect(screen.getByRole("alert").textContent).toContain("Bitte melde dich erneut an");
    expect(screen.getByRole("button", { name: "Erneut anmelden" })).toBeTruthy();
  });
});
