import { TestBed } from "@angular/core/testing";
import { fireEvent, render, screen } from "@testing-library/angular";

import {
  ACCOUNT,
  FOLDERS,
  MockCommands,
  message,
  signedIn,
  status,
} from "../../testing/mock-commands";
import { SettingsStore } from "../settings/settings-store";
import { RuleBackup } from "./rule-backup";
import { RuleDialog } from "./rule-dialog";
import { RuleImport } from "./rule-import";
import { RuleStarter } from "./rule-starter";
import { RuleSuggestionNote, suggestionText } from "./rule-suggestion-note";
import type { MailRule, ReadRule, RuleDefinition, RuleSuggestion } from "./rules-api";

const SUGGESTION: RuleSuggestion = {
  address: "bestellung@shop.example",
  name: "Shop",
  place: "move",
  folderId: "news-id",
  count: 3,
};

function definition(folderId: string): RuleDefinition {
  return {
    version: 1,
    when: { type: "from", matching: "contains", values: ["shop"] },
    actions: [{ action: "move", folderId }],
    stop: false,
  };
}

function fromFile(name: string, overrides: Partial<ReadRule> = {}): ReadRule {
  return {
    name,
    enabled: true,
    definition: definition("news-id"),
    missingFolder: null,
    known: false,
    problem: null,
    ...overrides,
  };
}

describe("Regeln ohne Aufwand", () => {
  let commands: MockCommands;
  let rules: MailRule[];

  beforeEach(() => {
    rules = [];
    commands = new MockCommands()
      .returns("auth_status", status({ accounts: [ACCOUNT] }))
      .returns("mail_folders", FOLDERS)
      .returns("folder_conversations", [])
      .handles("mail_rules", () => rules)
      .returns("preview_mail_rule", {
        checked: 7,
        matched: 0,
        withoutText: 0,
        hits: [],
      });
  });

  afterEach(() => commands.clear());

  const args = (cmd: string) => commands.calls.filter((c) => c.cmd === cmd).at(-1)?.args;
  const button = (name: string | RegExp) => screen.findByRole("button", { name });

  describe("Fenster", () => {
    it("speichert eine Regel aus einer Mail und bietet das Aufräumen an", async () => {
      commands.returns("sender_folder", "news-id").handles("save_mail_rule", (a) => {
        rules = [
          {
            id: "r-1",
            name: a["name"] as string,
            enabled: true,
            definition: a["definition"] as RuleDefinition,
            problem: null,
          },
        ];
        return "r-1";
      });
      await render(RuleDialog);
      await signedIn();
      await TestBed.inject(RuleStarter).fromMail(
        message({
          id: "m",
          fromAddress: "bestellung@shop.example",
          subject: "Rechnung 7",
        }),
      );
      (await button("Betreff enthält „Rechnung“")).click();
      await vi.waitFor(() => expect(screen.queryByText("Betreff enthält „Rechnung“")).toBeNull());
      await vi.waitFor(() =>
        expect((screen.getByLabelText("Zielordner") as HTMLSelectElement).value).toBe("news-id"),
      );
      (await button("Speichern")).click();
      await screen.findByText("Regel gespeichert");
      expect(args("save_mail_rule")).toMatchObject({
        id: null,
        definition: { actions: [{ action: "move", folderId: "news-id" }] },
      });

      commands.returns("preview_rule_run", {
        checked: 3,
        planned: 0,
        withoutText: 0,
        matched: 0,
        byRule: [],
        hits: [],
      });
      (await button(/vorhandene Mails anwenden/)).click();
      await vi.waitFor(() => expect(args("preview_rule_run")?.["ruleId"]).toBe("r-1"));
    });

    it("öffnet sich auch, wenn der übliche Ordner nicht zu ermitteln ist", async () => {
      commands.fails("sender_folder", { kind: "other", message: "x" });
      await render(RuleDialog);
      await signedIn();
      await TestBed.inject(RuleStarter).fromMail(
        message({ id: "m", fromAddress: "a@shop.example" }),
      );
      (await button("Abbrechen")).click();
      await vi.waitFor(() => expect(screen.queryByText("Neue Regel")).toBeNull());
    });
  });

  describe("Vorschlag", () => {
    it("nennt Absender, Ordner und Häufigkeit", () => {
      expect(suggestionText(SUGGESTION, "Rechnungen")).toBe(
        "Mails von Shop hast du zuletzt 3-mal nach „Rechnungen“ verschoben. Soll Daylane das übernehmen?",
      );
      expect(suggestionText({ ...SUGGESTION, name: null, place: "trash" }, null)).toContain(
        "bestellung@shop.example hast du zuletzt 3-mal ungelesen gelöscht",
      );
    });

    it("verschwindet nach „Nein, danke“ und merkt sich den Absender", async () => {
      let suggestion: RuleSuggestion | null = SUGGESTION;
      commands
        .handles("rule_suggestion", () => suggestion)
        .handles("decline_rule_suggestion", () => (suggestion = null));
      await render(RuleSuggestionNote);
      (await button("Nein, danke")).click();
      await vi.waitFor(() => expect(screen.queryByRole("group")).toBeNull());
      expect(args("decline_rule_suggestion")).toEqual({
        address: "bestellung@shop.example",
      });
    });

    it("lässt sich abschalten und fragt dann nicht mehr", async () => {
      commands.returns("rule_suggestion", SUGGESTION);
      await render(RuleSuggestionNote);
      (await button("Nichts mehr vorschlagen")).click();
      await vi.waitFor(() => expect(screen.queryByRole("group")).toBeNull());
      expect(commands.savedSettings()?.mail.suggestRules).toBe(false);
      expect(TestBed.inject(SettingsStore).settings().mail.suggestRules).toBe(false);
    });
  });

  describe("Datei", () => {
    async function choose(content: ReadRule[]) {
      commands.returns("read_mail_rules", content);
      const closed = vi.fn();
      await render(RuleImport, {
        inputs: { folders: FOLDERS },
        on: { closed },
      });
      await signedIn();
      const file = new File(["{}"], "Daylane-Regeln.json", {
        type: "application/json",
      });
      fireEvent.change(screen.getByLabelText("Gesicherte Datei"), {
        target: { files: [file] },
      });
      await screen.findByRole("list");
      return closed;
    }
    const box = (name: RegExp) => screen.getByRole("checkbox", { name }) as HTMLInputElement;

    it("lädt erst, wenn jede gewählte Regel einen Ordner hat", async () => {
      commands.returns("import_mail_rules", 1);
      const closed = await choose([
        fromFile("Neu", {
          definition: definition(""),
          missingFolder: "Kunden / Nord",
        }),
        fromFile("Schon da", { known: true }),
        fromFile("Fremd", { definition: null, problem: "Neuere Version." }),
      ]);
      expect(box(/^Neu/).checked).toBe(true);
      expect(box(/Schon da/).checked).toBe(false);
      expect(box(/Fremd/).disabled).toBe(true);
      const load = (await button("1 Regel laden")) as HTMLButtonElement;
      expect(load.disabled).toBe(true);

      fireEvent.change(screen.getByRole("combobox"), {
        target: { value: "news-id" },
      });
      await vi.waitFor(() => expect(load.disabled).toBe(false));
      load.click();
      await vi.waitFor(() => expect(closed).toHaveBeenCalledWith(1));
      expect(args("import_mail_rules")).toEqual({
        rules: [{ name: "Neu", enabled: true, definition: definition("news-id") }],
      });
    });

    it("bleibt bei einem Fehler offen", async () => {
      commands.fails("import_mail_rules", {
        kind: "invalid",
        message: "„Neu“: geht nicht.",
      });
      const closed = await choose([fromFile("Neu")]);
      (await button("1 Regel laden")).click();
      expect((await screen.findByRole("alert")).textContent).toContain("geht nicht");
      expect(closed).not.toHaveBeenCalled();
    });

    it("sagt, wohin gesichert wurde", async () => {
      const path = "/home/test/Downloads/Daylane-Regeln (2).json";
      commands
        .returns("export_mail_rules", {
          path,
          name: "Daylane-Regeln (2).json",
          canOpen: false,
        })
        .returns("open_saved_file", null);
      await render(RuleBackup);
      (await button("Als Datei sichern")).click();
      await screen.findByText(/„Daylane-Regeln \(2\).json“ im Download-Ordner/);
      (await button("Im Ordner zeigen")).click();
      await vi.waitFor(() => expect(args("open_saved_file")).toEqual({ path, reveal: true }));
    });
  });
});
