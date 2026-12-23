import { DeferBlockBehavior, TestBed } from "@angular/core/testing";
import { render, screen, waitFor, within } from "@testing-library/angular";

import {
  ACCOUNT,
  FOLDERS,
  MockCommands,
  conversation,
  folder,
  settingsState,
  status,
} from "../../testing/mock-commands";
import type { MailRule } from "../rules/rules-api";
import { FolderStore } from "../lane/folder-store";
import type { Layout } from "../settings/settings-api";
import { SettingsStore } from "../settings/settings-store";
import { Workspace } from "../workspace/workspace";
import type { FolderSummary, OutboxItem } from "./mail-api";
import { SendUndo } from "./send-undo";

function rule(id: string, name: string, folderId: string, enabled = true): MailRule {
  return {
    id,
    name,
    enabled,
    definition: {
      version: 1,
      when: { type: "attachments", present: true },
      actions: [{ action: "move", folderId }],
      stop: false,
    },
    problem: null,
  };
}

describe.each<Layout>(["classic", "lane"])("Ordner ändern (%s)", (layout) => {
  let commands: MockCommands;
  let folders: FolderSummary[];

  beforeEach(() => {
    localStorage.clear();
    folders = [
      ...FOLDERS,
      folder({ id: "trash-id", name: "Gelöschte Elemente", role: "deleteditems" }),
      folder({ id: "old-id", parentId: "trash-id", name: "Alt", role: null, totalCount: 1 }),
      folder({ id: "bills-id", name: "Belege", role: null, totalCount: 4 }),
      folder({ id: "bills-26", parentId: "bills-id", name: "2026", role: null, totalCount: 8 }),
    ];
    commands = new MockCommands()
      .returns("auth_status", status({ accounts: [ACCOUNT] }))
      .returns("settings", settingsState({ general: { layout } }))
      .handles("mail_folders", () => folders)
      .returns("folder_conversations", [conversation()])
      .returns("folder_messages", [])
      .returns("sync_mail", { foldersChanged: 0, messagesChanged: 0 })
      .returns("sync_folder", 0)
      .returns("outbox_items", [])
      .returns("mail_changes", [])
      .returns("mail_plans", [])
      .returns("arrived_state", { since: "2026-12-01T00:00:00Z", doneFolderId: null, senders: [] })
      .returns("sync_calendar", { calendarsChanged: 0, eventsChanged: 0 })
      .returns("calendars", [])
      .returns("calendar_events", {
        events: [],
        syncedFrom: "2026-09-01T00:00:00Z",
        syncedUntil: "2028-01-01T00:00:00Z",
      })
      .returns("calendar_changes", []);
  });

  afterEach(() => {
    commands.clear();
    localStorage.clear();
  });

  async function open() {
    const { fixture } = await render(Workspace, {
      deferBlockBehavior: DeferBlockBehavior.Playthrough,
    });
    await TestBed.inject(SettingsStore).load();
    await fixture.whenStable();
    if (layout === "lane") {
      TestBed.inject(FolderStore).show("inbox-id");
      await fixture.whenStable();
    }
    await screen.findByRole("navigation", { name: "Ordner" });
    return fixture;
  }

  const menuButton = (name: string) =>
    screen.queryByRole("button", { name: `Aktionen für ${name}` });

  async function choose(name: string, entry: string) {
    menuButton(name)!.click();
    const item = await waitFor(() =>
      within(screen.getByRole("menu", { name: `Aktionen für ${name}` })).getByRole("menuitem", {
        name: entry,
      }),
    );
    item.click();
    return screen.findByRole("dialog");
  }

  const args = (cmd: string) => commands.calls.filter((c) => c.cmd === cmd).map((c) => c.args);

  it("legt einen Ordner an und liest die Liste neu", async () => {
    commands.handles("create_mail_folder", ({ name }) => {
      folders = [...folders, folder({ id: "new", name: name as string, role: null })];
      return "new";
    });
    const fixture = await open();
    screen.getByRole("button", { name: "Neuer Ordner …" }).click();
    const dialog = await screen.findByRole("dialog", { name: "Neuer Ordner" });
    const input = within(dialog).getByLabelText<HTMLInputElement>("Name");
    input.value = "Rechnungen";
    within(dialog).getByRole("button", { name: "Anlegen" }).click();
    await fixture.whenStable();

    expect(args("create_mail_folder")).toEqual([{ parentId: null, name: "Rechnungen" }]);
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(screen.getByRole("button", { name: "Rechnungen" })).toBeTruthy();
  });

  it("zeigt einen neuen Unterordner auch unter einem zugeklappten Ordner", async () => {
    commands.handles("create_mail_folder", ({ name }) => {
      folders = [
        ...folders,
        folder({ id: "new", parentId: "archive-id", name: name as string, role: null }),
      ];
      return "new";
    });
    const fixture = await open();
    screen.getByRole("button", { name: "Zuklappen: Archiv" }).click();
    const dialog = await choose("Archiv", "Unterordner anlegen …");
    within(dialog).getByLabelText<HTMLInputElement>("Name").value = "2025";
    within(dialog).getByRole("button", { name: "Anlegen" }).click();
    await fixture.whenStable();

    expect(args("create_mail_folder")).toEqual([{ parentId: "archive-id", name: "2025" }]);
    expect(screen.getByRole("button", { name: "2025" })).toBeTruthy();
  });

  it("lässt das Fenster mit einer Meldung offen, wenn der Name vergeben ist", async () => {
    commands.fails("rename_mail_folder", { kind: "invalid", message: "Name vergeben." });
    const fixture = await open();
    const dialog = await choose("Newsletter", "Umbenennen …");
    const input = within(dialog).getByLabelText<HTMLInputElement>("Name");
    expect(input.value).toBe("Newsletter");
    input.value = "Belege";
    within(dialog).getByRole("button", { name: "Umbenennen" }).click();
    await fixture.whenStable();

    expect(args("rename_mail_folder")).toEqual([{ folderId: "news-id", name: "Belege" }]);
    expect(within(dialog).getByRole("alert").textContent).toContain("Name vergeben.");
    expect(input.value).toBe("Belege");
  });

  it("nennt vor dem Löschen die Regeln und holt den Ordner zurück", async () => {
    commands
      .returns("mail_rules", [
        rule("r1", "Rechnungen ablegen", "bills-26"),
        rule("r2", "Ausgeschaltet", "bills-id", false),
        rule("r3", "Anderswohin", "news-id"),
      ])
      .returns("trash_mail_folder", { name: "Belege", parentId: null })
      .returns("restore_mail_folder", null);
    const fixture = await open();
    const dialog = await choose("Belege", "Löschen …");
    await fixture.whenStable();

    expect(dialog.textContent).toContain("mit 12 Mails und 1 Unterordner");
    expect(within(dialog).getAllByRole("listitem").map((li) => li.textContent)).toEqual([
      "Rechnungen ablegen",
    ]);
    const read = commands.count("mail_rules");
    within(dialog).getByRole("button", { name: "Löschen" }).click();
    await fixture.whenStable();
    expect(args("trash_mail_folder")).toEqual([{ folderId: "bills-id" }]);
    expect(commands.count("mail_rules")).toBeGreaterThan(read);

    screen.getByText("Ordner „Belege“ gelöscht");
    screen.getByRole("button", { name: "Rückgängig" }).click();
    await fixture.whenStable();
    expect(args("restore_mail_folder")).toEqual([
      { folderId: "bills-id", parentId: null, name: "Belege" },
    ]);
    expect(screen.queryByText("Ordner „Belege“ gelöscht")).toBeNull();
  });

  it("nimmt mit dem Kürzel den Ordner zurück, nicht die Mail davor", async () => {
    commands
      .returns("mail_rules", [])
      .returns("trash_mail_folder", { name: "Belege", parentId: null })
      .returns("restore_mail_folder", null);
    const fixture = await open();
    const nextAttemptAt = new Date(Date.now() + 60_000).toISOString();
    const item = { id: "out-1", subject: "Angebot", nextAttemptAt } as OutboxItem;
    TestBed.inject(SendUndo).offer(ACCOUNT.id, item, false);
    const dialog = await choose("Belege", "Löschen …");
    await fixture.whenStable();
    within(dialog).getByRole("button", { name: "Löschen" }).click();
    await screen.findByText("Ordner „Belege“ gelöscht");
    await fixture.whenStable();

    document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "z", bubbles: true }));
    await fixture.whenStable();
    expect(commands.count("restore_mail_folder")).toBe(1);
    expect(commands.count("recall_outbox_item")).toBe(0);
    TestBed.inject(SendUndo).dismiss();
  });

  it("löscht endgültig nur, was in „Gelöschte Elemente“ liegt", async () => {
    commands.returns("delete_mail_folder", null);
    const fixture = await open();
    const dialog = await choose("Alt", "Endgültig löschen …");
    await fixture.whenStable();
    expect(dialog.textContent).toContain("nicht rückgängig");
    within(dialog).getByRole("button", { name: "Endgültig löschen" }).click();
    await fixture.whenStable();

    expect(args("delete_mail_folder")).toEqual([{ folderId: "old-id" }]);
    expect(screen.queryByRole("button", { name: "Rückgängig" })).toBeNull();
  });

  it("bietet an Standardordnern kein Umbenennen und Löschen an", async () => {
    await open();
    expect(menuButton("Gelöschte Elemente")).toBeNull();
    menuButton("Posteingang")!.click();
    const menu = await screen.findByRole("menu", { name: "Aktionen für Posteingang" });
    expect(within(menu).getAllByRole("menuitem").map((i) => i.textContent!.trim())).toEqual([
      "Unterordner anlegen …",
    ]);
  });
});
