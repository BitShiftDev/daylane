import { DeferBlockBehavior, TestBed } from "@angular/core/testing";
import { fireEvent, render, screen, waitFor } from "@testing-library/angular";

import {
  ACCOUNT,
  FOLDERS,
  GOOGLE_ACCOUNT as GMAIL,
  MockCommands,
  conversation,
  detail,
  folder,
  label,
  message,
  settingsState,
  status,
} from "../../testing/mock-commands";
import { germanIn, inEnglish } from "../../testing/language";
import { MailDesk } from "../classic/mail-desk";
import { ArrivedStore } from "../lane/arrived-store";
import { FolderStore } from "../lane/folder-store";
import type { Layout } from "../settings/settings-api";
import { SettingsStore } from "../settings/settings-store";
import { Workspace } from "../workspace/workspace";
import type { MailAction, MessageSummary } from "./mail-api";
import { MailListEntry, MailStore } from "./mail-store";

const GMAIL_FOLDERS = [
  folder({ id: "INBOX", name: "Posteingang", role: "inbox" }),
  folder({ id: "DRAFT", name: "Entwürfe", role: "drafts" }),
  folder({ id: "SENT", name: "Gesendet", role: "sentitems" }),
  folder({ id: "#archive", name: "Archiv", role: "archive" }),
  folder({ id: "SPAM", name: "Spam", role: "junkemail" }),
  folder({ id: "TRASH", name: "Papierkorb", role: "deleteditems" }),
];
const TRASH_NOTE = "Gelöschte Mails entfernt Gmail nach 30 Tagen von selbst.";
const READ_ONLY = "Entwürfe von Gmail bleiben dabei, wie sie sind.";

const mail = (id: string, folderId: string, change: Partial<MessageSummary> = {}) =>
  message({
    accountId: GMAIL.id,
    id,
    folderId,
    conversationId: `c-${id}`,
    subject: `Betreff ${id}`,
    isRead: true,
    ...change,
  });

describe.each<Layout>(["classic", "lane"])("Mails bei Gmail ändern (%s)", (layout) => {
  let commands: MockCommands;
  /** Was der Kern zeigt; Aktionen ändern es. */
  let mails: MessageSummary[];

  const of = (id: string) => mails.find((m) => m.id === id)!;
  const inFolder = (folderId: unknown) => mails.filter((m) => m.folderId === folderId);
  const inLabel = (labelId: unknown) =>
    mails.filter(
      (m) => m.labels.includes(labelId as string) && !["SPAM", "TRASH"].includes(m.folderId),
    );

  function apply({ messageIds, action }: Record<string, unknown>): number {
    const change = ((a: MailAction): Partial<MessageSummary> => {
      switch (a.action) {
        case "markRead":
        case "markUnread":
          return { isRead: a.action === "markRead" };
        case "flag":
        case "unflag":
          return { isFlagged: a.action === "flag" };
        case "archive":
          return { folderId: "#archive" };
        case "delete":
          return { folderId: "TRASH" };
        case "move":
          return { folderId: a.folderId };
        case "label":
          throw new Error("Labels prüft label-actions.spec.ts");
      }
    })(action as MailAction);
    const ids = messageIds as string[];
    mails = mails.map((m) => (ids.includes(m.id) ? { ...m, ...change } : m));
    return ids.length;
  }

  beforeEach(() => {
    localStorage.clear();
    mails = [];
    commands = new MockCommands()
      .returns("auth_status", status({ accounts: [GMAIL] }))
      .returns("settings", settingsState({ general: { layout, introSeen: true } }))
      .handles("mail_folders", (_, id) => (id === GMAIL.id ? GMAIL_FOLDERS : FOLDERS))
      .returns("mail_labels", [label("Label_1", "Verein")])
      .handles("folder_conversations", ({ folderId }) => inFolder(folderId).map((m) => conversation(m)))
      .handles("folder_messages", ({ folderId }) => inFolder(folderId))
      .handles("label_conversations", ({ labelId }) => inLabel(labelId).map((m) => conversation(m)))
      .handles("joint_conversations", () =>
        mails.filter((m) => ["INBOX", ACCOUNT.id].includes(m.folderId)).map((m) => conversation(m)),
      )
      .handles("search_messages", () => mails)
      .handles("apply_mail_action", apply)
      .returns("message_detail", detail({ body: { contentType: "html", content: "<p>Text</p>" } }))
      .returns("sync_mail", { foldersChanged: 0, messagesChanged: 0 })
      .returns("sync_folder", 0)
      .returns("drafts", [])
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
  });

  afterEach(() => {
    commands.clear();
    localStorage.clear();
  });

  async function open(folderId: string) {
    const { fixture } = await render(Workspace, {
      deferBlockBehavior: DeferBlockBehavior.Playthrough,
    });
    await TestBed.inject(SettingsStore).load();
    await fixture.whenStable();
    if (layout === "lane") {
      TestBed.inject(FolderStore).show(folderId);
    } else {
      await TestBed.inject(MailStore).selectFolder(folderId);
    }
    await fixture.whenStable();
    return fixture;
  }
  type Fixture = Awaited<ReturnType<typeof open>>;

  const rows = () =>
    [...document.querySelectorAll<HTMLElement>("[data-key]")].map(
      (el) => /Betreff ([\w-]+)/.exec(el.textContent!)?.[1],
    );
  const row = (id: string) =>
    [...document.querySelectorAll<HTMLElement>("[data-key]")].find((el) =>
      el.textContent!.includes(`Betreff ${id}`),
    )!;
  async function read(id: string, fixture: Fixture) {
    await waitFor(() => expect(row(id)).toBeTruthy());
    row(id).click();
    await fixture.whenStable();
  }
  async function press(key: string, fixture: Fixture, init?: KeyboardEventInit) {
    fireEvent.keyDown(document.body, { key, ...init });
    await fixture.whenStable();
  }
  const store = () => (layout === "lane" ? TestBed.inject(FolderStore) : TestBed.inject(MailDesk));
  const act = (entries: MailListEntry[], action: MailAction) =>
    layout === "lane"
      ? TestBed.inject(FolderStore).apply(entries, action)
      : TestBed.inject(MailDesk).act(entries, action, { advance: false });
  async function undo(fixture: Fixture) {
    await waitFor(() => expect(store().undoStep()).not.toBeNull());
    await store().undo();
    await fixture.whenStable();
  }
  const button = (name: RegExp) => screen.queryByRole("button", { name });
  /** Ordner und Labels, in die sich die offene Mail verschieben lässt. */
  async function targets(fixture: Fixture): Promise<string[]> {
    await press("v", fixture);
    if (layout === "lane") {
      const select = document.querySelector<HTMLSelectElement>("app-lane-mail-actions select")!;
      return [...select.options].slice(1).map((o) => o.textContent!.trim());
    }
    await waitFor(() => expect(document.querySelector(".menu.open")).toBeTruthy());
    return [...document.querySelectorAll(".menu.open [role=menuitem]")].map((el) =>
      el.textContent!.trim(),
    );
  }
  const actions = () => commands.calls.filter((c) => c.cmd === "apply_mail_action");

  it("bietet im Papierkorb kein Löschen an und sagt, warum", async () => {
    mails = [mail("weg", "TRASH"), mail("bleibt", "TRASH")];
    const fixture = await open("TRASH");
    expect(await screen.findByText(TRASH_NOTE)).toBeTruthy();
    await read("weg", fixture);
    expect(button(/löschen/i)).toBeNull();
    await press("Delete", fixture);
    expect(actions()).toEqual([]);
    expect(button(/löschen/i), "keine Rückfrage").toBeNull();

    expect(await targets(fixture)).toEqual(["Posteingang", "Archiv", "Spam", "Verein"]);
    await press("Escape", fixture);
    await act(TestBed.inject(MailStore).listEntries()!.slice(0, 1), {
      action: "move",
      folderId: "INBOX",
    });
    await fixture.whenStable();
    await waitFor(() => expect(rows()).toEqual(["bleibt"]));
    expect(of("weg").folderId).toBe("INBOX");
  });

  it("löscht aus Treffern der Suche nur, was noch nicht im Papierkorb liegt", async () => {
    mails = [mail("weg", "TRASH"), mail("neu", "INBOX"), mail("gesendet", "SENT")];
    const fixture = await open("INBOX");
    TestBed.inject(MailStore).searchNow("Betreff");
    await waitFor(() => expect(rows()).toHaveLength(3));
    const entries = TestBed.inject(MailStore).listEntries()!;
    await act(entries, { action: "delete" });
    await fixture.whenStable();
    expect(actions().map((c) => c.args["messageIds"])).toEqual([["neu"], ["gesendet"]]);

    // Jede kommt dorthin zurück, wo sie lag.
    await undo(fixture);
    expect([of("neu").folderId, of("gesendet").folderId]).toEqual(["INBOX", "SENT"]);
    expect(of("weg").folderId).toBe("TRASH");
  });

  it("archiviert Gesendetes nicht, löscht es aber und holt es zurück", async () => {
    mails = [mail("gesendet", "SENT")];
    const fixture = await open("SENT");
    await read("gesendet", fixture);
    expect(button(/^Archivieren/)).toBeNull();
    await press("e", fixture);
    expect(actions()).toEqual([]);
    expect(await targets(fixture)).toEqual(["Posteingang", "Spam", "Papierkorb", "Verein"]);
    await press("Escape", fixture);

    button(/^Löschen/)!.click();
    await fixture.whenStable();
    await waitFor(() => expect(rows()).toEqual([]));
    expect(of("gesendet").folderId).toBe("TRASH");
    await undo(fixture);
    await waitFor(() => expect(rows()).toEqual(["gesendet"]));
    expect(actions().at(-1)!.args).toMatchObject({
      messageIds: ["gesendet"],
      action: { action: "move", folderId: "SENT" },
    });
  });

  it("verschiebt weder nach „Gesendet“ noch zu den Entwürfen", async () => {
    mails = [mail("neu", "INBOX")];
    const fixture = await open("INBOX");
    await read("neu", fixture);
    expect(await targets(fixture)).toEqual(["Archiv", "Spam", "Papierkorb", "Verein"]);
    if (layout === "classic") {
      const desk = TestBed.inject(MailDesk);
      desk.startDrag(TestBed.inject(MailStore).listEntries()!);
      expect([...desk.dropTargets()!]).toEqual(["#archive", "SPAM", "TRASH", "Label_1"]);
      desk.endDrag();
    }
  });

  it("lässt Entwürfe, wie sie sind, auch neben anderen Mails", async () => {
    mails = [mail("entwurf", "DRAFT", { isRead: false }), mail("neu", "INBOX")];
    const fixture = await open("DRAFT");
    await waitFor(() => expect(rows()).toEqual(["entwurf"]));
    row("entwurf").focus();
    // „Löschen“ fragt erst, siehe draft-deletion.spec.ts.
    for (const key of ["e", "Insert", "q", "u", "v"]) {
      await press(key, fixture);
    }
    expect(button(/Archivieren|Verschieben|ennzeichnen/)).toBeNull();
    expect(actions()).toEqual([]);

    TestBed.inject(MailStore).searchNow("Betreff");
    await waitFor(() => expect(rows()).toHaveLength(2));
    if (layout === "lane") {
      const { selection } = TestBed.inject(FolderStore);
      TestBed.inject(MailStore).listEntries()!.forEach((e) => selection.toggle(e.key));
    } else {
      fireEvent.click(row("entwurf"), { ctrlKey: true });
      fireEvent.click(row("neu"), { ctrlKey: true });
    }
    await fixture.whenStable();
    expect(await screen.findByText(READ_ONLY)).toBeTruthy();
    await press("Insert", fixture);
    await waitFor(() => expect(actions().map((c) => c.args["messageIds"])).toEqual([["neu"]]));
  });

  it("behält Archiviertes in der Ansicht eines Labels und nimmt Gelöschtes heraus", async () => {
    mails = ["a", "b", "c"].map((id) => mail(id, "INBOX", { labels: ["Label_1"] }));
    const fixture = await open("Label_1");
    await read("a", fixture);
    await press("e", fixture);
    await waitFor(() => expect(of("a").folderId).toBe("#archive"));
    await fixture.whenStable();
    expect(TestBed.inject(MailStore).selectedEntry()?.latest.id).toBe("a");
    await waitFor(() => expect(button(/^Archivieren/)).toBeNull());
    await undo(fixture);
    expect(of("a").folderId).toBe("INBOX");

    await press("Delete", fixture);
    await waitFor(() => expect(of("a").folderId).toBe("TRASH"));
    await fixture.whenStable();
    expect(TestBed.inject(MailStore).selectedEntry()?.latest.id).not.toBe("a");
    if (layout === "lane") {
      expect(rows()).toEqual(["b", "c"]);
    }
    expect(TestBed.inject(MailStore).listEntries()!.map((e) => e.latest.id)).toEqual(["b", "c"]);
  });

  it("nimmt auch gelesen, markiert und archiviert zurück", async () => {
    mails = [mail("neu", "INBOX", { isRead: false })];
    const fixture = await open("INBOX");
    const entries = () => TestBed.inject(MailStore).listEntries()!;
    await waitFor(() => expect(entries()).toHaveLength(1));
    const before = of("neu");
    for (const action of ["markRead", "flag", "archive"] as const) {
      await act(entries(), { action });
      await fixture.whenStable();
      expect(of("neu"), action).not.toEqual(before);
      await undo(fixture);
      await waitFor(() => expect(entries()).toHaveLength(1));
      expect(of("neu"), action).toEqual(before);
    }
  });

  if (layout === "lane") {
    it("erledigt und plant ein", async () => {
      mails = [mail("neu", "INBOX"), mail("plan", "INBOX")];
      commands.returns("plan_mail", null);
      const { fixture } = await render(Workspace, {
        deferBlockBehavior: DeferBlockBehavior.Playthrough,
      });
      await TestBed.inject(SettingsStore).load();
      await fixture.whenStable();
      const arrived = TestBed.inject(ArrivedStore);
      await waitFor(() => expect(arrived.entries()).toHaveLength(2));
      await arrived.done(arrived.entries()!.filter((e) => e.latest.id === "neu"));
      expect(of("neu").folderId).toBe("#archive");
      await arrived.undo();
      expect(of("neu").folderId).toBe("INBOX");

      await arrived.plan("plan", new Date("2027-01-04T09:00:00Z"));
      expect(commands.count("plan_mail")).toBe(1);
      expect(arrived.undoStep()).not.toBeNull();
    });
  }

  describe("auf Englisch", () => {
    inEnglish();

    it("steht der Hinweis zum Papierkorb da", async () => {
      await open("TRASH");
      const note = await screen.findByText(/^Gmail removes deleted messages/);
      expect(germanIn(note)).toEqual([]);
    });
  });
});
