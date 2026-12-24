import { TestBed } from "@angular/core/testing";
import { render, screen, waitFor, within } from "@testing-library/angular";

import { germanIn, inEnglish } from "../../testing/language";
import {
  ACCOUNT,
  MockCommands,
  conversation,
  detail,
  entry,
  folder,
  message,
  outboxItem,
  signedIn,
  status,
} from "../../testing/mock-commands";
import { texts } from "../../texts/texts";
import { FolderChanges } from "./folder-changes";
import { FolderDialog } from "./folder-dialog";
import { MailShell } from "./mail-shell";
import { describeSearch } from "./mail-store";
import { printDocument, printName } from "./mail-print";
import { deleteQuestion } from "./mail-toolbar";
import { formatSize } from "./file-size";

const PLAN = message({ subject: "Project plan Q1", preview: "Hi all, here is the draft.", isRead: true });
const INVOICE = message({
  id: "msg-2",
  conversationId: "conv-2",
  subject: "",
  fromName: null,
  fromAddress: null,
  preview: null,
  hasAttachments: true,
  isFlagged: true,
});
const FOLDERS = [
  folder({ id: "inbox-id", name: "Inbox", role: "inbox", unreadCount: 2 }),
  folder({ id: "archive-id", name: "Archive", role: "archive" }),
  folder({ id: "projects-id", name: "Projects", role: null, totalCount: 12 }),
  folder({ id: "trash-id", name: "Deleted Items", role: "deleteditems" }),
];
/** Titel leerer Bereiche stehen in Konstanten; die Meldungen zu Regeln folgen in Phase 5. */
const CONSTANT = "dl-empty-state, app-rule-suggestion-note";

describe("Mail auf Englisch", () => {
  inEnglish();

  let commands: MockCommands;

  beforeEach(() => {
    localStorage.clear();
    commands = new MockCommands()
      .returns("auth_status", status({ accounts: [ACCOUNT] }))
      .returns("mail_folders", FOLDERS)
      .returns("folder_conversations", [
        conversation(PLAN),
        { ...conversation(INVOICE), hasAttachments: true, isFlagged: true },
      ])
      .returns("sync_folder", 0)
      .returns("sync_mail", { foldersChanged: 0, messagesChanged: 0 })
      .returns("message_detail", detail({ body: { contentType: "text", content: "Hi all" } }))
      .returns("message_attachments", [])
      .returns("outbox_items", [])
      .returns("pending_changes", [])
      .returns("apply_mail_action", 1);
  });

  afterEach(() => commands.clear());

  async function renderShell() {
    const result = await render(MailShell);
    await screen.findByRole("navigation", { name: "Folders" });
    await result.fixture.whenStable();
    return result;
  }

  const leftovers = (container: Element) => {
    container.querySelectorAll(CONSTANT).forEach((part) => part.remove());
    return germanIn(container);
  };

  it("zeigt Liste, Postausgang und Aktionen ohne deutsche Reste", async () => {
    commands.returns("outbox_items", [
      outboxItem({ id: "a", subject: "", status: "failed", lastError: null }),
      outboxItem({ id: "b", subject: "Offer", nextAttemptAt: new Date(Date.now() + 3_600_000).toISOString() }),
    ]);
    const { container, fixture } = await renderShell();
    const outbox = screen.getByRole("list", { name: "Outbox (2)" });
    expect(outbox.textContent).toContain("Rejected: unknown error");
    expect(outbox.textContent).toMatch(/Will be sent (today|tomorrow) at \d\d:\d\d/);
    expect(within(outbox).getByRole("button", { name: "Send now" })).toBeTruthy();
    expect(screen.getByText(/\(no subject\)/, { selector: ".messages *" })).toBeTruthy();
    expect(screen.getByText("Unknown sender")).toBeTruthy();

    screen.getByText("Anna Berger").closest<HTMLElement>('[role="option"]')!.click();
    await fixture.whenStable();
    const toolbar = screen.getByRole("toolbar", { name: "Actions for the selected message" });
    within(toolbar).getByRole("button", { name: "More" }).click();
    await fixture.whenStable();
    expect(screen.getAllByRole("menuitem").map((item) => item.querySelector(".label")?.textContent)).toEqual([
      "Reply all",
      "Forward",
      "Move…",
      "Mark as unread",
      "Flag",
      "Rule from this message…",
      "Print…",
      "Save as PDF",
    ]);
    expect(leftovers(container)).toEqual([]);
  });

  it("legt eine Mail ab und bietet an, es zurückzunehmen", async () => {
    const { fixture } = await renderShell();
    screen.getByText("Anna Berger").closest<HTMLElement>('[role="option"]')!.click();
    await fixture.whenStable();
    const toolbar = screen.getByRole("toolbar", { name: "Actions for the selected message" });
    within(toolbar).getByRole("button", { name: "Archive" }).click();
    await fixture.whenStable();
    expect(screen.getByText("“Project plan Q1” archived")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Undo" }).title).toBe("Undo (Z)");
  });

  it("nennt beim Löschen eines Ordners den Namen aus dem Postfach", async () => {
    commands.returns("mail_folders", [
      ...FOLDERS.slice(0, 3),
      folder({ id: "trash-id", name: "Papierkorb", role: "deleteditems" }),
    ]);
    await render(FolderDialog);
    await signedIn();
    TestBed.inject(FolderChanges).start({ kind: "delete", folder: FOLDERS[2], forever: false });
    const dialog = await screen.findByRole("dialog", { name: "Delete “Projects”?" });
    await waitFor(() =>
      expect(dialog.querySelector("p")!.textContent).toBe(
        "The folder with 12 messages will be moved to “Papierkorb”. You can restore it from there.",
      ),
    );
  });

  it("fragt vor dem endgültigen Löschen in ganzen Sätzen", () => {
    const rows = [entry(PLAN), entry(INVOICE)];
    expect(deleteQuestion(rows, false, "“Deleted Items”")).toBe("Permanently delete the 2 selected items?");
    expect(deleteQuestion(rows, true, "“Deleted Items”")).toBe(
      "Of the 2 selected items, those in “Deleted Items” will be deleted permanently and the others moved there.",
    );
    expect(deleteQuestion([{ ...rows[0], messageCount: 3 }], false, "“Deleted Items”")).toBe(
      "Permanently delete this conversation’s messages in “Deleted Items”?",
    );
  });

  it("zählt Treffer und Dateigrößen in englischer Schreibweise", () => {
    const found = { serverError: null, failedIn: null };
    expect(describeSearch(found, 1)).toBe("1 result in all folders");
    expect(describeSearch(found, 12)).toBe("12 results in all folders");
    expect([1, 820, 3_565_158].map(formatSize)).toEqual(["1 byte", "820 bytes", "3.4 MB"]);
  });

  it("nennt den Knopf „Gelesen“ so wie der Hinweis in den Einstellungen", () => {
    expect(texts.settings.mail.markReadHint).toContain(texts.common.quoted(texts.mail.actions.read));
  });

  it("druckt den Kopf auf Englisch", () => {
    const html = printDocument({
      message: INVOICE,
      detail: detail(),
      images: new Map(),
      allowRemote: false,
      attachments: null,
    });
    const doc = new DOMParser().parseFromString(html, "text/html");
    expect(doc.documentElement.lang).toBe("en");
    expect(doc.title).toBe("(no subject)");
    expect([...doc.querySelectorAll("th")].map((th) => th.textContent)).toEqual(["To", "Date", "Attachments"]);
    expect(doc.body.textContent).toContain("included, names not loaded");
    expect(printName(INVOICE)).toBe("2026-12-08 Message");
  });
});
