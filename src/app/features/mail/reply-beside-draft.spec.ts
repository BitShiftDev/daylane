import { DeferBlockBehavior, TestBed } from "@angular/core/testing";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/angular";

import {
  ACCOUNT,
  MAIL_ACCOUNT,
  MockCommands,
  conversation,
  detail,
  folder,
  message,
  settingsState,
  status,
} from "../../testing/mock-commands";
import { FolderStore } from "../lane/folder-store";
import type { Layout } from "../settings/settings-api";
import { SettingsStore } from "../settings/settings-store";
import { Workspace } from "../workspace/workspace";
import { ComposeStore } from "./compose-store";

const FOLDERS = [
  folder(),
  folder({ id: "projects-id", name: "Projekte", role: null }),
  folder({ id: "drafts-id", name: "Entwürfe", role: "drafts" }),
];

/** Wer fragt, eine ältere Antwort und darunter der angefangene Entwurf. */
function thread(accountId: string, folderId: string) {
  const mail = (id: string, at: string, overrides = {}) =>
    message({ accountId, id, folderId, isRead: true, receivedAt: `2026-12-07T${at}:00Z`, ...overrides });
  return [
    mail("first", "08:00", { fromName: "Carla Diaz" }),
    mail("question", "09:00", { subject: "Wann passt es?" }),
    mail("draft", "10:00", { folderId: "drafts-id", subject: "", fromName: "Alex Neumann" }),
  ];
}

describe.each([
  ["classic", "inbox-id", "microsoft", ACCOUNT],
  ["classic", "inbox-id", "imap", MAIL_ACCOUNT],
  ["lane", "inbox-id", "microsoft", ACCOUNT],
  ["lane", "inbox-id", "imap", MAIL_ACCOUNT],
  ["lane", "projects-id", "microsoft", ACCOUNT],
] as const)("Antworten neben einem Entwurf (%s, %s, %s)", (layout: Layout, folderId, _, account) => {
  let commands: MockCommands;

  beforeEach(() => {
    localStorage.clear();
    const mails = thread(account.id, folderId);
    commands = new MockCommands()
      .returns("auth_status", status({ accounts: [account] }))
      .returns("settings", settingsState({ general: { layout, introSeen: true } }))
      .returns("mail_folders", FOLDERS)
      .handles("folder_conversations", (args) =>
        args["folderId"] === folderId ? [conversation(mails[1], { messageCount: 3 })] : [],
      )
      .returns("conversation_messages", mails)
      .returns("message_detail", detail())
      .returns("sync_mail", { foldersChanged: 0, messagesChanged: 0 })
      .returns("sync_folder", 0)
      .returns("drafts", [])
      .returns("outbox_items", [])
      .returns("pending_changes", [])
      .returns("mail_plans", [])
      .returns("arrived_state", { since: "2026-12-01T00:00:00Z", doneFolderId: null, senders: [] })
      .returns("calendars", [])
      .returns("sync_calendar", { calendarsChanged: 0, eventsChanged: 0 })
      .returns("calendar_events", {
        events: [],
        syncedFrom: "2026-09-01T00:00:00Z",
        syncedUntil: "2028-01-01T00:00:00Z",
      })
      .returns("print_mail", true);
  });

  afterEach(() => {
    commands.clear();
    localStorage.clear();
  });

  async function read() {
    const { fixture } = await render(Workspace, {
      deferBlockBehavior: DeferBlockBehavior.Playthrough,
    });
    await TestBed.inject(SettingsStore).load();
    await fixture.whenStable();
    if (folderId !== "inbox-id") {
      TestBed.inject(FolderStore).show(folderId);
    }
    const row = () => document.querySelector<HTMLElement>("[data-key]");
    await waitFor(() => expect(row()).toBeTruthy());
    row()!.click();
    await fixture.whenStable();
    await waitFor(() => expect(shown()).toHaveLength(3));
    return fixture;
  }
  const shown = () => [...document.querySelectorAll<HTMLElement>("app-thread-message")];
  const answered = () => TestBed.inject(ComposeStore).draft()?.sourceMessageId;

  it.each([
    ["r", {}],
    ["R", { shiftKey: true }],
    ["F", { shiftKey: true }],
  ])("meint mit %s die neueste Mail, nicht den Entwurf darunter", async (key, init) => {
    const fixture = await read();
    fireEvent.keyDown(document.body, { key, ...init });
    await fixture.whenStable();
    await waitFor(() => expect(answered()).toBe("question"));
  });

  it("zeigt beide offen und am Entwurf keine Antwort", async () => {
    await read();
    expect(shown().map((m) => m.classList.contains("expanded"))).toEqual([false, true, true]);
    expect(screen.getByRole("heading", { name: "Wann passt es?" })).toBeTruthy();
    const offered = within(shown()[2]).getAllByRole("button").map((b) => b.textContent!.trim());
    expect(offered).toContain("Drucken");
    expect(offered).not.toContain("Antworten");
    // In der klassischen Oberfläche steht es in der Leiste darüber.
    const inMail = within(shown()[1]).queryByRole("button", { name: "Antworten" });
    expect(inMail === null).toBe(layout === "classic");
  });

  it("druckt die neueste Mail", async () => {
    const fixture = await read();
    fireEvent.keyDown(document.body, { key: "p", ctrlKey: true });
    await fixture.whenStable();
    await waitFor(() => expect(commands.count("print_mail")).toBe(1));
    const printed = commands.calls.find((c) => c.cmd === "print_mail")!;
    expect(JSON.stringify(printed.args)).toContain("Wann passt es?");
  });
});
