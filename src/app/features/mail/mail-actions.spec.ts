import { render, screen, within } from "@testing-library/angular";

import {
  ACCOUNT,
  FOLDERS,
  MockCommands,
  conversation,
  detail,
  folder,
  mailChange,
  message,
  status,
} from "../../testing/mock-commands";
import { AccountHome } from "../account/account-home";
import { describeMailChange } from "./mail-changes-panel";
import { MAIL_CHANGES_EVENT } from "./mail-store";

async function renderShell() {
  const result = await render(AccountHome);
  await screen.findByRole("navigation", { name: "Ordner" });
  await result.fixture.whenStable();
  return result;
}

const FIRST = message({ id: "msg-1", isRead: true });
const SECOND = message({
  id: "msg-2",
  conversationId: "conv-2",
  subject: "Rechnung Dezember",
  fromName: "Buchhaltung",
  isRead: false,
});
const TRASH = folder({ id: "trash-id", name: "Gelöschte Elemente", role: "deleteditems" });

/** Argumente aller Aufrufe von `apply_mail_action`. */
function actionCalls(commands: MockCommands) {
  return commands.calls.filter((c) => c.cmd === "apply_mail_action").map((c) => c.args);
}

async function open(name: string, fixture: { whenStable(): Promise<unknown> }) {
  (await screen.findByText(name)).closest<HTMLElement>('[role="option"]')!.click();
  await fixture.whenStable();
}

function toolbar(): HTMLElement {
  return screen.getByRole("toolbar", { name: "Aktionen zur gewählten Mail" });
}

describe("Mail-Aktionen", () => {
  let commands: MockCommands;

  beforeEach(() => {
    localStorage.clear();
    commands = new MockCommands()
      .returns("auth_status", status({ account: ACCOUNT }))
      .returns("mail_folders", [...FOLDERS, TRASH])
      .returns("folder_conversations", [conversation(FIRST), conversation(SECOND)])
      .returns("conversation_messages", [FIRST])
      .returns("sync_folder", 0)
      .returns("sync_mail", { foldersChanged: 0, messagesChanged: 0 })
      .returns("message_detail", detail())
      .returns("outbox_items", [])
      .returns("mail_changes", [])
      .returns("apply_mail_action", 1);
  });

  afterEach(() => commands.clear());

  it("markiert eine ungelesene Konversation beim Öffnen als gelesen, eine gelesene nicht", async () => {
    const { fixture } = await renderShell();

    await open("Anna Berger", fixture);
    expect(actionCalls(commands)).toEqual([]);

    await open("Buchhaltung", fixture);
    expect(actionCalls(commands)).toEqual([
      {
        folderId: "inbox-id",
        messageIds: ["msg-2"],
        wholeConversations: true,
        action: { action: "markRead" },
      },
    ]);
    // Danach werden Ordner, Liste und Änderungen neu gelesen.
    expect(commands.count("mail_changes")).toBeGreaterThan(1);
    expect(commands.count("folder_conversations")).toBeGreaterThan(1);
  });

  it("archiviert die gewählte Konversation und öffnet die nächste", async () => {
    const { fixture } = await renderShell();
    await open("Anna Berger", fixture);

    within(toolbar()).getByRole("button", { name: "Archivieren" }).click();
    await fixture.whenStable();

    expect(actionCalls(commands).map((a) => a["action"])).toEqual([
      { action: "archive" },
      // Die nachrückende Zeile ist ungelesen und gilt damit als gelesen.
      { action: "markRead" },
    ]);
    expect(actionCalls(commands)[1]["messageIds"]).toEqual(["msg-2"]);
    const selected = screen
      .getAllByRole("option")
      .find((b) => b.getAttribute("aria-selected") === "true" && b.textContent?.includes("Buchhaltung"));
    expect(selected).toBeTruthy();
  });

  it("gibt den Fokus nach dem Archivieren an die nachrückende Zeile", async () => {
    const { fixture } = await renderShell();
    await open("Anna Berger", fixture);

    const archive = within(toolbar()).getByRole("button", { name: "Archivieren" });
    archive.focus();
    archive.click();
    await fixture.whenStable();

    const focused = document.activeElement as HTMLElement;
    expect(focused.getAttribute("aria-selected")).toBe("true");
    expect(focused.textContent).toContain("Buchhaltung");
  });

  it("schaltet Gelesen und Kennzeichnung je nach Zustand der Zeile", async () => {
    const { fixture } = await renderShell();
    await open("Anna Berger", fixture);

    within(toolbar()).getByRole("button", { name: "Als ungelesen markieren" }).click();
    await fixture.whenStable();
    const flag = within(toolbar()).getByRole("button", { name: "Kennzeichnen" });
    expect(flag.getAttribute("aria-pressed")).toBe("false");
    flag.click();
    await fixture.whenStable();

    expect(actionCalls(commands).map((a) => a["action"])).toEqual([
      { action: "markUnread" },
      { action: "flag" },
    ]);
  });

  it("verschiebt über die Ordnerauswahl, ohne den eigenen Ordner anzubieten", async () => {
    const { fixture } = await renderShell();
    await open("Anna Berger", fixture);

    const select = within(toolbar()).getByRole("combobox", {
      name: "Verschieben nach",
    }) as HTMLSelectElement;
    const options = [...select.options].map((o) => o.textContent?.trim());
    expect(options).not.toContain("Posteingang");
    expect(options).toContain("Projekte");

    select.value = "projects-id";
    select.dispatchEvent(new Event("change"));
    await fixture.whenStable();

    expect(actionCalls(commands)[0]["action"]).toEqual({ action: "move", folderId: "projects-id" });
    expect(select.value).toBe("");
  });

  it("löscht in „Gelöschte Elemente“ erst nach Rückfrage endgültig", async () => {
    commands.returns("folder_conversations", [conversation({ ...FIRST, folderId: "trash-id" })]);
    const { fixture } = await renderShell();
    const nav = screen.getByRole("navigation", { name: "Ordner" });
    within(nav).getByText("Gelöschte Elemente").closest("button")!.click();
    await fixture.whenStable();
    await open("Anna Berger", fixture);

    expect(within(toolbar()).queryByRole("button", { name: "Löschen" })).toBeNull();
    within(toolbar()).getByRole("button", { name: "Endgültig löschen" }).click();
    await fixture.whenStable();
    expect(actionCalls(commands)).toEqual([]);

    const confirm = screen.getByRole("group", { name: "Endgültig löschen bestätigen" });
    expect(confirm.textContent).toContain("nicht rückgängig");
    within(confirm).getByRole("button", { name: "Endgültig löschen" }).click();
    await fixture.whenStable();

    expect(actionCalls(commands)).toEqual([
      {
        folderId: "trash-id",
        messageIds: ["msg-1"],
        wholeConversations: true,
        action: { action: "delete" },
      },
    ]);
  });

  it("meldet, wenn eine Aktion nicht möglich ist", async () => {
    commands.fails("apply_mail_action", {
      kind: "invalid",
      message: "Das Postfach hat keinen Archivordner.",
    });
    const { fixture } = await renderShell();
    await open("Anna Berger", fixture);

    within(toolbar()).getByRole("button", { name: "Archivieren" }).click();
    await fixture.whenStable();

    expect(screen.getByRole("alert").textContent).toContain("keinen Archivordner");
  });

  it("zeigt abgelehnte Änderungen mit Erneut versuchen und Verwerfen", async () => {
    commands
      .returns("mail_changes", [
        mailChange(),
        mailChange({ id: "change-2", status: "queued", attempts: 2 }),
      ])
      .returns("retry_mail_change", null)
      .returns("discard_mail_change", null);
    const { fixture } = await renderShell();

    const panel = (await screen.findByText(/Nicht ausgeführt/)).closest("app-mail-changes-panel")!;
    expect(panel.textContent).toContain("Verschieben nach „Projekte“");
    expect(panel.textContent).toContain("Access is denied.");
    expect(panel.textContent).toContain("Eine Änderung an Mails wartet auf Verbindung.");

    within(panel as HTMLElement).getByRole("button", { name: "Erneut versuchen" }).click();
    await fixture.whenStable();
    within(panel as HTMLElement).getByRole("button", { name: "Verwerfen" }).click();
    await fixture.whenStable();

    expect(commands.calls.filter((c) => c.cmd.endsWith("_mail_change"))).toEqual([
      { cmd: "retry_mail_change", args: { id: "change-1" } },
      { cmd: "discard_mail_change", args: { id: "change-1" } },
    ]);
  });

  it("liest nach einer Meldung des Rust-Kerns Änderungen und Mails neu", async () => {
    const { fixture } = await renderShell();
    const changes = commands.count("mail_changes");
    const lists = commands.count("folder_conversations");

    await commands.emit(MAIL_CHANGES_EVENT, null);
    await fixture.whenStable();

    expect(commands.count("mail_changes")).toBe(changes + 1);
    expect(commands.count("folder_conversations")).toBe(lists + 1);
  });

  it("wirkt in der Suche auf die einzelne Mail in ihrem Ordner", async () => {
    const hit = message({ id: "hit-1", folderId: "projects-id", subject: "Nordlicht" });
    commands.returns("search_messages", [hit]).returns("conversation_messages", [hit]);
    const { fixture } = await renderShell();
    const box = screen.getByRole("searchbox", { name: "Mails durchsuchen" }) as HTMLInputElement;
    box.value = "nordlicht";
    box.dispatchEvent(new Event("input"));
    await open("Nordlicht", fixture);

    expect(actionCalls(commands)).toEqual([
      {
        folderId: "projects-id",
        messageIds: ["hit-1"],
        wholeConversations: false,
        action: { action: "markRead" },
      },
    ]);
    // Die Treffer zeigen die Mail danach als gelesen.
    const row = screen.getAllByText("Nordlicht")[0].closest<HTMLElement>('[role="option"]')!;
    expect(row.classList.contains("unread")).toBe(false);
  });
});

describe("describeMailChange", () => {
  it("nennt Löschen und Archivieren statt des Zielordners", () => {
    expect(describeMailChange(mailChange({ folderRole: "deleteditems" }))).toBe("Löschen");
    expect(describeMailChange(mailChange({ folderRole: "archive" }))).toBe("Archivieren");
    expect(describeMailChange(mailChange({ folderName: null }))).toBe(
      "Verschieben nach „unbekannter Ordner“",
    );
    expect(describeMailChange(mailChange({ action: "delete" }))).toBe("Endgültig löschen");
    expect(describeMailChange(mailChange({ action: "unflag" }))).toBe("Kennzeichnung entfernen");
  });
});
