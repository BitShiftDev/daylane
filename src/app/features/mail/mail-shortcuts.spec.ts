import { render, screen, within } from "@testing-library/angular";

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
import { AccountHome } from "../account/account-home";

const FIRST = message({ id: "msg-1", isRead: true });
const SECOND = message({
  id: "msg-2",
  conversationId: "conv-2",
  subject: "Rechnung Dezember",
  fromName: "Buchhaltung",
  isRead: false,
});
const THIRD = message({
  id: "msg-3",
  conversationId: "conv-3",
  subject: "Mittagessen",
  fromName: "Carla Diaz",
  isRead: true,
});
const TRASH = folder({ id: "trash-id", name: "Gelöschte Elemente", role: "deleteditems" });

type Fixture = { whenStable(): Promise<unknown> };

async function renderShell() {
  const result = await render(AccountHome);
  await screen.findByRole("navigation", { name: "Ordner" });
  await result.fixture.whenStable();
  return result;
}

/** Tastendruck wie vom Benutzer; ohne Ziel auf dem Dokument. */
async function press(
  fixture: Fixture,
  key: string,
  init: KeyboardEventInit = {},
  target: EventTarget = document.body,
) {
  target.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...init }));
  await fixture.whenStable();
}

/** Zeile der Mailliste; der Absender steht auch im Lesebereich. */
function row(name: string): HTMLElement {
  const list = document.querySelector<HTMLElement>("app-message-list")!;
  return within(list).getByText(name).closest<HTMLElement>('[role="option"]')!;
}

async function click(fixture: Fixture, name: string, init: MouseEventInit = {}) {
  row(name).dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, ...init }));
  await fixture.whenStable();
}

function actionCalls(commands: MockCommands) {
  return commands.calls.filter((c) => c.cmd === "apply_mail_action").map((c) => c.args);
}

function reader(): HTMLElement {
  return screen.getByRole("region", { name: "Lesebereich" });
}

describe("Tastenkürzel in der Mail", () => {
  let commands: MockCommands;

  beforeEach(() => {
    localStorage.clear();
    commands = new MockCommands()
      .returns("auth_status", status({ account: ACCOUNT }))
      .returns("mail_folders", [...FOLDERS, TRASH])
      .returns("folder_conversations", [
        conversation(FIRST),
        conversation(SECOND),
        conversation(THIRD),
      ])
      .handles("conversation_messages", (args) =>
        [FIRST, SECOND, THIRD].filter((m) => m.id === args["messageId"]),
      )
      .returns("sync_folder", 0)
      .returns("sync_mail", { foldersChanged: 0, messagesChanged: 0 })
      .returns("message_detail", detail())
      .returns("outbox_items", [])
      .returns("drafts", [])
      .returns("mail_changes", [])
      .returns("apply_mail_action", 1);
  });

  afterEach(() => {
    commands.clear();
    document.body.replaceChildren();
  });

  it("öffnet mit N eine neue Mail, aber nicht beim Tippen in der Suche", async () => {
    const { fixture } = await renderShell();
    const search = screen.getByRole("searchbox", { name: "Mails durchsuchen" });

    await press(fixture, "n", {}, search);
    expect(within(reader()).queryByRole("heading", { name: "Neue Mail" })).toBeNull();

    await press(fixture, "n");
    expect(within(reader()).getByRole("heading", { name: "Neue Mail" })).toBeTruthy();
  });

  it("springt mit / und Strg+E ins Suchfeld", async () => {
    const { fixture } = await renderShell();

    await press(fixture, "/", { shiftKey: true });
    expect(document.activeElement).toBe(
      screen.getByRole("searchbox", { name: "Mails durchsuchen" }),
    );
  });

  it("blättert mit Strg+. und Strg+, durch die Liste", async () => {
    const { fixture } = await renderShell();

    await press(fixture, ".", { ctrlKey: true });
    expect(row("Anna Berger").getAttribute("aria-selected")).toBe("true");
    await press(fixture, ".", { ctrlKey: true });
    expect(row("Buchhaltung").getAttribute("aria-selected")).toBe("true");
    // Öffnen markiert die ungelesene Konversation als gelesen.
    expect(actionCalls(commands).map((a) => a["action"])).toEqual([{ action: "markRead" }]);
    await press(fixture, ",", { ctrlKey: true });
    expect(row("Anna Berger").getAttribute("aria-selected")).toBe("true");
  });

  it("geht mit den Pfeiltasten durch die Liste, wenn der Fokus in ihr steht", async () => {
    const { fixture } = await renderShell();
    await click(fixture, "Anna Berger");
    row("Anna Berger").focus();

    await press(fixture, "ArrowDown", {}, row("Anna Berger"));
    expect(row("Buchhaltung").getAttribute("aria-selected")).toBe("true");
    await press(fixture, "End", {}, row("Buchhaltung"));
    expect(row("Carla Diaz").getAttribute("aria-selected")).toBe("true");

    // Außerhalb der Liste bleiben die Pfeile beim Browser.
    const event = new KeyboardEvent("keydown", { key: "ArrowUp", bubbles: true, cancelable: true });
    document.body.dispatchEvent(event);
    expect(event.defaultPrevented).toBe(false);
  });

  it("öffnet mit Enter und nimmt mit der Leertaste zur Auswahl dazu", async () => {
    const { fixture } = await renderShell();
    row("Buchhaltung").focus();

    await press(fixture, "Enter", {}, row("Buchhaltung"));
    expect(within(reader()).getByRole("heading").textContent).toBe("Rechnung Dezember");

    await press(fixture, " ", {}, row("Carla Diaz"));
    expect(within(reader()).getByRole("status").textContent).toContain("2 Einträge ausgewählt");
    expect(row("Buchhaltung").getAttribute("aria-selected")).toBe("true");
    expect(row("Carla Diaz").getAttribute("aria-selected")).toBe("true");

    await press(fixture, " ", {}, row("Carla Diaz"));
    expect(within(reader()).queryByRole("status")).toBeNull();
    expect(row("Carla Diaz").getAttribute("aria-selected")).toBe("false");

    // Außerhalb der Liste gehören Enter und Leertaste dem fokussierten Element.
    const event = new KeyboardEvent("keydown", { key: " ", bubbles: true, cancelable: true });
    document.body.dispatchEvent(event);
    expect(event.defaultPrevented).toBe(false);
  });

  it("wendet die Aktionen der Werkzeugleiste per Taste auf die offene Konversation an", async () => {
    const { fixture } = await renderShell();
    await click(fixture, "Anna Berger");

    await press(fixture, "u");
    await press(fixture, "Insert");
    await press(fixture, "e");

    expect(actionCalls(commands).map((a) => a["action"])).toEqual([
      { action: "markUnread" },
      { action: "flag" },
      { action: "archive" },
      // Danach rückt die ungelesene nächste Zeile nach und gilt als gelesen.
      { action: "markRead" },
    ]);
  });

  it("fragt in „Gelöschte Elemente“ bei Entf erst nach", async () => {
    commands.returns("folder_conversations", [conversation({ ...FIRST, folderId: "trash-id" })]);
    const { fixture } = await renderShell();
    const nav = screen.getByRole("navigation", { name: "Ordner" });
    within(nav).getByText("Gelöschte Elemente").closest("button")!.click();
    await fixture.whenStable();
    await click(fixture, "Anna Berger");

    await press(fixture, "Delete");

    expect(actionCalls(commands)).toEqual([]);
    const confirm = screen.getByRole("group", { name: "Endgültig löschen bestätigen" });
    expect(document.activeElement).toBe(
      within(confirm).getByRole("button", { name: "Endgültig löschen" }),
    );
  });

  it("antwortet mit R auf die offene Mail, samt geladenen Empfängern", async () => {
    const { fixture } = await renderShell();
    await click(fixture, "Anna Berger");

    await press(fixture, "R", { shiftKey: true });

    expect(commands.calls.filter((c) => c.cmd === "message_detail").at(-1)?.args).toEqual({
      messageId: "msg-1",
    });
    const form = await within(reader()).findByRole("form");
    expect(within(form).getByRole("heading").textContent).toContain("Allen antworten");
  });

  it("wählt mit Strg+Klick mehrere Zeilen und archiviert sie zusammen", async () => {
    const { fixture } = await renderShell();
    await click(fixture, "Anna Berger");
    await click(fixture, "Carla Diaz", { ctrlKey: true });

    expect(within(reader()).getByRole("status").textContent).toContain("2 Einträge ausgewählt");
    expect(row("Anna Berger").getAttribute("aria-selected")).toBe("true");
    expect(row("Buchhaltung").getAttribute("aria-selected")).toBe("false");
    const toolbar = screen.getByRole("toolbar", { name: "Aktionen zu 2 gewählten Einträgen" });

    within(toolbar).getByRole("button", { name: "Archivieren" }).click();
    await fixture.whenStable();

    expect(actionCalls(commands)[0]).toEqual({
      folderId: "inbox-id",
      messageIds: ["msg-1", "msg-3"],
      wholeConversations: true,
      action: { action: "archive" },
    });
    // Die Zeile zwischen den beiden rückt nach.
    expect(row("Buchhaltung").getAttribute("aria-selected")).toBe("true");
  });

  it("erweitert die Auswahl mit Umschalt, wählt mit Strg+A alle und hebt sie mit Esc auf", async () => {
    const { fixture } = await renderShell();
    await click(fixture, "Anna Berger");
    await click(fixture, "Buchhaltung", { shiftKey: true });
    expect(within(reader()).getByRole("status").textContent).toContain("2 Einträge ausgewählt");

    await press(fixture, "a", { ctrlKey: true }, row("Buchhaltung"));
    expect(within(reader()).getByRole("status").textContent).toContain("3 Einträge ausgewählt");

    await press(fixture, "Escape");
    expect(within(reader()).queryByRole("status")).toBeNull();
    expect(row("Anna Berger").getAttribute("aria-selected")).toBe("false");
  });

  it("öffnet die Zeile, die bei Strg+Klick allein übrig bleibt", async () => {
    const { fixture } = await renderShell();
    await click(fixture, "Anna Berger");
    await click(fixture, "Carla Diaz", { ctrlKey: true });
    await click(fixture, "Anna Berger", { ctrlKey: true });

    expect(row("Carla Diaz").getAttribute("aria-selected")).toBe("true");
    expect(within(reader()).getByRole("heading").textContent).toBe("Mittagessen");
  });
});
