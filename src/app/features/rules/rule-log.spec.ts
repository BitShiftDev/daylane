import { render, screen, within } from "@testing-library/angular";

import {
  ACCOUNT,
  FOLDERS,
  MockCommands,
  detail,
  message,
  status,
} from "../../testing/mock-commands";
import { ConversationView } from "../mail/conversation-view";
import { jobText } from "./rule-job-card";
import { RULE_JOB_EVENT, type MailRule, type RuleEntry, type RuleJob } from "./rules-api";
import { RulesSection } from "./rules-section";

function entry(overrides: Partial<RuleEntry> = {}): RuleEntry {
  return {
    id: 7,
    message: message({ id: "m1", folderId: "projects-id", subject: "Ticket 482" }),
    at: "2026-12-08T07:43:00Z",
    steps: [
      {
        ruleId: "a",
        ruleName: "Tickets",
        effects: ["move", "read"],
        because: [{ type: "from", matching: "contains", values: ["noreply@"] }],
      },
      { ruleId: "b", ruleName: "Wichtiges", effects: ["flag"], because: [] },
    ],
    fromFolder: "Posteingang",
    toFolder: "Projekte",
    undone: false,
    undoable: true,
    ...overrides,
  };
}

function job(overrides: Partial<RuleJob> = {}): RuleJob {
  return {
    runId: "run-1",
    kind: "sort",
    status: "running",
    total: 120,
    done: 0,
    changed: 0,
    ...overrides,
  };
}

const text = (element: Element) => element.textContent!.replace(/\s+/g, " ").trim();

describe("Regeln nachvollziehen", () => {
  let commands: MockCommands;

  beforeEach(() => {
    const rule = (id: string, enabled: boolean): MailRule => ({
      id,
      name: `Regel ${id}`,
      enabled,
      problem: null,
      definition: {
        version: 1,
        when: { type: "from", matching: "contains", values: [id] },
        actions: [{ action: "move", folderId: "projects-id" }],
        stop: false,
      },
    });
    commands = new MockCommands()
      .returns("auth_status", status({ accounts: [ACCOUNT] }))
      .returns("mail_folders", FOLDERS)
      .returns("folder_conversations", [])
      .returns("pending_changes", [])
      .returns("message_detail", detail())
      .returns("mail_rules", [rule("a", true), rule("b", false)]);
  });

  afterEach(() => commands.clear());

  const args = (cmd: string) => commands.calls.filter((c) => c.cmd === cmd).at(-1)?.args;

  describe("in der offenen Mail", () => {
    const show = () =>
      render(ConversationView, {
        inputs: { messages: [message({ id: "m1" })], folderId: "projects-id", folders: FOLDERS },
      });

    it("nennt Regel, Herkunft und Grund und nimmt es zurück", async () => {
      commands.returns("message_rule_entry", entry()).returns("undo_rule_entry", null);
      await show();
      const note = await screen.findByRole("group", { name: "Von einer Regel sortiert" });
      expect(text(note)).toContain(
        "Regel „Tickets“ hat diese Mail aus „Posteingang“ hierher verschoben und als gelesen markiert (",
      );
      expect(text(note)).toContain("Grund: Absender enthält „noreply@“");
      expect(text(note)).toContain("Regel „Wichtiges“ hat sie gekennzeichnet.");

      commands.returns("message_rule_entry", null);
      within(note).getByRole("button", { name: "Rückgängig" }).click();
      await vi.waitFor(() => expect(screen.queryByRole("group", { name: /Regel/ })).toBeNull());
      expect(args("undo_rule_entry")).toEqual({ id: 7 });
      expect(screen.getByText("Zurückgesetzt. Die Mail liegt wieder in „Posteingang“.")).toBeTruthy();
      await vi.waitFor(() => expect(document.activeElement?.className).toBe("note"));
    });

    it("bleibt still, wenn es keine Regel war", async () => {
      await show();
      await vi.waitFor(() => expect(commands.count("message_rule_entry")).toBe(1));
      expect(screen.queryByRole("group", { name: /Regel/ })).toBeNull();
    });
  });

  describe("im Verlauf", () => {
    async function openHistory() {
      await render(RulesSection);
      (await screen.findByRole("button", { name: "Anzeigen" })).click();
      await screen.findByRole("heading", { name: "Verlauf" });
    }

    it("zeigt Mails und Durchgänge und filtert nach Regel", async () => {
      commands
        .returns("rule_history", {
          items: [
            {
              kind: "run",
              run: {
                id: "run-1",
                at: "2026-12-09T08:00:00Z",
                ruleName: null,
                folder: "Posteingang",
                total: 1200,
                undone: 0,
                undoable: 1100,
              },
            },
            { kind: "mail", entry: entry() },
            { kind: "mail", entry: entry({ id: 6, undone: true, undoable: false }) },
            { kind: "mail", entry: entry({ id: 5, undoable: false }) },
          ],
          more: true,
        })
        .returns("rule_run_entries", [entry({ id: 20 })])
        .returns("undo_rule_run", job({ kind: "undo", total: 1100 }));
      await openHistory();

      expect(await screen.findByText("1.200 Mails aufgeräumt")).toBeTruthy();
      expect(screen.getByText("Zurückgesetzt")).toBeTruthy();
      expect(screen.getByText("Seitdem verändert")).toBeTruthy();
      expect(screen.getAllByRole("button", { name: "Rückgängig" })).toHaveLength(1);

      screen.getByRole("button", { name: "Mails dieses Durchgangs zeigen" }).click();
      expect(await screen.findByText("Gezeigt sind die 1 neuesten Mails.")).toBeTruthy();
      expect(args("rule_run_entries")).toEqual({ runId: "run-1", limit: 200 });

      screen.getByRole("button", { name: "Ältere anzeigen" }).click();
      await vi.waitFor(() =>
        expect(args("rule_history")).toEqual({ ruleId: null, limit: 100 }),
      );

      screen.getByRole("button", { name: "1.100 Mails rückgängig" }).click();
      await vi.waitFor(() => expect(args("undo_rule_run")).toEqual({ runId: "run-1" }));
      expect(await screen.findByText("0 von 1.100 Mails zurückgesetzt …")).toBeTruthy();
      await vi.waitFor(() =>
        expect(document.activeElement).toBe(document.getElementById("rule-run-run-1")),
      );

      const select = screen.getByLabelText("Welche Regel") as HTMLSelectElement;
      select.value = "b";
      select.dispatchEvent(new Event("change"));
      await vi.waitFor(() => expect(args("rule_history")).toEqual({ ruleId: "b", limit: 50 }));
    });

    it("sagt, warum sich etwas nicht zurücknehmen ließ", async () => {
      commands
        .returns("rule_history", { items: [{ kind: "mail", entry: entry() }], more: false })
        .fails("undo_rule_entry", { kind: "invalid", message: "Inzwischen verändert." });
      await openHistory();
      (await screen.findByRole("button", { name: "Rückgängig" })).click();
      expect((await screen.findByRole("alert")).textContent).toContain("Inzwischen verändert.");
      await vi.waitFor(() =>
        expect(document.activeElement).toBe(document.getElementById("rule-entry-7")),
      );

      screen.getByRole("button", { name: "Schließen" }).click();
      await vi.waitFor(() =>
        expect(document.activeElement).toBe(document.getElementById("rules-history")),
      );
    });
  });

  describe("beim Aufräumen", () => {
    const preview = {
      checked: 300,
      planned: 1,
      withoutText: 0,
      matched: 120,
      byRule: [
        { name: "Regel a", count: 100 },
        { name: "Regel b", count: 40 },
      ],
      hits: [{ message: message({ id: "m1" }), steps: entry().steps, toFolder: "Projekte" }],
    };

    async function openTidy() {
      await render(RulesSection);
      (await screen.findByRole("button", { name: "Aufräumen …" })).click();
      await screen.findByRole("heading", { name: "Vorhandene Mails aufräumen" });
    }
    const pick = (label: string, value: string) => {
      const select = screen.getByLabelText(label) as HTMLSelectElement;
      select.value = value;
      select.dispatchEvent(new Event("change"));
    };

    it("zeigt erst die Folgen, räumt dann auf und bietet „Rückgängig“ an", async () => {
      commands.returns("preview_rule_run", preview).returns("start_rule_run", job());
      await openTidy();
      expect(await screen.findByText("120 von 300 Mails würden sich ändern.")).toBeTruthy();
      expect(screen.getByText(/1 Mail bleibt liegen/)).toBeTruthy();
      expect(screen.getByText("Regel b: 40 Mails")).toBeTruthy();
      expect(args("preview_rule_run")).toEqual({ ruleId: null, folderId: "inbox-id" });
      expect(commands.count("sync_folder")).toBe(0);
      expect(commands.count("start_rule_run")).toBe(0);

      screen.getByRole("button", { name: "120 Mails aufräumen" }).click();
      expect(await screen.findByText("0 von 120 Mails aufgeräumt …")).toBeTruthy();
      await commands.emit(RULE_JOB_EVENT, job({ status: "waiting", done: 50, changed: 50 }));
      expect(await screen.findByText(/Es geht von selbst weiter/)).toBeTruthy();
      await commands.emit(RULE_JOB_EVENT, job({ status: "done", done: 120, changed: 119 }));
      expect((await screen.findAllByText("119 Mails aufgeräumt.")).length).toBeGreaterThan(0);

      commands.returns("undo_rule_run", job({ kind: "undo", total: 119 }));
      screen.getByRole("button", { name: "Rückgängig" }).click();
      expect(await screen.findByText("0 von 119 Mails zurückgesetzt …")).toBeTruthy();
    });

    it("hält den Fokus in der Meldung, wenn ihre Knöpfe wechseln", async () => {
      commands
        .returns("preview_rule_run", preview)
        .returns("start_rule_run", job())
        .returns("cancel_rule_job", null);
      await openTidy();
      (await screen.findByRole("button", { name: "120 Mails aufräumen" })).click();
      await screen.findByText("0 von 120 Mails aufgeräumt …");
      const cancel = screen.getByRole("button", { name: "Abbrechen" });
      cancel.focus();
      await commands.emit(RULE_JOB_EVENT, job({ status: "cancelled", done: 50, changed: 50 }));
      await vi.waitFor(() =>
        expect(document.activeElement?.textContent).toContain("Abgebrochen. 50 Mails"),
      );
    });

    it("lädt fehlende Mailtexte und rechnet dann neu", async () => {
      commands
        .returns("preview_rule_run", { ...preview, withoutText: 12 })
        .returns("load_rule_texts", job({ runId: "load-1", kind: "load", total: 12 }));
      await openTidy();
      expect(await screen.findByText(/Bei 12 Mails ist der Text noch nicht geladen/)).toBeTruthy();
      screen.getByRole("button", { name: "Texte laden und prüfen" }).click();
      expect(await screen.findByText("0 von 12 Mailtexte geladen …")).toBeTruthy();
      await vi.waitFor(() =>
        expect(document.activeElement).toBe(
          screen.getByRole("heading", { name: "Vorhandene Mails aufräumen" }),
        ),
      );
      expect(args("load_rule_texts")).toEqual({ ruleId: null, folderId: "inbox-id" });

      commands.returns("preview_rule_run", { ...preview, matched: 125 });
      await commands.emit(
        RULE_JOB_EVENT,
        job({ runId: "load-1", kind: "load", status: "done", total: 12, done: 12, changed: 12 }),
      );
      expect(await screen.findByText("125 von 300 Mails würden sich ändern.")).toBeTruthy();
      expect(screen.queryByText(/noch nicht geladen/)).toBeNull();
      expect(screen.queryByRole("button", { name: "Rückgängig" })).toBeNull();
    });

    it("gleicht andere Ordner vorher ab und sagt, wenn das nicht geht", async () => {
      commands
        .returns("preview_rule_run", { ...preview, matched: 0, byRule: [], hits: [], planned: 0 })
        .fails("sync_folder", { kind: "network", message: "offline" });
      await openTidy();
      await screen.findByText(/nichts aufzuräumen/);
      // Gesendetes steht nicht zur Wahl.
      const folder = screen.getByLabelText("Ordner") as HTMLSelectElement;
      expect([...folder.options].map((o) => o.value)).toEqual([
        "inbox-id",
        "archive-id",
        "projects-id",
        "news-id",
      ]);
      pick("Regel", "b");
      pick("Ordner", "news-id");
      expect(await screen.findByText(/ließ sich gerade nicht abgleichen/)).toBeTruthy();
      expect(args("sync_folder")).toEqual({ folderId: "news-id" });
      expect(args("preview_rule_run")).toEqual({ ruleId: "b", folderId: "news-id" });
      expect(screen.getByRole<HTMLButtonElement>("button", { name: "Aufräumen" }).disabled).toBe(
        true,
      );
    });
  });

  it("beschreibt, wie ein Durchgang endete", () => {
    expect(jobText(job({ status: "cancelled", changed: 50 }))).toBe(
      "Abgebrochen. 50 Mails aufgeräumt, der Rest blieb unverändert.",
    );
    expect(jobText(job({ status: "done", kind: "undo", changed: 0 }))).toBe(
      "Keine Mail zurückgesetzt.",
    );
    expect(jobText(job({ status: "cancelled", kind: "load", changed: 1 }))).toBe(
      "Abgebrochen. 1 Mailtext geladen, der Rest fehlt noch.",
    );
  });
});
