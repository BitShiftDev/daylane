import { TestBed } from "@angular/core/testing";
import { render, screen, waitFor, within } from "@testing-library/angular";

import {
  ACCOUNT,
  FOLDERS,
  MockCommands,
  conversation,
  detail,
  folder,
  message,
  outboxItem,
  settingsState,
  status,
} from "../../testing/mock-commands";
import { SettingsStore } from "../settings/settings-store";
import { AUTOSAVE_DELAY_MS } from "./compose-form";
import { DraftDetail, OutboxItem, OutgoingMail, readAttachmentPayload } from "./mail-api";
import { MailShell } from "./mail-shell";

const SIGNATURE = "<p>Viele Grüße<br>Alex</p>";

describe("Signatur, Bedenkzeit und Bilder", () => {
  let commands: MockCommands;
  let outbox: OutboxItem[];

  beforeEach(() => {
    localStorage.clear();
    outbox = [];
    commands = new MockCommands()
      .returns("auth_status", status({ accounts: [ACCOUNT] }))
      .returns("mail_folders", [...FOLDERS, folder({ id: "drafts-id", name: "Entwürfe", role: "drafts" })])
      .returns("folder_conversations", [conversation()])
      .returns("folder_messages", [])
      .returns("conversation_messages", [message()])
      .returns("sync_folder", 0)
      .returns("sync_mail", { foldersChanged: 0, messagesChanged: 0 })
      .returns("message_detail", detail())
      .handles("outbox_items", () => outbox)
      .returns("pending_changes", [])
      .returns("apply_mail_action", 1)
      .returns("drafts", [])
      .returns("save_draft", "d-1")
      .returns("suggest_recipients", [])
      .returns("suggest_people", [])
      .handles("queue_mail", (args) => {
        const mail = args["mail"] as OutgoingMail;
        const item = outboxItem({
          subject: mail.subject,
          nextAttemptAt: mail.sendAt ?? new Date(Date.now() + 10_000).toISOString(),
        });
        outbox = [item];
        return item;
      })
      .handles("recall_outbox_item", (): DraftDetail => {
        outbox = [];
        return {
          id: "out-1",
          kind: "new",
          source: null,
          sourceMessageId: null,
          subject: "Angebot",
          to: [{ name: null, address: "anna.berger@example.org" }],
          cc: [],
          bcc: [],
          bodyHtml: "<p>Hallo</p>",
          attachments: [],
          hasRemoteAttachments: false,
        };
      });
  });

  afterEach(() => {
    commands.clear();
    localStorage.clear();
  });

  async function renderShell(mail: Parameters<typeof settingsState>[0] = {}) {
    commands.returns("settings", settingsState(mail));
    const result = await render(MailShell);
    await TestBed.inject(SettingsStore).load();
    await screen.findByRole("navigation", { name: "Ordner" });
    await result.fixture.whenStable();
    return result;
  }

  function type(name: string, value: string): void {
    const role = name === "Betreff" ? "textbox" : "combobox";
    const input = screen.getByRole(role, { name }) as HTMLInputElement;
    input.value = value;
    input.dispatchEvent(new Event("input"));
    input.dispatchEvent(new Event("blur"));
  }

  async function write(subject = "Angebot") {
    screen.getByRole("button", { name: "Neue Mail" }).click();
    await screen.findByRole("textbox", { name: "Text der Mail" });
    type("An", "anna.berger@example.org");
    type("Betreff", subject);
  }

  const button = (name: string) => screen.getByRole("button", { name });
  const queued = () =>
    commands.calls.filter((c) => c.cmd === "queue_mail").map((c) => c.args["mail"] as OutgoingMail);

  it("setzt die Signatur aus 0.5.0 weiter unter neue Mails, und die allein ist noch kein Entwurf", async () => {
    const { fixture } = await renderShell({ mail: { signature: SIGNATURE } });
    button("Neue Mail").click();
    const text = await screen.findByRole("textbox", { name: "Text der Mail" });
    expect(text.textContent).toContain("Viele Grüße");
    button("Schließen und als Entwurf behalten").click();
    await fixture.whenStable();
    expect(commands.count("save_draft")).toBe(0);

    await write();
    button("Senden").click();
    await waitFor(() => expect(queued()).toHaveLength(1));
    expect(queued()[0].bodyHtml).toBe(`<p></p>${SIGNATURE}`);
  });

  it.each([
    ["eigene Vorgabe", { replies: "s-2" }, "Kurz"],
    ["„Keine“", { replies: null }, ""],
  ])("nimmt für Antworten deren Vorgabe: %s", async (_, { replies }, expected) => {
    await renderShell({
      mail: {
        signatureList: [
          { id: "s-1", name: "Arbeit", html: SIGNATURE },
          { id: "s-2", name: "Kurz", html: "<p>Kurz</p>" },
        ],
        signatureDefaults: { [ACCOUNT.id]: { newMail: "s-1", replies } },
      },
    });
    screen.getByRole("option", { name: /Projektplan/ }).click();
    (await screen.findByRole("button", { name: /^Antworten/ })).click();
    const text = await screen.findByRole("textbox", { name: "Text der Mail" });
    expect(text.textContent).toBe(expected);
  });

  it("holt eine Mail in der Bedenkzeit zurück ins Formular", async () => {
    const { fixture } = await renderShell();
    await write();
    button("Senden").click();
    await screen.findByText("„Angebot“ wird gleich gesendet");
    // Solange die Meldung dasteht, wiederholt der Postausgang sie nicht.
    expect(screen.queryByRole("list", { name: /Postausgang/ })).toBeNull();

    document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "z", bubbles: true }));
    await screen.findByRole("heading", { name: "Entwurf" });
    await fixture.whenStable();

    expect(commands.calls.find((c) => c.cmd === "recall_outbox_item")?.args).toEqual({ id: "out-1" });
    expect(screen.getByRole("textbox", { name: "Text der Mail" }).textContent).toBe("Hallo");
    expect(screen.queryByText("„Angebot“ wird gleich gesendet")).toBeNull();
  });

  it("sagt, wenn es zum Zurückholen zu spät ist", async () => {
    commands.fails("recall_outbox_item", { kind: "invalid", message: "Die Mail ist schon unterwegs." });
    await renderShell();
    await write();
    button("Senden").click();
    await screen.findByText("„Angebot“ wird gleich gesendet");
    button("Rückgängig").click();
    expect(await screen.findByText("Die Mail ist schon unterwegs.")).toBeTruthy();
  });

  it("zeigt ohne Bedenkzeit keine Meldung", async () => {
    commands.returns("queue_mail", outboxItem());
    const { fixture } = await renderShell();
    await write();
    button("Senden").click();
    await waitFor(() => expect(commands.count("queue_mail")).toBe(1));
    await fixture.whenStable();
    expect(screen.queryByRole("button", { name: "Rückgängig" })).toBeNull();
  });

  it("sendet zu einem gewählten Zeitpunkt; bis dahin steht die Mail im Postausgang", async () => {
    commands.returns("retry_outbox_item", null);
    const { fixture } = await renderShell();
    await write();
    button("Später senden").click();
    await fixture.whenStable();
    button("Morgen um 08:00").click();
    await screen.findByText("„Angebot“ wird morgen um 08:00 gesendet");

    const tomorrow = new Date();
    tomorrow.setDate(tomorrow.getDate() + 1);
    tomorrow.setHours(8, 0, 0, 0);
    expect(new Date(queued()[0].sendAt!)).toEqual(tomorrow);
    expect(queued()[0].sendAt).toMatch(/:00Z$/);

    button("Meldung schließen").click();
    const list = await screen.findByRole("list", { name: /Postausgang/ });
    expect(list.textContent).toContain("Wird morgen um 08:00 gesendet");
    expect(within(list).queryByRole("button", { name: "Verwerfen" })).toBeNull();
    within(list).getByRole("button", { name: "Jetzt senden" }).click();
    expect(commands.count("retry_outbox_item")).toBe(1);
    within(list).getByRole("button", { name: "Bearbeiten" }).click();
    await screen.findByRole("heading", { name: "Entwurf" });
  });

  it("lehnt einen vergangenen Zeitpunkt ab", async () => {
    const { fixture } = await renderShell();
    await write();
    button("Später senden").click();
    await fixture.whenStable();
    (screen.getByLabelText("Tag") as HTMLInputElement).value = "2020-01-01";
    button("Zu dieser Zeit senden").click();
    expect(await screen.findByText("Dieser Zeitpunkt ist schon vorbei.")).toBeTruthy();
    expect(queued()).toEqual([]);
  });

  it("blendet in den Entwürfen aus, was im Postausgang wartet", async () => {
    commands.returns("folder_messages", [
      message({ id: "remote-1", folderId: "drafts-id", subject: "Wartet" }),
      message({ id: "remote-2", folderId: "drafts-id", subject: "Offen" }),
    ]);
    outbox = [outboxItem({ remoteDraftId: "remote-1" })];
    await renderShell();
    screen.getByRole("button", { name: /Entwürfe/ }).click();
    expect(await screen.findByRole("option", { name: /Offen/ })).toBeTruthy();
    expect(screen.queryByRole("option", { name: /Wartet/ })).toBeNull();
  });

  it("legt ein Bild ab, setzt es in den Text und führt es nicht als Anhang", async () => {
    commands.returns("add_attachment", {
      id: "a-1",
      name: "Skizze.png",
      contentType: "image/png",
      size: 3,
      contentId: "a-1@daylane",
    });
    const { container } = await renderShell();
    await write();
    const input = container.querySelector<HTMLInputElement>("app-mail-editor input[type=file]")!;
    Object.defineProperty(input, "files", {
      value: [new File(["PNG"], "Skizze.png", { type: "image/png" })],
      configurable: true,
    });
    input.dispatchEvent(new Event("change"));

    const img = await screen.findByAltText<HTMLImageElement>("Skizze");
    expect(img.src).toMatch(/^data:image\/png;base64,/);
    const payload = commands.calls.find((c) => c.cmd === "add_attachment")!
      .args as unknown as Uint8Array;
    expect(readAttachmentPayload(payload)).toMatchObject({ outboxId: "d-1", inline: true });
    await waitFor(() => expect(screen.queryByRole("list", { name: "Anhänge" })).toBeNull());

    button("Senden").click();
    await waitFor(() => expect(queued()).toHaveLength(1), { timeout: AUTOSAVE_DELAY_MS });
    expect(queued()[0].bodyHtml).toContain('src="cid:a-1@daylane"');
    expect(queued()[0].bodyHtml).not.toContain("data:");
  });
});
