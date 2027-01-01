import { DeferBlockBehavior, TestBed } from "@angular/core/testing";
import type { Editor } from "@tiptap/core";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/angular";

import {
  ACCOUNT,
  GOOGLE_ACCOUNT,
  MockCommands,
  detail,
  folder,
  message,
  settingsState,
  status,
} from "../../testing/mock-commands";
import type { SignedInAccount } from "../account/account-api";
import { FolderStore } from "../lane/folder-store";
import type { Layout } from "../settings/settings-api";
import { SettingsStore } from "../settings/settings-store";
import { Workspace } from "../workspace/workspace";
import { ComposeStore } from "./compose-store";
import type { DraftItem, MessageSummary } from "./mail-api";
import { MailActionsStore } from "./mail-actions-store";
import { MailStore } from "./mail-store";

const GMAIL: SignedInAccount = {
  ...GOOGLE_ACCOUNT,
  capabilities: { ...GOOGLE_ACCOUNT.capabilities, sends: true },
};
const QUESTION = /Diesen Entwurf endgültig löschen\?/;

/** Hier begonnen und schon beim Anbieter; seine Mail dort heißt „hochgeladen“. */
const LOCAL: DraftItem = {
  id: "d-1",
  kind: "new",
  subject: "Hier begonnen",
  to: [],
  preview: "",
  updatedAt: "2026-12-06T12:00:00Z",
  remoteDraftId: "hochgeladen",
  hasAttachments: false,
  lastError: null,
};

describe.each<Layout>(["classic", "lane"])("Entwürfe aus der Liste löschen (%s)", (layout) => {
  let commands: MockCommands;
  let mails: MessageSummary[];
  let drafts: DraftItem[];

  async function open(account: SignedInAccount) {
    const draft = (id: string, subject: string) =>
      message({ accountId: account.id, id, folderId: "DRAFT", subject, isRead: true, conversationId: "c" });
    mails = [
      draft("browser", "Im Browser begonnen"),
      draft("hochgeladen", "Hier begonnen"),
      message({ accountId: account.id, id: "mail", folderId: "INBOX", subject: "Eine Mail" }),
    ];
    drafts = [LOCAL];
    commands = new MockCommands()
      .returns("auth_status", status({ accounts: [account] }))
      .returns("settings", settingsState({ general: { layout, introSeen: true } }))
      .returns("mail_folders", [
        folder({ id: "INBOX", name: "Posteingang", role: "inbox" }),
        folder({ id: "DRAFT", name: "Entwürfe", role: "drafts" }),
        folder({ id: "TRASH", name: "Papierkorb", role: "deleteditems" }),
      ])
      .returns("mail_labels", [])
      .returns("folder_conversations", [])
      .handles("folder_messages", ({ folderId }) => mails.filter((m) => m.folderId === folderId))
      .handles("search_messages", () => mails)
      .handles("drafts", () => drafts)
      .handles("discard_outbox_item", ({ id }) => {
        const gone = drafts.find((d) => d.id === id);
        drafts = drafts.filter((d) => d !== gone);
        mails = mails.filter((m) => m.id !== gone?.remoteDraftId);
        return null;
      })
      .handles("apply_mail_action", ({ messageIds }) => {
        mails = mails.filter((m) => !(messageIds as string[]).includes(m.id));
        return 1;
      })
      .returns("message_detail", detail())
      .returns("sync_mail", { foldersChanged: 0, messagesChanged: 0 })
      .returns("sync_folder", 0)
      .returns("outbox_items", [])
      .returns("pending_changes", [])
      .returns("mail_plans", [])
      .returns("arrived_state", { since: "2026-12-01T00:00:00Z", doneFolderId: null, senders: [] })
      .returns("sync_calendar", { calendarsChanged: 0, eventsChanged: 0 })
      .returns("calendars", [])
      .returns("calendar_events", {
        events: [],
        syncedFrom: "2026-09-01T00:00:00Z",
        syncedUntil: "2028-01-01T00:00:00Z",
      });
    const { fixture } = await render(Workspace, {
      deferBlockBehavior: DeferBlockBehavior.Playthrough,
    });
    await TestBed.inject(SettingsStore).load();
    await fixture.whenStable();
    if (layout === "lane") {
      TestBed.inject(FolderStore).show("DRAFT");
    } else {
      await TestBed.inject(MailStore).selectFolder("DRAFT");
    }
    await waitFor(() => expect(rows()).toEqual(["draft:d-1", "browser"]));
    await fixture.whenStable();
    return fixture;
  }

  afterEach(() => {
    commands.clear();
    localStorage.clear();
  });

  const row = (key: string) => document.querySelector<HTMLElement>(`[data-key="${key}"]`)!;
  const rows = () =>
    [...document.querySelectorAll<HTMLElement>("[data-key]")].map((r) => r.dataset["key"]);
  const removed = () =>
    commands.calls
      .filter((c) => ["discard_outbox_item", "apply_mail_action"].includes(c.cmd))
      .map(({ cmd, args }) => (cmd === "apply_mail_action" ? args["messageIds"] : args["id"]));
  const confirm = () => screen.findByRole("group", { name: "Endgültig löschen bestätigen" });

  async function pressDelete(key: string): Promise<void> {
    row(key).focus();
    fireEvent.keyDown(row(key), { key: "Delete" });
  }

  it("fragt vorher und löscht einen im Browser begonnenen", async () => {
    const fixture = await open(GMAIL);
    await pressDelete("browser");
    expect((await confirm()).textContent).toMatch(QUESTION);
    await waitFor(() => expect(document.activeElement?.textContent?.trim()).toBe("Endgültig löschen"));
    screen.getByRole("button", { name: "Abbrechen" }).click();
    await fixture.whenStable();
    expect(screen.queryByText(QUESTION)).toBeNull();
    expect(document.activeElement).toBe(row("browser"));
    expect(removed()).toEqual([]);

    await pressDelete("browser");
    within(await confirm()).getByRole("button", { name: "Endgültig löschen" }).click();
    await waitFor(() => expect(rows()).toEqual(["draft:d-1"]));
    expect(removed()).toEqual([["browser"]]);
    await fixture.whenStable();
    await waitFor(() => expect(document.activeElement).toBe(row("draft:d-1")));
    // Zurückholen lässt er sich nicht.
    expect(screen.queryByRole("button", { name: "Rückgängig" })).toBeNull();
    expect(screen.queryByText(QUESTION)).toBeNull();
  });

  it("löscht einen hier begonnenen samt seinem Stand beim Anbieter", async () => {
    await open(GMAIL);
    await pressDelete("draft:d-1");
    within(await confirm()).getByRole("button", { name: "Endgültig löschen" }).click();
    await waitFor(() => expect(rows()).toEqual(["browser"]));
    expect(removed()).toEqual(["d-1"]);
  });

  it("löscht mehrere gewählte nach einer Frage", async () => {
    const fixture = await open(GMAIL);
    if (layout === "classic") {
      for (const key of ["draft:d-1", "browser"]) {
        TestBed.inject(MailStore).checkedKeys.update((keys) => new Set([...keys, key]));
      }
    } else {
      screen.getAllByRole("checkbox").forEach((box) => box.click());
    }
    await fixture.whenStable();
    expect(screen.queryByRole("button", { name: /Kennzeichnen|Verschieben|Archivieren|^Mehr/ })).toBeNull();
    (await screen.findByRole("button", { name: "Endgültig löschen" })).click();
    const question = await confirm();
    expect(question.textContent).toContain("Die 2 gewählten Einträge endgültig löschen?");
    within(question).getByRole("button", { name: "Endgültig löschen" }).click();
    await waitFor(() => expect(removed()).toEqual(["d-1", ["browser"]]));
    await waitFor(() => expect(rows()).toEqual([]));
  });

  it("bietet einem Treffer der Suche nur das Löschen an", async () => {
    const fixture = await open(GMAIL);
    TestBed.inject(MailStore).searchNow("begonnen");
    await waitFor(() => expect(rows()).toContain("mail"));
    row("browser").click();
    await fixture.whenStable();
    expect(screen.queryByRole("button", { name: /Kennzeichnen|Verschieben|Archivieren/ })).toBeNull();
    (await screen.findByRole("button", { name: "Endgültig löschen" })).click();
    const question = await confirm();
    expect(question.textContent).toMatch(QUESTION);
    within(question).getByRole("button", { name: "Endgültig löschen" }).click();
    await waitFor(() => expect(removed()).toEqual([["browser"]]));
    await waitFor(() => expect(rows()).not.toContain("browser"));
  });

  it.each(["new", "reply"] as const)("schützt den Entwurf im offenen Formular (%s)", async (kind) => {
    const fixture = await open(GMAIL);
    const compose = TestBed.inject(ComposeStore);
    // Der Kern legt ihn erst mit dem Speichern an.
    commands.handles("save_draft", () => {
      drafts = [LOCAL, { ...LOCAL, id: "neu", remoteDraftId: "hochgeladen-neu" }];
      mails = [...mails, { ...mails[0], id: "hochgeladen-neu", subject: "Gerade begonnen" }];
      return "neu";
    });
    if (kind === "new") {
      compose.openNew();
    } else {
      compose.openFor("reply", mails.find((m) => m.id === "mail")!, null);
    }
    const text = await screen.findByRole("textbox", { name: "Text der Mail" });
    (text as HTMLElement & { editor: Editor }).editor.commands.insertContent("Hallo");
    await screen.findByText("Entwurf gespeichert", {}, { timeout: 3000 });
    compose.notifyDraftsChanged();
    const store = TestBed.inject(MailStore);
    const listed = (key: string) => (store.listEntries() ?? []).filter((e) => e.key === key);
    const deletable = (key: string) => TestBed.inject(MailActionsStore).canDelete(listed(key));
    await waitFor(() => expect(listed("draft:neu")).toHaveLength(1));
    await fixture.whenStable();

    expect(deletable("draft:neu")).toBe(false);
    expect(deletable("draft:d-1")).toBe(true);
    expect(deletable("browser")).toBe(true);
    if (layout === "classic") {
      // Die Zeitspur zeigt neben dem Formular keine Liste.
      expect(row("draft:neu").querySelector(".quick")).toBeNull();
      expect(row("draft:d-1").querySelector(".quick")).not.toBeNull();
      await pressDelete("draft:neu");
      await fixture.whenStable();
      expect(screen.queryByText(QUESTION)).toBeNull();
    }

    // In der Suche steht sein Stand beim Anbieter, ohne dass man ihn erkennt.
    store.searchNow("begonnen");
    await waitFor(() => expect(listed("hochgeladen-neu")).toHaveLength(1));
    expect(deletable("hochgeladen-neu")).toBe(false);
    expect(removed()).toEqual([]);

    compose.close();
    store.clearSearch();
    await waitFor(() => expect(rows()).toContain("draft:neu"));
    expect(deletable("draft:neu")).toBe(true);
  });

  it("ändert bei anderen Anbietern nichts", async () => {
    const fixture = await open(ACCOUNT);
    await pressDelete("browser");
    await fixture.whenStable();
    expect(screen.queryByText(QUESTION)).toBeNull();
    expect(screen.queryAllByRole("checkbox")).toEqual([]);
    expect(removed()).toEqual([]);
  });
});
