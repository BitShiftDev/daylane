import { render, screen, within } from "@testing-library/angular";

import { MockCommands } from "../../testing/mock-commands";
import { formatSize } from "./file-size";
import { RemoteAttachment, attachmentPayload, readAttachmentPayload } from "./mail-api";
import { MessageAttachments } from "./message-attachments";

const PDF: RemoteAttachment = {
  id: "a-1",
  name: "Plan.pdf",
  contentType: "application/pdf",
  size: 245_760,
  isInline: false,
  kind: "file",
};

describe("Anhänge einer Mail", () => {
  let commands: MockCommands;

  beforeEach(() => {
    commands = new MockCommands();
  });

  afterEach(() => commands.clear());

  it("speichert einen Anhang und bietet Öffnen und Im-Ordner-Zeigen an", async () => {
    commands
      .returns("message_attachments", [
        PDF,
        { ...PDF, id: "a-2", name: "Link", kind: "reference", size: 0 },
      ])
      .returns("save_attachment", {
        path: "/home/a/Downloads/Plan.pdf",
        name: "Plan.pdf",
        canOpen: true,
      })
      .returns("open_saved_file", null);
    const { fixture } = await render(MessageAttachments, { inputs: { accountId: "user-1", messageId: "msg-1" } });
    const list = await screen.findByRole("list", { name: "Anhänge" });
    expect(list.textContent).toContain("240 KB");
    expect(list.textContent).toContain("Link in die Cloud");

    within(list).getByRole("button", { name: "Speichern Plan.pdf" }).click();
    await fixture.whenStable();
    expect(commands.calls.find((c) => c.cmd === "save_attachment")?.args).toEqual({
      messageId: "msg-1",
      attachment: { id: "a-1", name: "Plan.pdf", kind: "file" },
    });

    screen.getByRole("button", { name: "Öffnen" }).click();
    screen.getByRole("button", { name: "Im Ordner zeigen" }).click();
    await fixture.whenStable();
    expect(commands.calls.filter((c) => c.cmd === "open_saved_file").map((c) => c.args)).toEqual([
      { path: "/home/a/Downloads/Plan.pdf", reveal: false },
      { path: "/home/a/Downloads/Plan.pdf", reveal: true },
    ]);
  });

  it("bietet bei gefährlichen Dateien nur Im-Ordner-Zeigen an", async () => {
    commands
      .returns("message_attachments", [{ ...PDF, name: "setup.sh" }])
      .returns("save_attachment", { path: "/d/setup.sh", name: "setup.sh", canOpen: false });
    const { fixture } = await render(MessageAttachments, { inputs: { accountId: "user-1", messageId: "msg-1" } });

    (await screen.findByRole("button", { name: "Speichern setup.sh" })).click();
    await fixture.whenStable();

    expect(screen.queryByRole("button", { name: "Öffnen" })).toBeNull();
    expect(screen.getByRole("button", { name: "Im Ordner zeigen" })).toBeTruthy();
  });

  it("sagt offline, dass die Anhänge fehlen", async () => {
    commands.fails("message_attachments", { kind: "network", message: "offline" });
    await render(MessageAttachments, { inputs: { accountId: "user-1", messageId: "msg-1" } });

    expect(await screen.findByText("Anhänge sind offline nicht verfügbar.")).toBeTruthy();
  });

  it("meldet Fehler nur, wenn Anhänge zu erwarten waren", async () => {
    commands.fails("message_attachments", { kind: "network", message: "Keine Verbindung." });
    const { fixture } = await render(MessageAttachments, {
      inputs: { messageId: "msg-1", announced: false },
    });
    await fixture.whenStable();
    expect(fixture.nativeElement.textContent.trim()).toBe("");

    fixture.componentRef.setInput("announced", true);
    await fixture.whenStable();
    expect(fixture.nativeElement.textContent.trim()).not.toBe("");
  });
});

describe("Hilfen für Anhänge", () => {
  it("schreibt Größen lesbar", () => {
    expect(formatSize(820)).toBe("820 Byte");
    expect(formatSize(12 * 1024)).toBe("12 KB");
    expect(formatSize(3.4 * 1024 * 1024)).toBe("3,4 MB");
  });

  it("packt Angaben und Inhalt so, dass sie sich wieder lesen lassen", () => {
    const payload = attachmentPayload(
      "user-1",
      "o-1",
      "Grüße.txt",
      "text/plain",
      new Uint8Array([1, 2, 3]),
    );
    const read = readAttachmentPayload(payload);
    expect(read.accountId).toBe("user-1");
    expect(read.outboxId).toBe("o-1");
    expect(read.name).toBe("Grüße.txt");
    expect(Array.from(read.content)).toEqual([1, 2, 3]);
  });
});
