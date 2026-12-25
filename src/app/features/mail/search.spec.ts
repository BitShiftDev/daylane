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
import { MailShell } from "./mail-shell";

async function renderShell() {
  const result = await render(MailShell);
  await screen.findByRole("navigation", { name: "Ordner" });
  await result.fixture.whenStable();
  return result;
}

function search(text: string): void {
  const box = screen.getByRole("searchbox", { name: "Mails durchsuchen" }) as HTMLInputElement;
  box.value = text;
  box.dispatchEvent(new Event("input"));
}

const LOCAL_HIT = message({
  id: "hit-1",
  folderId: "projects-id",
  subject: "Abschlussbericht Nordlicht",
  fromName: "Anna Berger",
});
const SERVER_HIT = message({
  id: "hit-2",
  folderId: "archive-id",
  subject: "Nordlicht: Rechnung",
  fromName: "Buchhaltung",
});

describe("Suche", () => {
  let commands: MockCommands;

  beforeEach(() => {
    localStorage.clear();
    commands = new MockCommands()
      .returns("auth_status", status({ accounts: [ACCOUNT] }))
      .returns("mail_folders", FOLDERS)
      .returns("folder_conversations", [conversation()])
      .returns("sync_folder", 0)
      .returns("sync_mail", { foldersChanged: 0, messagesChanged: 0 })
      .returns("message_detail", detail())
      .returns("outbox_items", [])
      .returns("pending_changes", [])
      .returns("apply_mail_action", 1)
      .returns("conversation_messages", [LOCAL_HIT]);
  });

  afterEach(() => commands.clear());

  it("zeigt erst lokale Treffer, dann die des Anbieters, mit Ordner", async () => {
    let answerServer!: (hits: unknown) => void;
    commands.handles("search_messages", (args) =>
      args["includeServer"]
        ? new Promise((resolve) => (answerServer = resolve))
        : [LOCAL_HIT],
    );
    const { fixture } = await renderShell();

    search("nordlicht");
    await screen.findByRole("heading", { name: "Suche: „nordlicht“" });
    expect(await screen.findByText("Abschlussbericht Nordlicht")).toBeTruthy();
    expect(within(screen.getByRole("region", { name: /Suche/ })).getByRole("status").textContent).toContain("suche auch beim Anbieter");
    expect(
      commands.calls.filter((c) => c.cmd === "search_messages").map((c) => c.args),
    ).toEqual([
      { query: "nordlicht", includeServer: false },
      { query: "nordlicht", includeServer: true },
    ]);

    answerServer([SERVER_HIT, LOCAL_HIT]);
    expect(await screen.findByText("Buchhaltung")).toBeTruthy();
    await fixture.whenStable();
    expect(screen.getByText("Projekte", { selector: ".folder" })).toBeTruthy();
    expect(screen.getByText("Archiv", { selector: ".folder" })).toBeTruthy();
    expect(within(screen.getByRole("region", { name: /Suche/ })).getByRole("status").textContent).toContain("2 Treffer in allen Ordnern");
  });

  it("meldet erst nach der Antwort des Anbieters „Keine Treffer“ und zeigt Dayli nur einmal", async () => {
    let answerServer!: (hits: unknown) => void;
    commands.handles("search_messages", (args) =>
      args["includeServer"] ? new Promise((resolve) => (answerServer = resolve)) : [],
    );
    const { container } = await renderShell();
    const mascots = () =>
      [...container.querySelectorAll("img[src*=mascot]")].map((img) => img.getAttribute("src"));
    expect(mascots()).toEqual(["assets/mascot/dayli-schaut.svg"]);

    search("nichts");
    expect(await screen.findByText("Noch keine Treffer")).toBeTruthy();
    expect(mascots()).toEqual(["assets/mascot/dayli-denkt-animiert.svg"]);

    answerServer([]);
    expect(await screen.findByText("Keine Treffer")).toBeTruthy();
    expect(mascots()).toEqual(["assets/mascot/dayli-staunt.svg"]);
  });

  it("öffnet einen Treffer aus Sicht seines Ordners", async () => {
    commands.returns("search_messages", [LOCAL_HIT]);
    const { fixture } = await renderShell();

    search("nordlicht");
    (await screen.findByText("Abschlussbericht Nordlicht")).closest<HTMLElement>('[role="option"]')!.click();
    await fixture.whenStable();

    const reader = screen.getByRole("region", { name: "Lesebereich" });
    expect(within(reader).getByRole("heading").textContent).toBe("Abschlussbericht Nordlicht");
  });

  it("sucht offline nur lokal und sagt das", async () => {
    commands.handles("search_messages", (args) =>
      args["includeServer"]
        ? Promise.reject({ kind: "network", message: "offline" })
        : [LOCAL_HIT],
    );
    const { fixture } = await renderShell();

    search("nordlicht");
    await screen.findByText("Abschlussbericht Nordlicht");
    await fixture.whenStable();

    expect(within(screen.getByRole("region", { name: /Suche/ })).getByRole("status").textContent).toContain("Nur lokal gesucht");
    expect(screen.getByText("Abschlussbericht Nordlicht")).toBeTruthy();
  });

  it("beendet die Suche mit Escape und zeigt wieder den Ordner", async () => {
    commands.returns("search_messages", []);
    const { fixture } = await renderShell();
    search("nichts");
    expect(await screen.findByText("Keine Treffer")).toBeTruthy();

    screen
      .getByRole("searchbox", { name: "Mails durchsuchen" })
      .dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
    await fixture.whenStable();

    expect(screen.getByRole("heading", { name: "Posteingang" })).toBeTruthy();
    expect(await screen.findByText("Anna Berger")).toBeTruthy();
  });
});
