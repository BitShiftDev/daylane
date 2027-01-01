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
import type { SignedInAccount } from "../account/account-api";
import { MailDesk } from "../classic/mail-desk";
import { FolderStore } from "../lane/folder-store";
import type { Layout } from "../settings/settings-api";
import { SettingsStore } from "../settings/settings-store";
import { Workspace } from "../workspace/workspace";
import type { ConversationSummary, LabelAction, LabelSummary, MailAction, MessageSummary } from "./mail-api";
import { MailStore } from "./mail-store";

const OTHER_GMAIL: SignedInAccount = { ...GMAIL, id: "google-2", email: "lea@mail.example" };
const GMAIL_FOLDERS = [
  folder({ id: "INBOX", name: "Posteingang", role: "inbox" }),
  folder({ id: "DRAFT", name: "Entwürfe", role: "drafts" }),
  folder({ id: "SENT", name: "Gesendet", role: "sentitems" }),
  folder({ id: "#archive", name: "Archiv", role: "archive" }),
  folder({ id: "SPAM", name: "Spam", role: "junkemail" }),
  folder({ id: "TRASH", name: "Papierkorb", role: "deleteditems" }),
];
const [CLUB, CHOIR, TRAVEL, LIBRARY] = ["Label_1", "Label_2", "Label_3", "Label_4"];
const CLEARED = ["SPAM", "TRASH"];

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

describe.each<Layout>(["classic", "lane"])("Labels vergeben (%s)", (layout) => {
  // jsdom kennt zwar die Regel, die Popover verbirgt, kann aber keines öffnen.
  const shown = document.createElement("style");
  shown.textContent = "[popover] { display: block !important; }";
  beforeAll(() => document.head.append(shown));
  afterAll(() => shown.remove());

  let commands: MockCommands;
  /** Was der Kern zeigt, die neuesten zuletzt; Aktionen ändern es. */
  let mails: MessageSummary[];
  let labels: LabelSummary[];

  const of = (id: string) => mails.find((m) => m.id === id)!;
  const labelsOf = (...ids: string[]) => ids.map((id) => of(id).labels);

  const threadOf = (m: MessageSummary) =>
    mails.filter((o) => o.accountId === m.accountId && o.conversationId === m.conversationId);
  /** Je Konversation eine Zeile mit der neuesten passenden Mail. */
  const conversations = (fits: (m: MessageSummary) => boolean): ConversationSummary[] => {
    const newest = new Map(mails.filter(fits).map((m) => [`${m.accountId} ${m.conversationId}`, m]));
    return [...newest.values()].map((latest) => {
      const thread = threadOf(latest).filter((m) => !CLEARED.includes(m.folderId) || fits(m));
      return conversation(latest, {
        messageCount: thread.length,
        labels: [...new Set(thread.flatMap((m) => m.labels))],
        folderIds: [...new Set(thread.filter(fits).map((m) => m.folderId))],
      });
    });
  };
  const inLabel = (id: unknown) => (m: MessageSummary) =>
    m.labels.includes(String(id)) && ![...CLEARED, "DRAFT"].includes(m.folderId);

  /** Wie `mail_ops`: Ihren Platz wechselt nur, was auf der Liste steht, aus der die Aktion kommt. */
  function apply(args: Record<string, unknown>, accountId?: string): number {
    const { folderId, labelId, wholeConversations } = args;
    const listed = (m: MessageSummary) =>
      labelId === undefined ? m.folderId === folderId : inLabel(labelId)(m);
    const ids = args["messageIds"] as string[];
    const action = args["action"] as MailAction;
    const chosen = mails.filter((m) => m.accountId === accountId && ids.includes(m.id));
    const affected = new Set(
      wholeConversations
        ? chosen.flatMap(threadOf).filter((m) => m.folderId !== "DRAFT" && !CLEARED.includes(m.folderId))
        : [],
    );
    chosen.forEach((m) => affected.add(m));
    mails = mails.map((m) => {
      if (!affected.has(m)) {
        return m;
      }
      const moves = ids.includes(m.id) || listed(m);
      if ("folderId" in action && action.folderId === "DRAFT") {
        throw new Error("Zu den Entwürfen verschiebt Gmail nichts");
      }
      const to = (target: string | null) =>
        target === null || !moves || (target === "#archive" && m.folderId === "SENT")
          ? m.folderId
          : target;
      switch (action.action) {
        case "label":
          return {
            ...m,
            folderId: to(action.folderId),
            labels: [...new Set([...m.labels.filter((l) => !action.remove.includes(l)), ...action.add])].sort(),
          };
        case "move":
          return { ...m, folderId: to(action.folderId) };
        case "archive":
          return { ...m, folderId: to("#archive") };
        case "delete":
          return { ...m, folderId: to("TRASH") };
        default:
          throw new Error(`Unerwartet: ${action.action}`);
      }
    });
    return affected.size;
  }

  beforeEach(() => {
    localStorage.clear();
    mails = [];
    labels = [
      label(CLUB, "Verein"),
      label(CHOIR, "Verein/Chor"),
      label(TRAVEL, "Reisen"),
      label(LIBRARY, "Bücherei", { sidebar: "hide" }),
    ];
    commands = new MockCommands()
      .returns("auth_status", status({ accounts: [GMAIL] }))
      .returns("settings", settingsState({ general: { layout, introSeen: true } }))
      .handles("mail_folders", (_, id) => (id === ACCOUNT.id ? FOLDERS : GMAIL_FOLDERS))
      .handles("mail_labels", (_, id) =>
        labels.map((l) => ({
          ...l,
          name: id === OTHER_GMAIL.id ? `Lea ${l.name}` : l.name,
          unreadCount: mails.filter((m) => m.accountId === id && inLabel(l.id)(m) && !m.isRead).length,
        })),
      )
      .handles("folder_conversations", ({ folderId }, id) =>
        conversations((m) => m.accountId === id && m.folderId === folderId),
      )
      .handles("folder_messages", ({ folderId }, id) =>
        mails.filter((m) => m.accountId === id && m.folderId === folderId),
      )
      .handles("label_conversations", ({ labelId }) => conversations(inLabel(labelId)))
      .handles("label_messages", ({ labelId }) => mails.filter(inLabel(labelId)))
      .handles("conversation_messages", ({ folderId, messageId }, id) =>
        threadOf(mails.find((m) => m.accountId === id && m.id === messageId)!).filter(
          (m) => m.folderId === folderId || !CLEARED.includes(m.folderId),
        ),
      )
      .handles("joint_conversations", () =>
        conversations((m) => m.folderId === "INBOX" || m.accountId === ACCOUNT.id),
      )
      .handles("search_messages", () => mails)
      .handles("apply_mail_action", apply)
      .returns("message_detail", detail({ body: { contentType: "html", content: "<p>Text</p>" } }))
      .returns("sync_mail", { foldersChanged: 0, messagesChanged: 0 })
      .returns("sync_folder", 0)
      .returns("suggest_recipients", [])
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

  async function open(folderId = "INBOX", mailSettings: object = {}) {
    commands.returns(
      "settings",
      settingsState({ general: { layout, introSeen: true }, mail: mailSettings }),
    );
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

  const row = (id: string) =>
    [...document.querySelectorAll<HTMLElement>("[data-key]")].find((el) =>
      el.textContent!.includes(`Betreff ${id}`),
    )!;
  const rows = () => TestBed.inject(MailStore).listEntries()?.map((e) => e.latest.id);
  async function read(id: string, fixture: Fixture) {
    await waitFor(() => expect(row(id)).toBeTruthy());
    row(id).click();
    await fixture.whenStable();
    await waitFor(() => expect(document.querySelector("app-thread-message app-mail-body")).toBeTruthy());
  }
  async function select(ids: string[], fixture: Fixture) {
    await waitFor(() => ids.forEach((id) => expect(row(id)).toBeTruthy()));
    if (layout === "lane") {
      const { selection } = TestBed.inject(FolderStore);
      const entries = TestBed.inject(MailStore).listEntries()!;
      ids.forEach((id) => selection.toggle(entries.find((e) => e.latest.id === id)!.key));
    } else {
      ids.forEach((id) => fireEvent.click(row(id), { ctrlKey: true }));
    }
    await fixture.whenStable();
  }
  async function press(key: string, fixture: Fixture, target: Element = document.body) {
    fireEvent.keyDown(target, { key });
    await fixture.whenStable();
  }
  const store = () => (layout === "lane" ? TestBed.inject(FolderStore) : TestBed.inject(MailDesk));
  async function undo(fixture: Fixture) {
    await waitFor(() => expect(store().undoStep()).not.toBeNull());
    await store().undo();
    await fixture.whenStable();
  }

  const picker = () => document.querySelector<HTMLElement>("app-label-picker");
  const boxes = () =>
    within(picker()!)
      .getAllByRole("checkbox")
      .map((el) => `${el.getAttribute("aria-label")}: ${el.getAttribute("aria-checked")}`);
  const box = (name: string) => within(picker()!).getByRole("checkbox", { name });
  /** Öffnet die Auswahl mit der Taste und wartet, bis sie weiß, was die Mails tragen. */
  async function choose(fixture: Fixture) {
    await press("l", fixture);
    await waitFor(() => expect(picker()).toBeTruthy());
    await waitFor(() => expect(picker()!.querySelector(".row:enabled")).toBeTruthy());
  }
  async function toggle(name: string, fixture: Fixture) {
    box(name).click();
    await fixture.whenStable();
  }
  async function confirm(fixture: Fixture, name = "Übernehmen") {
    within(picker()!).getByRole("button", { name }).click();
    await fixture.whenStable();
    expect(picker()).toBeNull();
  }
  const actions = () =>
    commands.calls.filter((c) => c.cmd === "apply_mail_action").map((c) => c.args["action"] as LabelAction);

  async function moveTo(labelId: string, fixture: Fixture) {
    await press("v", fixture);
    if (layout === "lane") {
      const field = document.querySelector<HTMLSelectElement>("app-lane-mail-actions select")!;
      fireEvent.change(field, { target: { value: labelId } });
    } else {
      await waitFor(() => expect(document.querySelector(".menu.open")).toBeTruthy());
      const { name } = labels.find((l) => l.id === labelId)!;
      document.querySelector<HTMLElement>(`.menu.open [role=menuitem][title="${name}"]`)!.click();
    }
    await fixture.whenStable();
  }

  it("gelten allen Mails einer Konversation, auch wenn nur eine das Label trug", async () => {
    const same = { conversationId: "c", subject: "Betreff neu" };
    mails = [
      mail("erste", "#archive", { ...same, labels: [CLUB] }),
      mail("antwort", "SENT", same),
      mail("weg", "TRASH", same),
      mail("neu", "INBOX", same),
    ];
    const fixture = await open();
    await read("neu", fixture);
    await choose(fixture);
    expect(boxes()).toEqual(["Bücherei: false", "Reisen: false", "Verein: mixed", "Verein/Chor: false"]);

    await toggle("Verein", fixture);
    expect(box("Verein").getAttribute("aria-checked")).toBe("true");
    await confirm(fixture);
    await waitFor(() => expect(labelsOf("erste", "antwort", "neu")).toEqual([[CLUB], [CLUB], [CLUB]]));
    expect(of("weg").labels).toEqual([]);
    // „Rückgängig“ nimmt es nur denen, die es vorher nicht trugen.
    await undo(fixture);
    expect(labelsOf("erste", "antwort", "neu")).toEqual([[CLUB], [], []]);

    await choose(fixture);
    await toggle("Verein", fixture);
    await toggle("Verein", fixture);
    await confirm(fixture);
    await waitFor(() => expect(labelsOf("erste", "antwort", "neu")).toEqual([[], [], []]));
    await undo(fixture);
    expect(labelsOf("erste", "antwort", "neu")).toEqual([[CLUB], [], []]);
  });

  it("gelten ohne Konversationen nur der einen Mail", async () => {
    mails = [
      mail("alt", "INBOX", { conversationId: "c" }),
      mail("neu", "INBOX", { conversationId: "c" }),
    ];
    const fixture = await open("INBOX", { threaded: false });
    await read("neu", fixture);
    await choose(fixture);
    await toggle("Reisen", fixture);
    await confirm(fixture);
    await waitFor(() => expect(labelsOf("alt", "neu")).toEqual([[], [TRAVEL]]));
    await press("?", fixture);
    expect(screen.getByText(/^Labels geben/)).toBeTruthy();
  });

  it("bleiben mit „manche“ unverändert, solange niemand das Kästchen anfasst", async () => {
    mails = [
      mail("a", "INBOX", { labels: [CLUB, LIBRARY] }),
      mail("b", "INBOX", { labels: [LIBRARY] }),
    ];
    const fixture = await open();
    await select(["a", "b"], fixture);
    await choose(fixture);
    expect(boxes()).toEqual(["Bücherei: true", "Reisen: false", "Verein: mixed", "Verein/Chor: false"]);
    await confirm(fixture);
    expect(actions()).toEqual([]);

    await choose(fixture);
    await toggle("Reisen", fixture);
    await toggle("Bücherei", fixture);
    // Dreimal geklickt ist wie nicht angefasst.
    for (let n = 0; n < 3; n++) {
      await toggle("Verein", fixture);
    }
    expect(box("Verein").getAttribute("aria-checked")).toBe("mixed");
    await confirm(fixture);
    await waitFor(() => expect(labelsOf("a", "b")).toEqual([[CLUB, TRAVEL], [TRAVEL]]));
    expect(actions()).toEqual([{ action: "label", add: [TRAVEL], remove: [LIBRARY], folderId: null }]);
    await undo(fixture);
    expect(labelsOf("a", "b")).toEqual([[CLUB, LIBRARY], [LIBRARY]]);
  });

  it("gehen ganz mit der Tastatur", async () => {
    mails = [mail("neu", "INBOX")];
    const fixture = await open();
    await read("neu", fixture);
    await choose(fixture);
    const field = within(picker()!).getByRole("searchbox");
    await waitFor(() => expect(document.activeElement).toBe(field));
    // Kein Kürzel dahinter greift, solange die Auswahl offen ist.
    await press("e", fixture, field);
    expect(actions()).toEqual([]);

    fireEvent.input(field, { target: { value: "chor" } });
    await fixture.whenStable();
    expect(boxes()).toEqual(["Verein/Chor: false"]);
    expect(box("Verein/Chor").textContent).toContain("Verein/Chor");
    await press("Enter", fixture, field);
    expect((field as HTMLInputElement).value).toBe("");
    expect(box("Verein/Chor").getAttribute("aria-checked")).toBe("true");

    await press("ArrowDown", fixture, field);
    expect(document.activeElement).toBe(box("Bücherei"));
    await press("ArrowDown", fixture, box("Bücherei"));
    expect(document.activeElement).toBe(box("Reisen"));
    await press("End", fixture, box("Reisen"));
    expect(document.activeElement).toBe(box("Verein/Chor"));
    await press("Home", fixture, box("Verein/Chor"));
    await press("ArrowUp", fixture, box("Bücherei"));
    expect(document.activeElement).toBe(field);
    await press("Enter", fixture, field);
    expect(picker()).toBeNull();
    await waitFor(() => expect(of("neu").labels).toEqual([CHOIR]));

    await choose(fixture);
    await toggle("Reisen", fixture);
    await press("Escape", fixture, box("Reisen"));
    expect(picker()).toBeNull();
    expect(actions()).toHaveLength(1);
    // Zurück auf dem Knopf, nicht auf der Seite.
    expect(document.activeElement?.textContent?.trim()).toMatch(/^(Mehr|Labels …)$/);
  });

  it("nennen in der Auswahl, wenn nichts passt", async () => {
    mails = [mail("neu", "INBOX")];
    const fixture = await open();
    await read("neu", fixture);
    await choose(fixture);
    const field = within(picker()!).getByRole("searchbox");
    fireEvent.input(field, { target: { value: "gibt es nicht" } });
    await fixture.whenStable();
    expect(within(picker()!).getByText("Kein Label heißt so.")).toBeTruthy();
    await press("Enter", fixture, field);
    expect(picker()).toBeTruthy();
    expect(actions()).toEqual([]);
  });

  it("zeigen in der offenen Auswahl, was sich im Browser ändert", async () => {
    mails = [mail("neu", "INBOX")];
    const fixture = await open();
    await read("neu", fixture);
    await choose(fixture);
    await toggle("Reisen", fixture);
    await toggle("Verein/Chor", fixture);

    mails = mails.map((m) => ({ ...m, labels: [LIBRARY] }));
    labels = labels.filter((l) => l.id !== TRAVEL).map((l) => (l.id === CLUB ? { ...l, name: "Club" } : l));
    await commands.emit("mail-synced", { foldersChanged: 1, messagesChanged: 1 }, GMAIL.id);
    await fixture.whenStable();
    await waitFor(() => expect(boxes()).toEqual(["Bücherei: true", "Club: false", "Verein/Chor: true"]));
    await confirm(fixture);
    expect(actions()).toEqual([{ action: "label", add: [CHOIR], remove: [], folderId: null }]);
    await waitFor(() => expect(of("neu").labels).toEqual([CHOIR, LIBRARY]));
  });

  it("lassen sich an der offenen Mail entfernen und öffnen sich weiterhin", async () => {
    mails = [
      mail("alt", "#archive", { conversationId: "c", labels: [CLUB] }),
      mail("neu", "INBOX", { conversationId: "c", labels: [CLUB, TRAVEL] }),
    ];
    const fixture = await open();
    await read("neu", fixture);
    const remove = (name: string) =>
      screen.findByRole("button", { name: `Label ${name} von der Konversation entfernen` });
    (await remove("Verein")).click();
    await fixture.whenStable();
    await waitFor(() => expect(labelsOf("alt", "neu")).toEqual([[], [TRAVEL]]));
    await undo(fixture);
    expect(labelsOf("alt", "neu")).toEqual([[CLUB], [CLUB, TRAVEL]]);

    (await screen.findByRole("button", { name: "Label Reisen öffnen" })).click();
    await fixture.whenStable();
    expect(TestBed.inject(MailStore).openLabelId()).toBe(TRAVEL);
    await read("neu", fixture);
    // Aus der Ansicht des Labels verschwindet die Mail damit.
    (await remove("Reisen")).click();
    await fixture.whenStable();
    await waitFor(() => expect(rows()).toEqual([]));
    await undo(fixture);
    await waitFor(() => expect(rows()).toEqual(["neu"]));
  });

  it.each([
    ["INBOX", "#archive"],
    ["#archive", "#archive"],
    ["SENT", "SENT"],
    ["SPAM", "#archive"],
    ["TRASH", "#archive"],
  ])("verschieben aus %s in ein Label", async (from, to) => {
    mails = [mail("neu", from)];
    const fixture = await open(from);
    await read("neu", fixture);
    await moveTo(CHOIR, fixture);
    await waitFor(() => expect(of("neu")).toMatchObject({ folderId: to, labels: [CHOIR] }));
    await waitFor(() => expect(rows()).toEqual(from === to ? ["neu"] : []));
    expect(store().undoStep()?.text).toBe("„Betreff neu“ nach „Verein/Chor“ verschoben");
    await undo(fixture);
    expect(of("neu")).toMatchObject({ folderId: from, labels: [] });
    await waitFor(() => expect(rows()).toEqual(["neu"]));
  });

  it("verschieben aus einem anderen Label heraus", async () => {
    mails = [mail("neu", "INBOX", { labels: [CLUB, TRAVEL] })];
    const fixture = await open(CLUB);
    await read("neu", fixture);
    await moveTo(CHOIR, fixture);
    await waitFor(() => expect(of("neu")).toMatchObject({ folderId: "#archive", labels: [CHOIR, TRAVEL] }));
    await waitFor(() => expect(rows()).toEqual([]));
    await undo(fixture);
    expect(of("neu")).toMatchObject({ folderId: "INBOX", labels: [CLUB, TRAVEL] });
  });

  describe("in der Ansicht eines Labels, mit einem Entwurf unter der eigenen Antwort", () => {
    const places = () => mails.map((m) => `${m.id} ${m.folderId}`);
    const toolbarButton = (name: RegExp) => screen.queryByRole("button", { name });
    const before = ["frage INBOX", "ohne INBOX", "weg TRASH", "antwort SENT", "entwurf DRAFT"];

    async function openRow() {
      const same = { conversationId: "c", subject: "Betreff antwort" };
      mails = [
        mail("frage", "INBOX", { ...same, labels: [CLUB] }),
        mail("ohne", "INBOX", same),
        mail("weg", "TRASH", { ...same, labels: [CLUB] }),
        mail("antwort", "SENT", { ...same, labels: [CLUB] }),
        mail("entwurf", "DRAFT", { ...same, labels: [CLUB] }),
      ];
      const fixture = await open(CLUB);
      await read("antwort", fixture);
      expect(places()).toEqual(before);
      return fixture;
    }

    it("verschiebt alle, die es tragen", async () => {
      const fixture = await openRow();
      await moveTo(TRAVEL, fixture);
      await waitFor(() =>
        expect(places()).toEqual(["frage #archive", "ohne INBOX", "weg TRASH", "antwort SENT", "entwurf DRAFT"]),
      );
      expect(labelsOf("frage", "ohne", "weg", "antwort")).toEqual([[TRAVEL], [TRAVEL], [CLUB], [TRAVEL]]);
      // Der Entwurf trägt das Label weiter; allein ergibt er keine Zeile.
      await waitFor(() => expect(rows()).toEqual([]));
      await undo(fixture);
      expect(places()).toEqual(before);
      expect(labelsOf("frage", "ohne", "weg", "antwort")).toEqual([[CLUB], [], [CLUB], [CLUB]]);
    });

    it("archiviert sie, und die Antwort bleibt in „Gesendet“", async () => {
      const fixture = await openRow();
      if (layout === "classic") {
        expect(toolbarButton(/^Archivieren/)).toBeTruthy();
      }
      await press("e", fixture);
      await waitFor(() =>
        expect(places()).toEqual(["frage #archive", "ohne INBOX", "weg TRASH", "antwort SENT", "entwurf DRAFT"]),
      );
      // Jetzt liegt alles dort, wohin „Archivieren“ es legt.
      await waitFor(() => expect(toolbarButton(/^Archivieren/)).toBeNull());
      await undo(fixture);
      expect(places()).toEqual(before);
      expect(commands.calls.filter((c) => c.cmd === "apply_mail_action").at(-1)!.args).toMatchObject({
        messageIds: ["frage"],
        action: { action: "move", folderId: "INBOX" },
      });
    });

    it("löscht sie alle", async () => {
      const fixture = await openRow();
      await press("Delete", fixture);
      await waitFor(() =>
        expect(places()).toEqual(["frage TRASH", "ohne INBOX", "weg TRASH", "antwort TRASH", "entwurf DRAFT"]),
      );
      // Der Entwurf trägt das Label weiter; allein ergibt er keine Zeile.
      await waitFor(() => expect(rows()).toEqual([]));
      await undo(fixture);
      expect(places()).toEqual(before);
      await waitFor(() => expect(rows()).toEqual(["antwort"]));
    });

    it("gibt danach auch die Einplanung der Mail davor zurück", async () => {
      const plan = { ...mail("frage", "INBOX"), messageId: "frage", start: "2099-01-04T09:00:00Z" };
      commands.returns("mail_plans", [plan]).returns("plan_mail", null);
      const fixture = await openRow();
      await press("Delete", fixture);
      await waitFor(() => expect(places()).toContain("frage TRASH"));
      await undo(fixture);
      const planned = commands.calls.filter((c) => c.cmd === "plan_mail").map((c) => c.args);
      expect(planned).toEqual([{ messageId: "frage", start: plan.start }]);
    });

    it("bietet als Ziel auch die Ordner an, in denen nur eine von ihnen liegt", async () => {
      const fixture = await openRow();
      await press("v", fixture);
      const names =
        layout === "lane"
          ? [...document.querySelectorAll<HTMLElement>("app-lane-mail-actions option")]
          : [...document.querySelectorAll<HTMLElement>(".menu.open [role=menuitem]")];
      expect(names.map((el) => el.textContent!.trim())).toEqual(
        expect.arrayContaining(["Posteingang", "Archiv", "Spam", "Papierkorb"]),
      );
    });

    it("lässt in der Liste einzelner Mails die übrigen liegen", async () => {
      mails = [
        mail("frage", "INBOX", { conversationId: "c", labels: [CLUB] }),
        mail("antwort", "SENT", { conversationId: "c", labels: [CLUB] }),
      ];
      const fixture = await open(CLUB, { threaded: false });
      await read("antwort", fixture);
      expect(toolbarButton(/^Archivieren/)).toBeNull();
      await press("Delete", fixture);
      await waitFor(() => expect(places()).toEqual(["frage INBOX", "antwort TRASH"]));
    });
  });

  it("zählen ihre ungelesenen Mails sofort neu", async () => {
    mails = [mail("neu", "INBOX", { isRead: false })];
    const fixture = await open("INBOX", { markReadOnOpen: false });
    const unread = () =>
      document.querySelector("app-label-list [title=Reisen] .unread")?.firstChild?.textContent?.trim();
    expect(unread()).toBeUndefined();
    await read("neu", fixture);
    await choose(fixture);
    await toggle("Reisen", fixture);
    await confirm(fixture);
    const list = () => document.querySelector("app-label-list");
    if (layout === "lane") {
      await press("Escape", fixture);
    }
    await waitFor(() => expect(list()).toBeTruthy());
    await waitFor(() => expect(unread()).toBe("1"));
  });

  it("mischen unter „Alle Konten“ keine gleichen IDs zweier Konten", async () => {
    mails = [mail("lea", "INBOX", { accountId: OTHER_GMAIL.id }), mail("neu", "INBOX")];
    commands
      .returns("auth_status", status({ accounts: [GMAIL, OTHER_GMAIL] }))
      .returns("settings", settingsState({ general: { layout, introSeen: true, allAccounts: true } }));
    const { fixture } = await render(Workspace, { deferBlockBehavior: DeferBlockBehavior.Playthrough });
    await TestBed.inject(SettingsStore).load();
    await fixture.whenStable();
    if (layout === "lane") {
      TestBed.inject(FolderStore).show();
      await fixture.whenStable();
    }
    await select(["lea", "neu"], fixture);
    await press("l", fixture);
    expect(picker(), "zwei Konten haben keine gemeinsamen Labels").toBeNull();

    await select(["neu"], fixture);
    await choose(fixture);
    expect(boxes()).toContain("Lea Verein: false");
    expect(boxes()).not.toContain("Verein: false");
    await toggle("Lea Verein", fixture);
    await confirm(fixture);
    await waitFor(() => expect(labelsOf("lea", "neu")).toEqual([[CLUB], []]));
    expect(store().undoStep()?.text).toBe("„Betreff lea“ mit dem Label „Lea Verein“ versehen");
  });

  it("gibt es bei anderen Konten nicht zur Auswahl", async () => {
    commands.returns("auth_status", status({ accounts: [ACCOUNT] }));
    mails = [mail("neu", "inbox-id", { accountId: ACCOUNT.id })];
    const fixture = await open("inbox-id");
    await read("neu", fixture);
    await press("l", fixture);
    expect(picker()).toBeNull();
    expect(screen.queryByRole("button", { name: "Labels …" })).toBeNull();
    expect(document.querySelector("app-lane-mail-actions optgroup")).toBeNull();
  });

  it("öffnen ihre Auswahl auch aus der Befehlssuche", async () => {
    mails = [mail("neu", "INBOX")];
    const fixture = await open();
    await read("neu", fixture);
    fireEvent.keyDown(document.body, { key: "k", ctrlKey: true });
    await fixture.whenStable();
    const field = await screen.findByRole("combobox", { name: /Personen und Befehle/ });
    fireEvent.input(field, { target: { value: "labels" } });
    await fixture.whenStable();
    (await screen.findByRole("option", { name: /Labels der offenen Mail ändern/ })).click();
    await fixture.whenStable();
    await waitFor(() => expect(picker()).toBeTruthy());
  });

  if (layout === "classic") {
    it("nehmen gezogene Mails auf, das geöffnete nicht", async () => {
      mails = [mail("neu", "INBOX", { labels: [CLUB] })];
      const fixture = await open(CLUB);
      await waitFor(() => expect(rows()).toEqual(["neu"]));
      const drag = (type: string, target: Element) => {
        const event = new Event(type, { bubbles: true, cancelable: true });
        target.dispatchEvent(event);
        return event.defaultPrevented;
      };
      const target = (name: string) => document.querySelector(`app-label-list [title="${name}"]`)!;
      drag("dragstart", row("neu"));
      await fixture.whenStable();
      expect(drag("dragover", target("Verein"))).toBe(false);
      expect(drag("dragover", target("Reisen"))).toBe(true);
      drag("drop", target("Reisen"));
      await fixture.whenStable();
      await waitFor(() => expect(of("neu")).toMatchObject({ folderId: "#archive", labels: [TRAVEL] }));
      await undo(fixture);
      expect(of("neu")).toMatchObject({ folderId: "INBOX", labels: [CLUB] });
    });
  }

  it("gibt es bei einem Konto von Microsoft nicht", async () => {
    mails = [message({ id: "ms", subject: "Betreff ms", isRead: true })];
    commands.returns("auth_status", status({ accounts: [ACCOUNT] }));
    const fixture = await open("inbox-id");
    await read("ms", fixture);
    await press("l", fixture);
    expect(picker()).toBeNull();
    expect(commands.count("mail_labels")).toBe(0);
    expect(screen.queryByText("Labels …")).toBeNull();
    await press("?", fixture);
    expect(screen.getByText("Verschieben (Ordner wählen)")).toBeTruthy();
    expect(screen.queryByText(/^Labels geben/), "auch die Taste steht nicht da").toBeNull();
  });

  describe("auf Englisch", () => {
    inEnglish();

    it("steht in der Auswahl und danach nichts auf Deutsch", async () => {
      labels = [label(CLUB, "Club"), label(TRAVEL, "Travel")];
      mails = [mail("neu", "INBOX", { subject: "Betreff neu", labels: [CLUB] })];
      const fixture = await open();
      await read("neu", fixture);
      await choose(fixture);
      expect(germanIn(picker()!)).toEqual([]);
      await toggle("Travel", fixture);
      await confirm(fixture, "Apply");
      await waitFor(() => expect(store().undoStep()?.text).toBe("“Betreff neu” labeled “Travel”"));
      expect(await screen.findByRole("button", { name: "Remove label Club" })).toBeTruthy();
    });
  });
});
