import { TestBed } from "@angular/core/testing";
import { fireEvent, render, screen, within } from "@testing-library/angular";

import { german } from "../../texts/de";
import { activate } from "../../texts/texts";
import { germanIn, inEnglish } from "../../testing/language";
import {
  ACCOUNT,
  MAILBOX,
  MockCommands,
  folder,
  message,
  signedIn,
  status,
} from "../../testing/mock-commands";
import { SessionStore } from "../account/session-store";
import { RuleDialog } from "./rule-dialog";
import { draftProblem, newDraft, newGroup, newTest, type RuleDraft } from "./rule-draft";
import { offersFromMail } from "./rule-from-mail";
import { RuleImport } from "./rule-import";
import { jobText } from "./rule-job-card";
import { RuleNote } from "./rule-note";
import { RuleStarter } from "./rule-starter";
import { suggestionText } from "./rule-suggestion-note";
import { automaticName, describeWhen } from "./rule-text";
import {
  RULE_JOB_EVENT,
  type MailRule,
  type RuleDefinition,
  type RuleEntry,
  type RuleJob,
  type TidyPreview,
} from "./rules-api";
import { RulesPaused } from "./rules-paused";
import { RulesSection } from "./rules-section";

const FOLDERS = [
  folder({ id: "inbox-id", name: "Inbox", role: "inbox" }),
  folder({ id: "archive-id", name: "Archive", role: "archive" }),
  folder({ id: "deleted-id", name: "Deleted Items", role: "deleteditems" }),
  folder({ id: "projects-id", name: "Projects" }),
];

const definition = (value: string): RuleDefinition => ({
  version: 1,
  when: { type: "from", matching: "contains", values: [value] },
  actions: [{ action: "markRead" }, { action: "move", folderId: "projects-id" }],
  stop: false,
});
const rule = (id: string, change: Partial<MailRule> = {}): MailRule => ({
  id,
  name: `Rule ${id}`,
  enabled: true,
  definition: definition(id),
  problem: null,
  ...change,
});
const mail = (id: string, subject: string) =>
  message({ id, subject, fromName: "Anna", fromAddress: "anna@example.org", preview: "Hi there" });
const entry = (change: Partial<RuleEntry> = {}): RuleEntry => ({
  id: 7,
  message: mail("m1", "Ticket 482"),
  at: "2026-12-08T07:43:00Z",
  steps: [
    {
      ruleId: "a",
      ruleName: "Tickets",
      effects: ["move", "read"],
      because: [{ type: "from", matching: "contains", values: ["noreply@"] }],
    },
    { ruleId: "b", ruleName: "Urgent", effects: ["flag"], because: [], waited: 3 },
  ],
  fromFolder: "Inbox",
  toFolder: "Projects",
  undone: false,
  undoable: true,
  ...change,
});
const job = (change: Partial<RuleJob> = {}): RuleJob => ({
  runId: "run-1",
  kind: "sort",
  status: "running",
  total: 120,
  done: 0,
  changed: 0,
  ...change,
});

const plain = (element: Element) => element.textContent.replace(/\s+/g, " ").trim();

describe("Regeln auf Englisch", () => {
  inEnglish();

  let commands: MockCommands;
  let rules: MailRule[];

  beforeEach(() => {
    rules = [rule("a"), rule("b", { enabled: false })];
    commands = new MockCommands()
      .returns("auth_status", status({ accounts: [ACCOUNT] }))
      .returns("mail_folders", FOLDERS)
      .returns("folder_conversations", [])
      .returns("used_categories", ["Bills"])
      .handles("mail_rules", () => rules)
      .returns("preview_mail_rule", {
        checked: 1200,
        matched: 1,
        withoutText: 3,
        hits: [{ message: mail("m1", "News"), preemptedBy: "Rule a" }],
      });
  });

  afterEach(() => commands.clear());

  const args = (cmd: string) => commands.calls.filter((c) => c.cmd === cmd).at(-1)?.args;
  const button = (name: string | RegExp) => screen.findByRole("button", { name });
  const pick = (field: HTMLElement, value: string) =>
    fireEvent.change(field, { target: { value } });
  const labels = (select: HTMLElement) =>
    [...(select as HTMLSelectElement).options].map((o) => o.textContent.trim());

  it("zeigen die Liste samt Vorschlägen und Sicherung", async () => {
    commands.returns("order_mail_rules", null);
    rules = [rule("a", { problem: "The folder is gone." }), rule("b")];
    const { container } = await render(RulesSection);
    await vi.waitFor(() =>
      expect(plain(container)).toContain(
        "The sender contains “a”Then mark the message as read and move it to “Projects”",
      ),
    );
    expect(plain(container)).toContain("Paused: The folder is gone.");
    expect(germanIn(container)).toEqual([]);

    (await button("Apply “Rule a” later")).click();
    expect(await screen.findByText("“Rule a” is now number 2 of 2.")).toBeTruthy();
    (await button("Delete “Rule a”")).click();
    expect(await screen.findByRole("group", { name: "Confirm deletion" })).toBeTruthy();
    expect(germanIn(container)).toEqual([]);
  });

  it("zeigen Editor und Vorschau mit allen Feldern", async () => {
    const { container } = await render(RulesSection);
    (await button("New rule")).click();
    fireEvent.input(await screen.findByLabelText("Text"), { target: { value: "news" } });
    expect(
      await screen.findByText(
        "Applies to 1 of 1,200 messages in the inbox. It stays where it is until you choose “Tidy up existing messages”.",
      ),
    ).toBeTruthy();
    expect(screen.getByText("“Rule a” would apply first here.")).toBeTruthy();
    expect(screen.getByPlaceholderText("The sender contains “news”")).toBeTruthy();
    expect(labels(screen.getByLabelText("Where to put the message"))).toEqual([
      "move to a folder",
      "archive",
      "move to “Deleted Items”",
      "leave in the inbox",
    ]);

    // Jede Art von Bedingung mit ihrer Auswahl.
    const field = screen.getByLabelText("What to check");
    const choices: string[][] = [];
    for (const { value } of [...(field as HTMLSelectElement).options]) {
      pick(field, value);
      await vi.waitFor(() => expect((field as HTMLSelectElement).value).toBe(value));
      await new Promise((resolve) => setTimeout(resolve));
      choices.push(labels(screen.getByLabelText("Comparison")));
      expect(germanIn(container)).toEqual([]);
    }
    expect(choices).toContainEqual(["include the sender", "don’t include the sender"]);
    expect(choices).toContainEqual(["automated", "a person"]);

    (await button("Add exception")).click();
    expect(await screen.findByRole("group", { name: "Exception 1" })).toBeTruthy();
    screen.getAllByRole("button", { name: "Add group" })[0].click();
    const group = await screen.findByRole("group", { name: "Group 2" });
    expect(labels(within(group).getByLabelText("How many of these must apply"))).toEqual([
      "all of these apply",
      "at least one of these applies",
      "none of these apply",
    ]);
    pick(screen.getByLabelText("When the rule applies"), "later");
    const days = await screen.findByLabelText("Days after arrival");
    expect(plain(days.closest("label")!)).toBe("after days");
    fireEvent.input(days, { target: { value: "1" } });
    await vi.waitFor(() => expect(plain(days.closest("label")!)).toBe("after day"));
    (await button("Save")).click();
    expect((await screen.findByRole("alert")).textContent).toBe("One condition still needs its text.");
    expect(germanIn(container)).toEqual([]);
  });

  it("nennen, was zum Speichern fehlt", () => {
    const anna = { ...newTest(), values: ["anna"] };
    const problem = (change: Partial<RuleDraft>) =>
      draftProblem({ ...newDraft(), conditions: newGroup("all", [anna]), ...change });
    expect(problem({ conditions: newGroup("all") })).toBe("Please add at least one condition.");
    expect(problem({ conditions: newGroup("all", [newGroup("none", [anna])]) })).toContain("“None of these”");
    expect(problem({ waits: true, days: 0 })).toBe("Please choose between 1 and 365 days.");
    expect(problem({})).toBe("Please choose a target folder.");
    expect(problem({ place: "stay" })).toBe("Please choose what should happen to the messages.");
  });

  it("zeigen den Verlauf", async () => {
    commands
      .returns("rule_history", {
        items: [
          {
            kind: "run",
            run: { id: "run-1", at: "2026-12-09T08:00:00Z", ruleName: null, folder: "Inbox", total: 1200, undone: 1, undoable: 1100 },
          },
          { kind: "mail", entry: entry() },
          { kind: "mail", entry: entry({ id: 6, undone: true, undoable: false }) },
          { kind: "mail", entry: entry({ id: 5, undoable: false }) },
        ],
        more: true,
      })
      .returns("rule_run_entries", [entry({ id: 20 })])
      .returns("undo_rule_entry", null);
    const { container } = await render(RulesSection);
    (await button("Show")).click();
    expect(await screen.findByText("1,200 messages tidied up")).toBeTruthy();
    (await button("Show the messages of this run")).click();
    expect(await screen.findByText("Only the newest message is shown.")).toBeTruthy();
    expect(plain(container)).toContain(
      "“Tickets”: moved to “Projects” and marked as read Reason: the sender contains “noreply@”",
    );
    expect(plain(container)).toContain("“Urgent”: flagged Reason: the rule waited 3 days");
    expect(plain(container)).toMatch(/All active rules, .* · 1 message reverted/);
    expect(await button("Undo 1,100 messages")).toBeTruthy();
    expect(germanIn(container)).toEqual([]);

    screen.getAllByRole("button", { name: "Undo" })[0].click();
    expect(await screen.findByText("“Ticket 482” reverted.")).toBeTruthy();
  });

  it("zeigen Aufräumen und Fortschritt", async () => {
    const preview: TidyPreview = {
      checked: 3000,
      planned: 1,
      withoutText: 12,
      matched: 1200,
      byRule: [
        { name: "Rule a", count: 1100 },
        { name: "Rule b", count: 1 },
      ],
      hits: [{ message: mail("m1", "News"), steps: entry().steps, toFolder: "Projects" }],
    };
    commands
      .returns("preview_rule_run", preview)
      .returns("start_rule_run", job({ total: 1200 }))
      .returns("undo_rule_run", job({ kind: "undo" }));
    const { container } = await render(RulesSection);
    (await button("Tidy up…")).click();
    expect(await screen.findByText("1,200 of 3,000 messages would change.")).toBeTruthy();
    expect(screen.getByText("1 message stays where it is because you’ve scheduled it.")).toBeTruthy();
    expect(screen.getByText("Rule b: 1 message")).toBeTruthy();
    expect(screen.getByText("Will be moved to “Projects”, marked as read and flagged")).toBeTruthy();
    expect(labels(screen.getByLabelText("Rule"))).toEqual(["All active rules", "Rule a", "Rule b (turned off)"]);
    expect(germanIn(container)).toEqual([]);

    (await button("Tidy up 1,200 messages")).click();
    expect(await screen.findByText("0 of 1,200 messages tidied up…")).toBeTruthy();
    expect(screen.getByText("Tidying up 1,200 messages.")).toBeTruthy();
    await commands.emit(RULE_JOB_EVENT, job({ status: "waiting", done: 50, changed: 50 }));
    expect(await screen.findByText(/continues automatically/)).toBeTruthy();
    expect(germanIn(container)).toEqual([]);
  });

  it("beschreiben, wie ein Durchgang endete", () => {
    expect(jobText(job({ status: "done", changed: 1 }))).toBe("1 message tidied up.");
    expect(jobText(job({ status: "done", kind: "undo" }))).toBe("No messages reverted.");
    expect(jobText(job({ status: "cancelled", changed: 50 }))).toBe(
      "Cancelled. 50 messages tidied up; the rest stayed as they were.",
    );
    expect(jobText(job({ status: "cancelled", kind: "undo" }))).toBe("Cancelled. No messages reverted.");
    expect(jobText(job({ status: "failed", kind: "load", changed: 1 }))).toBe(
      "That didn’t quite work. 1 message text loaded; the rest are still missing.",
    );
  });

  it("begründen in der offenen Mail, warum sie dort liegt", async () => {
    commands.returns("message_rule_entry", entry()).returns("undo_rule_entry", null);
    const { container } = await render(RuleNote, { inputs: { message: mail("m1", "Ticket") } });
    const note = await screen.findByRole("group", { name: "Sorted by a rule" });
    expect(plain(note)).toMatch(
      /^The rule “Tickets” moved this message here from “Inbox” and marked it as read \(.+\)\. Reason: the sender contains “noreply@”/,
    );
    expect(plain(note)).toContain("The rule “Urgent” flagged it. Reason: the rule waited 3 days");
    expect(germanIn(container)).toEqual([]);
    commands.returns("message_rule_entry", null);
    within(note).getByRole("button", { name: "Undo" }).click();
    expect(await screen.findByText("Reverted. The message is back in “Inbox”.")).toBeTruthy();
  });

  it("schlagen Regeln vor", () => {
    const suggestion = { address: "shop@example.org", name: "Shop", place: "move", folderId: "x", count: 3 } as const;
    expect(suggestionText(suggestion, "Bills")).toBe(
      "You moved the last 3 messages from Shop to “Bills”. Should Daylane do this for you?",
    );
    expect(suggestionText({ ...suggestion, name: null, place: "archive", count: 5 }, null)).toBe(
      "You archived the last 5 messages from shop@example.org without reading them. Should Daylane do this for you?",
    );
    expect(suggestionText({ ...suggestion, place: "trash" }, null)).toContain("You deleted the last 3");
  });

  it("entstehen aus einer Mail und nennen danach die nächsten Schritte", async () => {
    const bill = message({ id: "m", fromAddress: "bill@shop.example", subject: "Invoice 7", hasAttachments: true });
    expect(offersFromMail(bill).map((o) => o.label)).toEqual([
      "Only bill@shop.example",
      "Everyone at shop.example",
      "Subject contains “Invoice”",
      "Has attachment",
    ]);
    commands.returns("sender_folder", "projects-id").returns("save_mail_rule", "a");
    const { container } = await render(RuleDialog);
    await signedIn();
    await TestBed.inject(RuleStarter).fromMail(bill);
    expect(await screen.findByText("From this message:")).toBeTruthy();
    await vi.waitFor(() =>
      expect((screen.getByLabelText("Target folder") as HTMLSelectElement).value).toBe("projects-id"),
    );
    (await button("Save")).click();
    expect(await screen.findByText(/^From now on, it applies to new messages in the inbox/)).toBeTruthy();
    expect(germanIn(container)).toEqual([]);
  });

  it("ruhen im geteilten Postfach", async () => {
    commands.returns("auth_status", status({ accounts: [ACCOUNT, MAILBOX] }));
    const { container } = await render(RulesPaused);
    await signedIn();
    TestBed.inject(SessionStore).show(MAILBOX.id);
    expect(await button("Apply rules")).toBeTruthy();
    expect(germanIn(container)).toEqual([]);
  });

  describe("nach einem Wechsel der Sprache", () => {
    /** So hieße die Regel, wenn Daylane sie auf Deutsch benannt hätte. */
    function germanName(of: RuleDefinition): string {
      activate({ language: "de", locale: "de-DE" }, german);
      return automaticName(of);
    }

    it("behält eine Regel ihren Namen, auch beim Bearbeiten", async () => {
      const name = "Absender enthält „news“";
      rules = [rule("news", { name })];
      commands.returns("save_mail_rule", "news");
      const { container } = await render(RulesSection);
      await vi.waitFor(() => expect(container.querySelector(".name")?.textContent).toBe(name));
      // Die Beschreibung darunter ist englisch, sie steht nur bei gleichem Text nicht noch einmal da.
      expect(container.querySelector(".hint")?.textContent).toBe("The sender contains “news”");

      (await button("Edit")).click();
      expect((await screen.findByLabelText<HTMLInputElement>("Name")).value).toBe(name);
      await vi.waitFor(() =>
        expect((screen.getByLabelText("Target folder") as HTMLSelectElement).value).toBe("projects-id"),
      );
      (await button("Save")).click();
      await vi.waitFor(() => expect(args("save_mail_rule")).toMatchObject({ id: "news", name }));
    });

    it("steht der automatische Name in jeder Sprache nicht doppelt da", () => {
      expect(automaticName(definition("news"))).toBe(describeWhen(definition("news")));
      expect(germanName(definition("news"))).toBe(describeWhen(definition("news")));
    });

    it("lässt sich eine deutsch gesicherte Datei laden, ohne dass sich etwas daran ändert", async () => {
      const name = "Absender enthält „news“";
      const content = JSON.stringify({ format: "daylane-mail-rules", rules: [] });
      commands
        .returns("read_mail_rules", [
          { name, enabled: true, definition: definition("news"), missingFolder: null, known: false, problem: null },
        ])
        .returns("import_mail_rules", 1);
      const closed = vi.fn();
      const { container } = await render(RuleImport, { inputs: { folders: FOLDERS }, on: { closed } });
      await signedIn();
      expect(germanIn(container)).toEqual([]);
      fireEvent.change(screen.getByLabelText("Backup file"), {
        target: { files: [new File([content], "Daylane-Regeln.json")] },
      });
      expect(await screen.findByText(/^The file contains 1 rule\./)).toBeTruthy();
      expect(screen.getByText("The sender contains “news”")).toBeTruthy();
      (await button("Load 1 rule")).click();
      await vi.waitFor(() => expect(closed).toHaveBeenCalledWith(1));
      expect(args("read_mail_rules")).toEqual({ content });
      expect(args("import_mail_rules")).toEqual({
        rules: [{ name, enabled: true, definition: definition("news") }],
      });
    });
  });
});
