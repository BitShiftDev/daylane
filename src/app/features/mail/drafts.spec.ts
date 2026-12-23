import { render, screen, waitFor, within } from "@testing-library/angular";

import {
  ACCOUNT,
  FOLDERS,
  MockCommands,
  conversation,
  detail,
  folder,
  message,
  status,
} from "../../testing/mock-commands";
import { AUTOSAVE_DELAY_MS } from "./compose-form";
import { DraftDetail, DraftItem, readAttachmentPayload } from "./mail-api";
import { MailShell } from "./mail-shell";
import { mergeDrafts } from "./mail-store";

const DRAFTS_FOLDER = folder({ id: "drafts-id", name: "Entwürfe", role: "drafts" });

async function renderShell() {
  const result = await render(MailShell);
  await screen.findByRole("navigation", { name: "Ordner" });
  await result.fixture.whenStable();
  return result;
}

/** Empfängerzeilen sind Comboboxen, der Betreff ein einfaches Textfeld. */
function field(name: string): HTMLInputElement {
  const role = name === "Betreff" ? "textbox" : "combobox";
  return screen.getByRole(role, { name }) as HTMLInputElement;
}

function type(input: HTMLInputElement, value: string): void {
  input.value = value;
  input.dispatchEvent(new Event("input"));
  input.dispatchEvent(new Event("blur"));
}

function draftItem(overrides: Partial<DraftItem> = {}): DraftItem {
  return {
    id: "d-1",
    kind: "new",
    subject: "Angebot",
    to: [{ name: "Anna Berger", address: "anna.berger@example.org" }],
    preview: "Hallo Anna",
    updatedAt: "2026-12-10T09:00:00.000Z",
    remoteDraftId: null,
    hasAttachments: false,
    lastError: null,
    ...overrides,
  };
}

function draftDetail(overrides: Partial<DraftDetail> = {}): DraftDetail {
  return {
    id: "d-1",
    kind: "new",
    source: null,
    sourceMessageId: null,
    subject: "Angebot",
    to: [{ name: "Anna Berger", address: "anna.berger@example.org" }],
    cc: [],
    bcc: [],
    bodyHtml: "<p>Hallo Anna</p>",
    attachments: [],
    hasRemoteAttachments: false,
    ...overrides,
  };
}

/** Wählt eine Datei über das versteckte Dateifeld des Formulars. */
function chooseFile(container: Element, file: File): void {
  const input = container.querySelector('input[type="file"]') as HTMLInputElement;
  Object.defineProperty(input, "files", { value: [file], configurable: true });
  input.dispatchEvent(new Event("change"));
}

describe("Entwürfe", () => {
  let commands: MockCommands;

  beforeEach(() => {
    localStorage.clear();
    commands = new MockCommands()
      .returns("auth_status", status({ accounts: [ACCOUNT] }))
      .returns("mail_folders", [...FOLDERS, DRAFTS_FOLDER])
      .returns("folder_conversations", [conversation()])
      .returns("folder_messages", [])
      .returns("sync_folder", 0)
      .returns("sync_mail", { foldersChanged: 0, messagesChanged: 0 })
      .returns("message_detail", detail())
      .returns("outbox_items", [])
      .returns("suggest_recipients", [])
      .returns("suggest_people", [])
      .returns("pending_changes", [])
      .returns("apply_mail_action", 1)
      .returns("drafts", [])
      .returns("save_draft", "d-1");
  });

  afterEach(() => commands.clear());

  it("speichert beim Schließen als Entwurf, auch halb getippte Adressen", async () => {
    const { fixture } = await renderShell();
    screen.getByRole("button", { name: "Neue Mail" }).click();
    await fixture.whenStable();

    type(field("An"), "anna.berger@example.org, ben@exa");
    type(field("Betreff"), "Angebot");
    screen.getByRole("button", { name: "Schließen und als Entwurf behalten" }).click();
    await fixture.whenStable();

    expect(screen.queryByRole("heading", { name: "Neue Mail" })).toBeNull();
    expect(commands.calls.find((c) => c.cmd === "save_draft")?.args).toEqual({
      draft: {
        id: null,
        kind: "new",
        sourceMessageId: null,
        subject: "Angebot",
        to: [
          { name: null, address: "anna.berger@example.org" },
          { name: null, address: "ben@exa" },
        ],
        cc: [],
        bcc: [],
        bodyHtml: "",
      },
      uploadNow: true,
    });
  });

  it("speichert ein leeres Formular nicht", async () => {
    const { fixture } = await renderShell();
    screen.getByRole("button", { name: "Neue Mail" }).click();
    await fixture.whenStable();

    screen.getByRole("button", { name: "Schließen und als Entwurf behalten" }).click();
    await fixture.whenStable();

    expect(commands.count("save_draft")).toBe(0);
  });

  it("speichert kurz nach dem Tippen von selbst und sendet dann aus dem Entwurf", async () => {
    commands.returns("queue_mail", { id: "d-1" });
    const { fixture } = await renderShell();
    screen.getByRole("button", { name: "Neue Mail" }).click();
    await fixture.whenStable();

    type(field("An"), "anna.berger@example.org");
    await waitFor(() => expect(commands.count("save_draft")).toBe(1), {
      timeout: AUTOSAVE_DELAY_MS + 1000,
    });
    expect(commands.calls.find((c) => c.cmd === "save_draft")?.args["uploadNow"]).toBe(false);
    await waitFor(() => expect(screen.getByText("Entwurf gespeichert")).toBeTruthy());

    screen.getByRole("button", { name: "Senden" }).click();
    await fixture.whenStable();

    expect(commands.calls.find((c) => c.cmd === "queue_mail")?.args["mail"]).toMatchObject({
      id: "d-1",
      to: [{ name: null, address: "anna.berger@example.org" }],
    });
  });

  it("hängt Dateien an einen dafür gespeicherten Entwurf und entfernt sie wieder", async () => {
    commands
      .returns("add_attachment", { id: "a-1", name: "Notiz.txt", contentType: "text/plain", size: 5, contentId: null })
      .returns("remove_attachment", null);
    const { fixture, container } = await renderShell();
    screen.getByRole("button", { name: "Neue Mail" }).click();
    await fixture.whenStable();

    chooseFile(container, new File(["Hallo"], "Notiz.txt", { type: "text/plain" }));
    const list = await screen.findByRole("list", { name: "Anhänge" });
    await waitFor(() => expect(list.textContent).toContain("5 Byte"));

    expect(commands.count("save_draft")).toBe(1);
    const payload = commands.calls.find((c) => c.cmd === "add_attachment")!
      .args as unknown as Uint8Array;
    const sent = readAttachmentPayload(payload);
    expect(sent.outboxId).toBe("d-1");
    expect(sent.name).toBe("Notiz.txt");
    expect(sent.contentType).toBe("text/plain");
    expect(new TextDecoder().decode(sent.content)).toBe("Hallo");

    within(list).getByRole("button", { name: "Anhang Notiz.txt entfernen" }).click();
    await fixture.whenStable();
    expect(commands.calls.find((c) => c.cmd === "remove_attachment")?.args).toEqual({
      outboxId: "d-1",
      attachmentId: "a-1",
    });
    expect(screen.queryByRole("list", { name: "Anhänge" })).toBeNull();
  });

  it("lehnt zu große Dateien ab, ohne sie zu lesen", async () => {
    const { fixture, container } = await renderShell();
    screen.getByRole("button", { name: "Neue Mail" }).click();
    await fixture.whenStable();
    const huge = new File([""], "Film.mkv");
    Object.defineProperty(huge, "size", { value: 200 * 1024 * 1024 });

    chooseFile(container, huge);
    await fixture.whenStable();

    expect(screen.getByRole("alert").textContent).toContain("Film.mkv");
    expect(commands.count("add_attachment")).toBe(0);
  });

  it("verwirft einen gespeicherten Entwurf auch im Kern", async () => {
    commands.returns("open_draft", draftDetail()).returns("drafts", [draftItem()]);
    commands.returns("discard_outbox_item", null);
    const { fixture } = await renderShell();
    screen.getByRole("button", { name: /Entwürfe/ }).click();
    (await screen.findByText("An: Anna Berger")).closest<HTMLElement>('[role="option"]')!.click();
    await screen.findByRole("heading", { name: "Entwurf" });

    screen.getByRole("button", { name: "Verwerfen" }).click();
    await fixture.whenStable();

    // Solange „Rückgängig“ dasteht, bleibt der Entwurf im Kern; die Liste lässt ihn weg.
    await screen.findByText("„Angebot“ verworfen");
    expect(commands.count("discard_outbox_item")).toBe(0);
    await waitFor(() => expect(screen.queryByText("An: Anna Berger")).toBeNull());

    screen.getByRole("button", { name: "Meldung schließen" }).click();
    await fixture.whenStable();

    expect(commands.calls.find((c) => c.cmd === "discard_outbox_item")?.args).toEqual({
      id: "d-1",
    });
    expect(localStorage.length).toBe(0);
  });

  it("holt eine verworfene Mail samt Ungespeichertem zurück", async () => {
    commands.returns("save_draft", "d-9");
    const { fixture } = await renderShell();
    screen.getByRole("button", { name: "Neue Mail" }).click();
    await fixture.whenStable();
    type(field("Betreff"), "Angebot für Halle 3");
    await fixture.whenStable();
    screen.getByRole("button", { name: "Verwerfen" }).click();
    await fixture.whenStable();
    expect(screen.queryByRole("textbox", { name: "Betreff" })).toBeNull();

    screen.getByRole("button", { name: "Rückgängig" }).click();
    await fixture.whenStable();

    expect(field("Betreff").value).toBe("Angebot für Halle 3");
    expect(screen.queryByText("„Angebot für Halle 3“ verworfen")).toBeNull();
    // Das neue Formular speichert, was vorher noch nicht gespeichert war.
    await waitFor(() => expect(commands.count("save_draft")).toBe(1), {
      timeout: AUTOSAVE_DELAY_MS + 1000,
    });
    expect(commands.count("discard_outbox_item")).toBe(0);
  });

  it("verwirft ein leeres Formular ohne Meldung", async () => {
    const { fixture } = await renderShell();
    screen.getByRole("button", { name: "Neue Mail" }).click();
    await fixture.whenStable();
    screen.getByRole("button", { name: "Verwerfen" }).click();
    await fixture.whenStable();

    expect(screen.queryByRole("button", { name: "Rückgängig" })).toBeNull();
  });

  it("löscht nach einem Neustart, was beim Beenden noch verworfen war", async () => {
    localStorage.setItem("daylane.discardedDraft", "d-7");
    commands.returns("discard_outbox_item", null);
    await renderShell();

    await waitFor(() => expect(commands.count("discard_outbox_item")).toBe(1));
    expect(commands.calls.find((c) => c.cmd === "discard_outbox_item")?.args).toEqual({ id: "d-7" });
    expect(localStorage.getItem("daylane.discardedDraft")).toBeNull();
  });

  it("zeigt lokale Entwürfe im Entwurfsordner und öffnet sie zum Weiterschreiben", async () => {
    commands
      .returns("drafts", [
        draftItem({ id: "d-1", remoteDraftId: "remote-1", hasAttachments: true }),
      ])
      .returns("folder_messages", [
        message({ id: "remote-1", folderId: "drafts-id", subject: "Angebot" }),
        message({ id: "outlook-1", folderId: "drafts-id", subject: "Aus Outlook" }),
      ])
      .returns(
        "open_draft",
        draftDetail({
          attachments: [{ id: "a-1", name: "Plan.pdf", contentType: "application/pdf", size: 2048, contentId: null }],
        }),
      );
    const { fixture } = await renderShell();

    screen.getByRole("button", { name: /Entwürfe/ }).click();
    await fixture.whenStable();
    await screen.findByText("An: Anna Berger");
    expect(screen.getAllByText("Angebot")).toHaveLength(1);
    expect(screen.getByText("Aus Outlook")).toBeTruthy();

    screen.getByText("An: Anna Berger").closest<HTMLElement>('[role="option"]')!.click();
    await screen.findByRole("heading", { name: "Entwurf" });

    expect(commands.calls.find((c) => c.cmd === "open_draft")?.args).toEqual({ id: "d-1" });
    expect(field("An").value).toBe("Anna Berger <anna.berger@example.org>");
    expect(field("Betreff").value).toBe("Angebot");
    expect(screen.getByRole("list", { name: "Anhänge" }).textContent).toContain("Plan.pdf");
    expect(screen.getByText("Entwurf gespeichert")).toBeTruthy();
  });

  it("übernimmt einen in Outlook angefangenen Entwurf", async () => {
    commands
      .returns("folder_messages", [
        message({ id: "outlook-1", folderId: "drafts-id", subject: "Aus Outlook" }),
      ])
      .returns(
        "adopt_draft",
        draftDetail({ id: "d-9", subject: "Aus Outlook", hasRemoteAttachments: true }),
      );
    const { fixture } = await renderShell();
    screen.getByRole("button", { name: /Entwürfe/ }).click();
    await fixture.whenStable();

    (await screen.findByText("Aus Outlook")).closest<HTMLElement>('[role="option"]')!.click();
    await screen.findByRole("heading", { name: "Entwurf" });

    expect(commands.calls.find((c) => c.cmd === "adopt_draft")?.args).toEqual({
      messageId: "outlook-1",
    });
    expect(screen.getByText(/Anhänge, die schon am Entwurf hängen/)).toBeTruthy();
  });

  it("meldet, wenn sich ein Entwurf aus Outlook offline nicht öffnen lässt", async () => {
    commands
      .returns("folder_messages", [message({ id: "outlook-1", folderId: "drafts-id" })])
      .fails("adopt_draft", { kind: "network", message: "offline" });
    const { fixture } = await renderShell();
    screen.getByRole("button", { name: /Entwürfe/ }).click();
    await fixture.whenStable();

    (await screen.findByText("Anna Berger")).closest<HTMLElement>('[role="option"]')!.click();

    expect((await screen.findByRole("alert")).textContent).toContain("offline nicht öffnen");
  });
});

describe("mergeDrafts", () => {
  it("zeigt lokale Entwürfe zuerst und hochgeladene nicht doppelt", () => {
    const entries = mergeDrafts(
      [draftItem({ id: "d-1", remoteDraftId: "r-1", to: [] })],
      [message({ id: "r-1" }), message({ id: "r-2" })],
      { accountId: ACCOUNT.id, folderId: "drafts-id" },
    );

    expect(entries.map((e) => e.key)).toEqual(["draft:d-1", "r-2"]);
    expect(entries[0].latest.fromName).toBe("Noch ohne Empfänger");
    expect(entries[0].draft).toEqual({ outboxId: "d-1" });
    expect(entries[1].draft).toEqual({ messageId: "r-2" });
  });
});
