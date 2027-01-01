import { DeferBlockBehavior, TestBed } from "@angular/core/testing";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/angular";

import { germanIn, inEnglish } from "../../testing/language";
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
import { FolderStore } from "../lane/folder-store";
import type { Layout } from "../settings/settings-api";
import { SettingsStore } from "../settings/settings-store";
import { Workspace } from "../workspace/workspace";
import { moveTargets } from "./folder-tree";
import type { LabelSummary, MessageSummary } from "./mail-api";
import { MailStore } from "./mail-store";

const LOADING_OLDER = "Ältere Mails werden noch geladen …";

describe.each<Layout>(["classic", "lane"])("Labels in der Ordnerleiste (%s)", (layout) => {
  let commands: MockCommands;
  let labels: LabelSummary[];
  let mails: MessageSummary[];

  const mail = (id: string, subject: string, overrides: Partial<MessageSummary> = {}) =>
    message({
      accountId: GMAIL.id,
      id,
      conversationId: `t-${id}`,
      folderId: "INBOX",
      isRead: true,
      subject,
      ...overrides,
    });

  beforeEach(() => {
    localStorage.clear();
    labels = [
      label("L-alt", "Ablage", { sidebar: "hide" }),
      label("L-rechnung", "Rechnungen", { sidebar: "showIfUnread" }),
      label("L-verein", "Verein", { unreadCount: 2, backgroundColor: "#16a765" }),
      label("L-chor", "Verein/Chor"),
    ];
    mails = [
      mail("g-1", "Probe am Donnerstag", { labels: ["L-verein", "L-chor"] }),
      mail("g-2", "Noten", { folderId: "#archive", labels: ["L-chor"] }),
      mail("g-3", "Ohne Label"),
    ];
    const labeled = (id: unknown) => mails.filter((m) => m.labels.includes(String(id)));
    commands = new MockCommands()
      .returns("auth_status", status({ accounts: [GMAIL] }))
      .returns("settings", settingsState({ general: { layout, introSeen: true } }))
      .handles("mail_labels", () => labels)
      .handles("mail_folders", (_, id) =>
        id === GMAIL.id
          ? [
              folder({ id: "INBOX", totalCount: 2 }),
              folder({ id: "#archive", name: "Archiv", role: "archive" }),
              folder({ id: "TRASH", name: "Gelöschte Elemente", role: "deleteditems" }),
            ]
          : FOLDERS,
      )
      .handles("folder_conversations", ({ folderId }) =>
        mails.filter((m) => m.folderId === folderId).map((m) => conversation(m)),
      )
      .handles("folder_messages", ({ folderId }) => mails.filter((m) => m.folderId === folderId))
      .handles("label_conversations", ({ labelId }) =>
        labeled(labelId).map((m) => conversation(m, { labels: m.labels })),
      )
      .handles("label_messages", ({ labelId }) => labeled(labelId))
      .returns("joint_conversations", [])
      .returns("search_messages", [])
      .returns("suggest_recipients", [])
      .returns("conversation_messages", [])
      .returns("message_detail", detail())
      .returns("message_attachments", [])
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

  async function open() {
    const { fixture } = await render(Workspace, {
      deferBlockBehavior: DeferBlockBehavior.Playthrough,
    });
    await TestBed.inject(SettingsStore).load();
    await fixture.whenStable();
    if (layout === "lane") {
      TestBed.inject(FolderStore).show();
      await fixture.whenStable();
    }
    await waitFor(() => expect(document.querySelector("app-folder-list")).toBeTruthy());
    return fixture;
  }
  type Fixture = Awaited<ReturnType<typeof open>>;

  const list = () => document.querySelector<HTMLElement>("app-label-list")!;
  const labelRows = () => [...list().querySelectorAll<HTMLElement>(".folder")];
  /** Die Zeilen der Labels mit ihrer Zahl, das geöffnete mit `>`. */
  const shown = () =>
    labelRows().map((el) => {
      const mark = el.getAttribute("aria-current") ? "> " : "";
      const unread = el.querySelector(".unread")?.firstChild?.textContent?.trim();
      return mark + el.querySelector(".name")!.textContent + (unread ? ` ${unread}` : "");
    });
  const subjects = () =>
    [...document.querySelectorAll("[data-key]")].map(
      (el) => mails.find((m) => el.textContent.includes(m.subject!))!.subject,
    );
  const title = () => document.querySelector("#folder-title")!.textContent.trim();
  const store = () => TestBed.inject(MailStore);

  async function pick(name: string, fixture: Fixture) {
    await waitFor(() => expect(list().querySelector(`[title="${name}"]`)).toBeTruthy());
    list().querySelector<HTMLElement>(`[title="${name}"]`)!.click();
    await fixture.whenStable();
  }
  const synced = async (fixture: Fixture, messagesChanged = 0) => {
    await commands.emit("mail-synced", { foldersChanged: 0, messagesChanged }, GMAIL.id);
    await fixture.whenStable();
  };
  const syncedFolders = () =>
    commands.calls.filter((c) => c.cmd === "sync_folder").map((c) => c.args["folderId"]);

  it("stehen unter den Ordnern, ausgeblendete nicht", async () => {
    await open();
    await waitFor(() => expect(shown()).toEqual(["Verein 2", "Chor"]));
    expect(within(list()).getByRole("heading").textContent).toBe("Labels");
    const swatch = list().querySelector<HTMLElement>(".swatch")!;
    expect(swatch.style.background).toBe("rgb(22, 167, 101)");
    const folders = document.querySelector("app-folder-list")!;
    expect(folders.textContent).not.toContain("Verein");
    expect(folders.compareDocumentPosition(list())).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
  });

  it("nehmen ohne eigenes Label keinen Platz ein", async () => {
    labels = [];
    await open();
    expect(list().textContent).toBe("");
    expect(list().children).toHaveLength(0);
  });

  it("zeigen ihre Mails aus allen Ordnern, ohne das eigene Schild", async () => {
    const fixture = await open();
    await pick("Verein/Chor", fixture);
    await waitFor(() => expect(subjects()).toEqual(["Probe am Donnerstag", "Noten"]));
    expect(title()).toBe("Verein/Chor");
    expect(shown()).toEqual(["Verein 2", "> Chor"]);
    expect(document.querySelectorAll("app-folder-list [aria-current]")).toHaveLength(0);
    expect(syncedFolders().at(-1)).toBe("L-chor");
    const tags = [...document.querySelectorAll("[data-key] .label")].map((el) => el.textContent);
    expect(tags).toEqual(["Verein"]);

    store().setThreaded(false);
    await fixture.whenStable();
    await waitFor(() => expect(commands.count("label_messages")).toBeGreaterThan(0));
    expect(subjects()).toEqual(["Probe am Donnerstag", "Noten"]);
    // Auch „Aktualisieren“ gilt dem Label.
    const before = syncedFolders().length;
    await store().syncAll();
    expect(syncedFolders().slice(before)).toEqual(["L-chor"]);
  });

  it("klappen zu und für ein geöffnetes Label wieder auf", async () => {
    const fixture = await open();
    await waitFor(() => expect(shown()).toEqual(["Verein 2", "Chor"]));
    within(list()).getByRole("button", { name: "Zuklappen: Verein" }).click();
    await fixture.whenStable();
    expect(shown()).toEqual(["Verein 2"]);
    // Ein Abruf ändert daran nichts.
    await synced(fixture);
    expect(shown()).toEqual(["Verein 2"]);

    TestBed.inject(MailStore).openFolder("L-chor", GMAIL.id);
    await fixture.whenStable();
    expect(shown()).toEqual(["Verein 2", "> Chor"]);
    // Wer danach wieder zuklappt, will das so.
    within(list()).getByRole("button", { name: "Zuklappen: Verein" }).click();
    await synced(fixture, 1);
    expect(shown()).toEqual(["Verein 2"]);
  });

  it("erscheinen und verschwinden mit ihren ungelesenen Mails, außer es ist geöffnet", async () => {
    const fixture = await open();
    await waitFor(() => expect(shown()).toEqual(["Verein 2", "Chor"]));
    const bills = (unreadCount: number) => {
      labels = labels.map((l) => (l.id === "L-rechnung" ? { ...l, unreadCount } : l));
    };
    bills(1);
    await synced(fixture, 1);
    await waitFor(() => expect(shown()).toEqual(["Rechnungen 1", "Verein 2", "Chor"]));

    await pick("Rechnungen", fixture);
    bills(0);
    store().refresh();
    await fixture.whenStable();
    await waitFor(() => expect(shown()).toEqual(["> Rechnungen", "Verein 2", "Chor"]));
    await pick("Verein", fixture);
    await waitFor(() => expect(shown()).toEqual(["> Verein 2", "Chor"]));
  });

  it("sagen, solange noch Mails fehlen, und gelten bis dahin nicht als leer", async () => {
    labels = [label("L-reise", "Reise", { olderMissing: true })];
    const sync = commands.waits("sync_folder");
    const fixture = await open();
    await pick("Reise", fixture);
    expect(await screen.findByText("Mails werden abgerufen …")).toBeTruthy();

    mails = [mail("g-9", "Fahrkarten", { folderId: "#archive", labels: ["L-reise"] })];
    sync.resolve(1);
    await fixture.whenStable();
    await waitFor(() => expect(subjects()).toEqual(["Fahrkarten"]));
    expect(screen.queryAllByText(LOADING_OLDER)).not.toHaveLength(0);

    // Der letzte Abschnitt bringt keine Mail mehr.
    labels = [label("L-reise", "Reise")];
    await synced(fixture);
    await waitFor(() => expect(screen.queryAllByText(LOADING_OLDER)).toHaveLength(0));
  });

  it("sagen, wenn es keine Mails gibt, auch wenn der Abruf nichts brachte", async () => {
    labels = [label("L-leer", "Leer", { olderMissing: true })];
    const fixture = await open();
    commands.handles("sync_folder", () => {
      labels = [label("L-leer", "Leer")];
      return 0;
    });
    await pick("Leer", fixture);
    expect(await screen.findByText("Keine Mails mit diesem Label")).toBeTruthy();
  });

  it("bleiben unter neuem Namen offen; gelöscht geht es zum Posteingang", async () => {
    const fixture = await open();
    await pick("Verein/Chor", fixture);
    labels = [label("L-chor", "Singen")];
    await synced(fixture);
    await waitFor(() => expect(title()).toBe("Singen"));
    expect(shown()).toEqual(["> Singen"]);

    labels = [];
    await synced(fixture);
    await waitFor(() => expect(title()).toBe("Posteingang"));
    await waitFor(() => expect(subjects()).toEqual(["Probe am Donnerstag", "Ohne Label"]));
    expect(list().textContent).toBe("");
  });

  it("verschwindet auch ein Label, dessen Löschung erst beim Öffnen auffällt", async () => {
    const fixture = await open();
    await waitFor(() => expect(shown()).toEqual(["Verein 2", "Chor"]));
    commands.fails("sync_folder", { kind: "other", message: "Das Label gibt es nicht mehr." });
    labels = labels.filter((l) => l.id !== "L-chor");
    await pick("Verein/Chor", fixture);
    await waitFor(() => expect(title()).toBe("Posteingang"));
    expect(shown()).toEqual(["Verein 2"]);
    expect(screen.getByText(/Das Label gibt es nicht mehr/)).toBeTruthy();
  });

  it("öffnen sich über das Schild an der offenen Mail, in der Liste nicht", async () => {
    const fixture = await open();
    await waitFor(() => expect(subjects()).toContain("Probe am Donnerstag"));
    const row = document.querySelector<HTMLElement>("[data-key]")!;
    expect(row.querySelector("app-mail-labels button")).toBeNull();
    row.click();
    await fixture.whenStable();
    (await screen.findByRole("button", { name: "Label Verein/Chor öffnen" })).click();
    await fixture.whenStable();
    await waitFor(() => expect(subjects()).toEqual(["Probe am Donnerstag", "Noten"]));
    expect(title()).toBe("Verein/Chor");
    expect(store().selectedKey()).toBeNull();
  });

  it("sind im Suchfeld alle zu finden, auch ausgeblendete", async () => {
    const fixture = await open();
    fireEvent.keyDown(document.body, { key: "k", ctrlKey: true });
    await fixture.whenStable();
    const field = await screen.findByRole("combobox", { name: /Personen und Befehle/ });
    fireEvent.input(field, { target: { value: "ablage" } });
    await fixture.whenStable();
    const found = await screen.findByRole("option", { name: "Ablage" });
    found.click();
    await fixture.whenStable();
    await waitFor(() => expect(title()).toBe("Ablage"));
    expect(shown()).toEqual(["> Ablage", "Verein 2", "Chor"]);
  });

  it("sind weder Ziel zum Verschieben noch Ordner, und keine Taste ändert etwas", async () => {
    const fixture = await open();
    await pick("Verein", fixture);
    const ids = labels.map((l) => l.id);
    expect(store().folderList().some((f) => ids.includes(f.id))).toBe(false);
    const targets = moveTargets(store().folderList(), null).map((t) => t.id);
    expect(targets.filter((id) => ids.includes(id))).toEqual([]);
    expect(list().querySelector("app-folder-menu, [draggable]")).toBeNull();
    // Ein eigenes Menü hätte das des Browsers verhindert.
    expect(fireEvent.contextMenu(labelRows()[0])).toBe(true);

    const before = commands.calls.length;
    for (const key of ["e", "Delete", "Insert", "q", "u", "v", "r", "n", "1", "F2"]) {
      fireEvent.keyDown(labelRows()[0], { key });
      await fixture.whenStable();
    }
    const reads = ["mail_labels", "message_detail", "message_attachments", "conversation_messages"];
    const asked = commands.calls.slice(before).filter((c) => !reads.includes(c.cmd));
    expect(asked.map((c) => c.cmd)).toEqual([]);
  });

  it("führen unter „Alle Konten“ in ihr eigenes Konto", async () => {
    commands
      .returns("auth_status", status({ accounts: [ACCOUNT, GMAIL] }))
      .returns("settings", settingsState({ general: { layout, introSeen: true, allAccounts: true } }))
      .returns("joint_conversations", [conversation(mails[0], { labels: mails[0].labels })]);
    const { fixture } = await render(Workspace, {
      deferBlockBehavior: DeferBlockBehavior.Playthrough,
    });
    await TestBed.inject(SettingsStore).load();
    await fixture.whenStable();
    await waitFor(() => expect(subjects()).toEqual(["Probe am Donnerstag"]));
    expect(document.querySelector("app-label-list")).toBeNull();
    document.querySelector<HTMLElement>("[data-key]")!.click();
    await fixture.whenStable();
    (await screen.findByRole("button", { name: "Label Verein/Chor öffnen" })).click();
    await fixture.whenStable();
    await waitFor(() => expect(title()).toBe("Verein/Chor"));
    await waitFor(() => expect(subjects()).toEqual(["Probe am Donnerstag", "Noten"]));
    expect(shown()).toEqual(["Verein 2", "> Chor"]);
  });

  it("gibt es bei einem Konto von Microsoft nicht", async () => {
    commands.returns("auth_status", status({ accounts: [ACCOUNT] }));
    const fixture = await open();
    store().refresh();
    await fixture.whenStable();
    expect(list().children).toHaveLength(0);
    expect(commands.count("mail_labels")).toBe(0);
  });

  describe("auf Englisch", () => {
    inEnglish();

    it("steht nichts auf Deutsch", async () => {
      labels = [label("L-a", "A", { unreadCount: 1 }), label("L-b", "A/B")];
      const fixture = await open();
      await pick("A", fixture);
      await waitFor(() => expect(shown()).toEqual(["> A 1", "B"]));
      expect(germanIn(list())).toEqual([]);
      expect(within(list()).getByRole("button", { name: /^Collapse/ })).toBeTruthy();
    });
  });
});
