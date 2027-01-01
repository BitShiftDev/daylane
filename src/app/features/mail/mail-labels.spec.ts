import { DeferBlockBehavior, TestBed } from "@angular/core/testing";
import { render, waitFor } from "@testing-library/angular";

import { MIN_CONTRAST, contrast, parseHex } from "../../shared/contrast";
import { germanIn, inEnglish } from "../../testing/language";
import {
  ACCOUNT,
  GOOGLE_ACCOUNT as GMAIL,
  MAIL_ACCOUNT,
  MockCommands,
  conversation,
  detail,
  folder,
  message,
  settingsState,
  signedIn,
  status,
} from "../../testing/mock-commands";
import type { SignedInAccount } from "../account/account-api";
import type { Layout } from "../settings/settings-api";
import { DEFAULT_PALETTES } from "../settings/color-roles";
import { SettingsStore } from "../settings/settings-store";
import { Workspace } from "../workspace/workspace";
import type { LabelSummary, MessageSummary } from "./mail-api";
import { MailLabels } from "./mail-labels";
import { MailStore } from "./mail-store";

const OTHER_GMAIL: SignedInAccount = { ...GMAIL, id: "google-2", email: "lea@mail.example" };

function label(id: string, name: string, overrides: Partial<LabelSummary> = {}): LabelSummary {
  return {
    id,
    name,
    textColor: null,
    backgroundColor: null,
    sidebar: "show",
    inLists: true,
    ...overrides,
  };
}

/** Sichtbare Schilder mit ihrem Hinweis, `Chor (Verein/Chor)`. */
function tags(root: ParentNode): string[] {
  return [...root.querySelectorAll<HTMLElement>(".label, .more")].map((el) =>
    el.title === el.textContent ? el.title : `${el.textContent} (${el.title})`,
  );
}

const spoken = (root: ParentNode) =>
  root.querySelector(".visually-hidden")?.textContent.trim() ?? null;

describe("Schilder", () => {
  let commands: MockCommands;

  beforeEach(() => {
    commands = new MockCommands().returns("auth_status", status({ accounts: [GMAIL] }));
  });
  afterEach(() => commands.clear());

  async function show(labels: LabelSummary[], ids: string[], inList = false) {
    commands.returns("mail_labels", labels);
    const view = await render(MailLabels, { inputs: { accountId: GMAIL.id, labels: ids, inList } });
    await signedIn();
    view.detectChanges();
    return view;
  }

  it("stehen nach Name da, in Listen höchstens zwei", async () => {
    const all = ["E", "B", "D", "A", "C"].map((name) => label(`Label_${name}`, name));
    const ids = all.map(({ id }) => id);
    const { container, rerender, fixture } = await show(all, ids, true);
    expect(tags(container)).toEqual(["A", "B", "+3 (C, D, E)"]);
    expect(spoken(container)).toBe("Labels: A, B, C, D, E.");

    await rerender({ inputs: { accountId: GMAIL.id, labels: ids, inList: false } });
    await fixture.whenStable();
    expect(tags(container)).toEqual(["A", "B", "C", "D", "E"]);
  });

  it("nennen vom Namen den letzten Teil, im Hinweis und für Screenreader den ganzen", async () => {
    const { container } = await show(
      [label("Label_1", "Verein/Chor"), label("Label_2", "Ablage/"), label("Label_3", "/")],
      ["Label_1", "Label_2", "Label_3"],
    );
    expect(tags(container)).toEqual(["/", "Ablage/", "Chor (Verein/Chor)"]);
    expect(spoken(container)).toBe("Labels: /, Ablage/, Verein/Chor.");
  });

  it("fehlen in Listen, wenn sie dort ausgeblendet sind, und an Mails ohne Label", async () => {
    const hidden = label("Label_1", "Bücherei", { inLists: false });
    const { container, rerender, fixture } = await show([hidden], ["Label_1", "Label_9"], true);
    expect(container.textContent).toBe("");

    await rerender({ inputs: { accountId: GMAIL.id, labels: ["Label_1", "Label_9"], inList: false } });
    await fixture.whenStable();
    expect(tags(container)).toEqual(["Bücherei"]);

    await rerender({ inputs: { accountId: GMAIL.id, labels: [], inList: false } });
    await fixture.whenStable();
    expect(container.textContent).toBe("");
  });

  it("bleiben in jeder Farbe lesbar", async () => {
    const colored = (id: string, textColor: string | null, backgroundColor: string | null) =>
      label(id, id, { textColor, backgroundColor });
    const { container } = await show(
      [
        colored("a", "#ffffff", "#fad165"),
        colored("b", "#ffffff", "#285bac"),
        colored("c", null, "#434343"),
        colored("d", "#ffffff", null),
        colored("e", "rot", "blau"),
      ],
      ["a", "b", "c", "d", "e"],
    );
    const colors = [...container.querySelectorAll<HTMLElement>(".label")].map(({ style }) => [
      style.color,
      style.background,
    ]);
    const neutral = ["var(--label-fg)", "var(--label-bg)"];
    expect(colors).toEqual([
      ["rgb(0, 0, 0)", "rgb(250, 209, 101)"],
      ["rgb(255, 255, 255)", "rgb(40, 91, 172)"],
      ["rgb(255, 255, 255)", "rgb(67, 67, 67)"],
      neutral,
      neutral,
    ]);
    // Die Vorgabe ohne Farbe lässt sich nicht einstellen, also gilt das auch mit eigenen Farben.
    for (const roles of Object.values(DEFAULT_PALETTES) as Record<string, string>[]) {
      const ratio = contrast(parseHex(roles["label-fg"])!, parseHex(roles["label-bg"])!);
      expect(ratio).toBeGreaterThanOrEqual(MIN_CONTRAST);
    }
  });

  describe("auf Englisch", () => {
    inEnglish();

    it("steht nichts auf Deutsch", async () => {
      const all = ["A", "B", "C"].map((name) => label(name, name));
      const { container } = await show(all, ["A", "B", "C"], true);
      expect(spoken(container)).toBe("Labels: A, B, C.");
      expect(germanIn(container)).toEqual([]);
    });
  });
});

describe.each<Layout>(["classic", "lane"])("Labels an Mails (%s)", (layout) => {
  const CLUB = label("Label_1", "Verein");
  const TRAVEL = label("Label_2", "Reise");
  const mail = (overrides: Partial<MessageSummary>) =>
    message({ accountId: GMAIL.id, folderId: "INBOX", isRead: true, ...overrides });
  const QUESTION = mail({ id: "g-1", conversationId: "t-1", subject: "Probe", labels: ["Label_1"] });
  const ANSWER = mail({ id: "g-2", conversationId: "t-1", subject: "AW: Probe" });
  const SINGLE = mail({ id: "g-3", conversationId: "t-3", subject: "Fahrkarten" });

  let commands: MockCommands;
  let labels: Record<string, LabelSummary[]>;

  beforeEach(() => {
    localStorage.clear();
    labels = { [GMAIL.id]: [CLUB, TRAVEL], [OTHER_GMAIL.id]: [label("Label_1", "Garten")] };
    commands = new MockCommands()
      .returns("auth_status", status({ accounts: [GMAIL] }))
      .returns("settings", settingsState({ general: { layout, introSeen: true } }))
      .handles("mail_labels", (_, id) => labels[id!])
      .returns("mail_folders", [folder({ id: "INBOX", totalCount: 2 })])
      .returns("folder_conversations", [
        conversation(ANSWER, { messageCount: 2, labels: ["Label_1"] }),
        conversation(SINGLE),
      ])
      .returns("conversation_messages", [QUESTION, ANSWER])
      .returns("message_detail", detail())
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
    return fixture;
  }
  type Fixture = Awaited<ReturnType<typeof open>>;

  const rows = () => [...document.querySelectorAll<HTMLElement>("[data-key]")];
  const row = (subject: string) => rows().find((el) => el.textContent.includes(subject))!;
  async function read(subject: string, fixture: Fixture) {
    await waitFor(() => expect(row(subject)).toBeTruthy());
    row(subject).click();
    await fixture.whenStable();
  }
  const synced = (messagesChanged: number, accountId = GMAIL.id) =>
    commands.emit("mail-synced", { foldersChanged: 0, messagesChanged }, accountId);

  it("behält die Zeile das Label der Unterhaltung, die einzelne Antwort nicht", async () => {
    const fixture = await open();
    await waitFor(() => expect(tags(row("Probe"))).toEqual(["Verein"]));
    expect(tags(row("Fahrkarten"))).toEqual([]);

    await read("Probe", fixture);
    await waitFor(() => expect(document.querySelectorAll("app-thread-message")).toHaveLength(2));
    const [question, answer] = document.querySelectorAll<HTMLElement>("app-thread-message");
    for (const closed of document.querySelectorAll<HTMLElement>("app-thread-message:not(.expanded)")) {
      closed.querySelector<HTMLElement>("button.cover, button.head")!.click();
    }
    await fixture.whenStable();
    expect(tags(question)).toEqual(["Verein"]);
    expect(tags(answer)).toEqual([]);
  });

  it("gilt ein neuer Name nach dem Abruf überall, auch wenn sich keine Mail änderte", async () => {
    const fixture = await open();
    await waitFor(() => expect(tags(row("Probe"))).toEqual(["Verein"]));
    const before = commands.count("folder_conversations");

    labels[GMAIL.id] = [{ ...CLUB, name: "Verein/Chor", backgroundColor: "#16a765" }];
    await synced(0);
    await fixture.whenStable();
    await waitFor(() => expect(tags(row("Probe"))).toEqual(["Chor (Verein/Chor)"]));
    const style = row("Probe").querySelector<HTMLElement>("app-mail-labels .label")!.style;
    expect(style.background).toBe("rgb(22, 167, 101)");
    expect(commands.count("folder_conversations")).toBe(before);

    labels[GMAIL.id] = [];
    await TestBed.inject(MailStore).syncAll();
    await fixture.whenStable();
    await waitFor(() => expect(tags(row("Probe"))).toEqual([]));
  });

  it("zeigt ein Label, das bei Gmail dazukommt, auch an der offenen Mail", async () => {
    const fixture = await open();
    await read("Fahrkarten", fixture);
    const reading = () => document.querySelector("app-thread-message.expanded")!;
    await waitFor(() => expect(reading()).toBeTruthy());
    expect(tags(reading())).toEqual([]);

    const changed = { ...SINGLE, labels: ["Label_2"] };
    commands.returns("folder_conversations", [conversation(changed)]);
    await synced(1);
    await fixture.whenStable();
    await waitFor(() => expect(tags(reading())).toEqual(["Reise"]));

    commands.returns("folder_conversations", [conversation(SINGLE)]);
    await synced(1);
    await fixture.whenStable();
    await waitFor(() => expect(tags(reading())).toEqual([]));
  });

  it("zeigt sie an Treffern der Suche", async () => {
    commands.returns("search_messages", [{ ...SINGLE, labels: ["Label_2", "Label_1"] }, ANSWER]);
    const fixture = await open();
    if (layout === "lane") {
      const { FolderStore } = await import("../lane/folder-store");
      TestBed.inject(FolderStore).show("INBOX");
    }
    TestBed.inject(MailStore).searchNow("fahr");
    await fixture.whenStable();
    await waitFor(() => expect(tags(row("Fahrkarten"))).toEqual(["Reise", "Verein"]));
    // Jeder Treffer steht für sich.
    expect(tags(row("Probe"))).toEqual([]);
  });

  it("mischt gleiche IDs zweier Konten nicht und fragt die übrigen gar nicht", async () => {
    const other = mail({ id: "g-1", accountId: OTHER_GMAIL.id, subject: "Beete", labels: ["Label_1"] });
    commands
      .returns("auth_status", status({ accounts: [ACCOUNT, MAIL_ACCOUNT, GMAIL, OTHER_GMAIL] }))
      .returns("settings", settingsState({ general: { layout, introSeen: true, allAccounts: true } }))
      .returns("joint_conversations", [
        conversation(QUESTION),
        conversation(other),
        conversation(message({ subject: "Projektplan", categories: ["Kunde"] })),
      ]);
    await open();
    await waitFor(() => expect(tags(row("Probe"))).toEqual(["Verein"]));
    expect(tags(row("Beete"))).toEqual(["Garten"]);
    expect(row("Projektplan").querySelector("app-mail-labels")!.textContent).toBe("");
    expect(row("Projektplan").querySelector(".category")!.textContent).toBe("Kunde");
    const asked = commands.calls.filter((c) => c.cmd === "mail_labels").map((c) => c.accountId);
    expect(new Set(asked)).toEqual(new Set([GMAIL.id, OTHER_GMAIL.id]));
  });
});
