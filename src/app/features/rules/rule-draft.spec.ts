import { FOLDERS } from "../../testing/mock-commands";
import {
  RuleDraft,
  RuleTest,
  draftProblem,
  newDraft,
  newTest,
  toDefinition,
  toDraft,
} from "./rule-draft";
import { automaticName, describeThen, describeWhen } from "./rule-text";
import type { RuleDefinition } from "./rules-api";

function test(overrides: Partial<RuleTest>): RuleTest {
  return { ...newTest(), ...overrides };
}

function draft(overrides: Partial<RuleDraft>): RuleDraft {
  return { ...newDraft(), folderId: "news-id", ...overrides };
}

const NEWS: RuleDefinition = {
  version: 1,
  when: {
    type: "group",
    mode: "all",
    items: [
      {
        type: "group",
        mode: "any",
        items: [
          { type: "from", matching: "domain", values: ["news.example", "blog.example"] },
          { type: "addressed", how: "unlisted" },
        ],
      },
      { type: "group", mode: "none", items: [{ type: "attachments", present: true }] },
    ],
  },
  actions: [{ action: "markRead" }, { action: "move", folderId: "news-id" }],
  stop: true,
};

const rule = (definition: RuleDefinition | null) => ({
  id: "r",
  name: "Newsletter",
  enabled: true,
  definition,
  problem: null,
});

describe("Regel im Editor", () => {
  it("bleibt beim Öffnen und Speichern gleich", () => {
    expect(toDefinition(toDraft(rule(NEWS))!)).toEqual(NEWS);
  });

  it("öffnet nichts, was der Editor nicht zeigen kann", () => {
    const nested: RuleDefinition = {
      ...NEWS,
      when: { type: "group", mode: "all", items: [NEWS.when] },
    };
    expect(toDraft(rule(nested))).toBeNull();
    expect(toDraft(rule(null))).toBeNull();
  });

  it("zählt Getipptes mit, das noch nicht übernommen ist", () => {
    const definition = toDefinition(
      draft({ tests: [test({ field: "subject", values: ["Rechnung"], pending: " Mahnung " })] }),
    );
    expect(definition?.when).toEqual({
      type: "group",
      mode: "all",
      items: [
        {
          type: "group",
          mode: "all",
          items: [{ type: "subject", matching: "contains", values: ["Rechnung", "Mahnung"] }],
        },
      ],
    });
  });

  it("lässt unvollständige Zeilen für die Vorschau weg", () => {
    expect(toDefinition(newDraft())).toBeNull();
    const definition = toDefinition(
      draft({ tests: [test({ values: ["anna"] }), test({})], exceptions: [test({})] }),
    );
    expect(describeWhen(definition!)).toBe("Absender enthält „anna“");
  });

  it("nennt, was zum Speichern fehlt", () => {
    const tests = [test({ values: ["anna"] })];
    expect(draftProblem(draft({ tests }))).toBeNull();
    expect(draftProblem(draft({ tests: [] }))).toContain("Bedingung");
    expect(draftProblem(draft({ tests: [...tests, test({})] }))).toContain("Text");
    expect(draftProblem(draft({ tests, exceptions: [test({})] }))).toContain("Text");
    expect(draftProblem(draft({ tests, folderId: null }))).toContain("Zielordner");
    expect(draftProblem(draft({ tests, place: "stay" }))).toContain("geschehen");
    expect(draftProblem(draft({ tests, place: "stay", stop: true }))).toBeNull();
  });
});

describe("Beschreibung einer Regel", () => {
  it("liest sich als Satz", () => {
    expect(describeWhen(NEWS)).toBe(
      "Absender ist von der Domain „news.example“ oder „blog.example“ oder " +
        "meine Adresse steht nicht dabei (Verteiler, Bcc), außer Anhang ist dabei",
    );
    expect(describeThen(NEWS, FOLDERS)).toBe(
      "als gelesen markieren, nach „Newsletter“ verschieben, keine weiteren Regeln",
    );
  });

  it("kürzt lange Listen und Namen", () => {
    const values = ["a", "b", "c", "d", "e"];
    const long = toDefinition(draft({ tests: [test({ values })] }))!;
    expect(describeWhen(long)).toBe("Absender enthält „a“ oder „b“ oder „c“ oder 2 weitere");
    const name = automaticName(toDefinition(draft({ tests: [test({ values: ["x".repeat(200)] })] })));
    expect(name).toHaveLength(100);
    expect(automaticName(long)).toBe("Absender enthält „a“");
    expect(automaticName(NEWS)).toBe("Absender ist von der Domain „news.example“");
    expect(automaticName(null)).toBe("");
  });
});
