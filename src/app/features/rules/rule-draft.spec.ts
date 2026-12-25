import { FOLDERS } from "../../testing/mock-commands";
import {
  RuleDraft,
  RuleNode,
  RuleTest,
  draftProblem,
  newDraft,
  newGroup,
  newTest,
  toDefinition,
  toDraft,
} from "./rule-draft";
import {
  automaticName,
  describeBecause,
  describeEffects,
  describeThen,
  describeWhen,
} from "./rule-text";
import type { Condition, RuleDefinition, RuleStep } from "./rules-api";

function test(overrides: Partial<RuleTest>): RuleTest {
  return { ...newTest(), ...overrides };
}

function draft(overrides: Partial<RuleDraft>): RuleDraft {
  return { ...newDraft(), folderId: "news-id", ...overrides };
}

const all = (...items: RuleNode[]) => newGroup("all", items);
const any = (...items: RuleNode[]) => newGroup("any", items);
const none = (...items: RuleNode[]) => newGroup("none", items);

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

const DETAILED: RuleDefinition = {
  version: 1,
  when: {
    type: "group",
    mode: "all",
    items: [
      {
        type: "group",
        mode: "all",
        items: [
          { type: "sender", kind: "automatic" },
          {
            type: "group",
            mode: "any",
            items: [
              { type: "contact", known: false },
              { type: "body", matching: "contains", values: ["abmelden"] },
            ],
          },
          {
            type: "group",
            mode: "none",
            items: [{ type: "importance", level: "high" }],
          },
        ],
      },
    ],
  },
  actions: [{ action: "categorize", categories: ["Lesen", "Newsletter"] }, { action: "archive" }],
  stop: false,
  wait: { days: 7, onlyRead: true },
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

  it("behält Untergruppen, Kategorien und Wartezeit", () => {
    expect(toDefinition(toDraft(rule(DETAILED))!)).toEqual(DETAILED);
  });

  it("öffnet auch anders gebaute Bäume, ohne ihre Bedeutung zu ändern", () => {
    const lone: Condition = { type: "contact", known: false };
    const open = (when: Condition) => toDefinition(toDraft(rule({ ...NEWS, when }))!)!.when;
    expect(open(lone)).toEqual({
      type: "group",
      mode: "all",
      items: [{ type: "group", mode: "all", items: [lone] }],
    });
    const either: Condition = { type: "group", mode: "any", items: [lone, lone, lone] };
    expect(open(either)).toEqual({ type: "group", mode: "all", items: [either] });
    expect(toDraft(rule(null))).toBeNull();
  });

  it("zählt Getipptes mit, das noch nicht übernommen ist", () => {
    const definition = toDefinition(
      draft({
        conditions: all(test({ field: "subject", values: ["Rechnung"], pending: " Mahnung " })),
      }),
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
      draft({
        conditions: all(test({ values: ["anna"] }), test({}), any(test({}))),
        exceptions: none(test({})),
      }),
    );
    expect(describeWhen(definition!)).toBe("Absender enthält „anna“");
  });

  it("nennt, was zum Speichern fehlt", () => {
    const anna = test({ values: ["anna"] });
    const problem = (change: Partial<RuleDraft>) =>
      draftProblem(draft({ conditions: all(anna), ...change }));
    expect(problem({})).toBeNull();
    expect(problem({ conditions: all() })).toContain("Bedingung");
    expect(problem({ conditions: all(anna, any(test({}))) })).toContain("Text");
    expect(problem({ exceptions: none(test({})) })).toContain("Text");
    expect(problem({ folderId: null })).toContain("Zielordner");
    expect(problem({ place: "stay" })).toContain("geschehen");
    expect(problem({ place: "stay", stop: true })).toBeNull();
    expect(problem({ place: "stay", pendingCategory: "Rechnung" })).toBeNull();
  });

  it("verlangt neben „nichts davon“ etwas, das zutrifft", () => {
    const anna = test({ values: ["anna"] });
    const problem = (conditions: RuleDraft["conditions"]) => draftProblem(draft({ conditions }));
    expect(problem(all(none(anna)))).toContain("Nichts davon");
    expect(problem(any(anna, none(anna)))).toContain("Nichts davon");
    expect(problem(all(anna, none(anna)))).toBeNull();
  });

  it("hält beim Warten keine anderen Regeln auf und prüft die Tage", () => {
    const waiting = draft({
      conditions: all(test({ field: "sender" })),
      waits: true,
      stop: true,
    });
    expect(toDefinition(waiting)).toMatchObject({ stop: false, wait: { days: 7, onlyRead: true } });
    for (const days of [0, 366, 1.5, NaN]) {
      expect(draftProblem({ ...waiting, days })).toContain("Tagen");
      expect(toDefinition({ ...waiting, days })).not.toHaveProperty("wait");
    }
    expect(draftProblem({ ...waiting, place: "stay" })).toContain("geschehen");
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

  it("setzt Untergruppen in Klammern und nennt die Wartezeit", () => {
    expect(describeWhen(DETAILED)).toBe(
      "Automatisch verschickt und (meine Kontakte enthalten den Absender nicht oder " +
        "Mailtext enthält „abmelden“) und nicht (Wichtigkeit ist hoch)",
    );
    expect(describeThen(DETAILED, FOLDERS)).toBe(
      "nach 7 Tagen, wenn gelesen: Kategorien „Lesen“ und „Newsletter“ vergeben, archivieren",
    );
  });

  it("behält die Klammern, wenn eine Gruppe nur eine Untergruppe enthält", () => {
    const [a, b, c] = ["a", "b", "c"].map((value) => test({ field: "subject", values: [value] }));
    const sentence = (conditions: RuleDraft["conditions"]) => describeWhen(toDefinition(draft({ conditions }))!);
    expect(sentence(all(all(any(a, b)), c))).toBe(
      "(Betreff enthält „a“ oder Betreff enthält „b“) und Betreff enthält „c“",
    );
    expect(sentence(any(all(any(all(a, b))), c))).toBe(
      "(Betreff enthält „a“ und Betreff enthält „b“) oder Betreff enthält „c“",
    );
    // Steht sie allein, braucht es keine.
    expect(sentence(all(all(any(a, b))))).toBe("Betreff enthält „a“ oder Betreff enthält „b“");
    expect(sentence(all(c, all(none(any(a, b)))))).toBe(
      "Betreff enthält „c“ und nicht (Betreff enthält „a“ oder Betreff enthält „b“)",
    );
  });

  it("nennt vergebene Kategorien und wie lange die Regel gewartet hat", () => {
    const step: RuleStep = {
      ruleId: "r",
      ruleName: "Newsletter",
      effects: ["move", "categorize"],
      categories: ["Lesen"],
      because: [{ type: "sender", kind: "automatic" }],
      waited: 1,
    };
    expect(describeEffects(step, "Archiv")).toBe(
      "nach „Archiv“ verschoben, mit der Kategorie „Lesen“ versehen",
    );
    expect(describeBecause(step)).toBe("Automatisch verschickt, 1 Tag gewartet");
  });

  it("kürzt lange Listen und Namen", () => {
    const values = ["a", "b", "c", "d", "e"];
    const long = toDefinition(draft({ conditions: all(test({ values })) }))!;
    expect(describeWhen(long)).toBe("Absender enthält „a“ oder „b“ oder „c“ oder 2 weitere");
    const name = automaticName(toDefinition(draft({ conditions: all(test({ values: ["x".repeat(200)] })) })));
    expect(name).toHaveLength(100);
    expect(automaticName(long)).toBe("Absender enthält „a“");
    expect(automaticName(NEWS)).toBe("Absender ist von der Domain „news.example“");
    expect(automaticName(null)).toBe("");
  });
});
