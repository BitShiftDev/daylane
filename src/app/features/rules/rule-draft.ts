import type {
  Addressing,
  Condition,
  ImportanceLevel,
  MailRule,
  RuleAction,
  RuleDefinition,
  TextCondition,
  TextMatch,
} from "./rules-api";

export type TextField = TextCondition["type"];
export type TestField = TextField | "addressed" | "attachments" | "importance";

/** Eine Zeile im Editor. Alle Angaben bleiben stehen, wenn jemand das Feld wechselt. */
export interface RuleTest {
  /** Nur für die Anzeige, damit Zeilen beim Entfernen ihren Fokus behalten. */
  key: number;
  field: TestField;
  matching: TextMatch;
  values: string[];
  /** Getippt, aber noch nicht mit Enter übernommen; zählt trotzdem mit. */
  pending: string;
  addressed: Addressing;
  attachments: boolean;
  importance: ImportanceLevel;
}

/** Wo die Mail am Ende liegt. */
export type Place = "stay" | "move" | "archive" | "trash";

/** Eine Regel, wie der Editor sie zeigt: eine Ebene Bedingungen und Ausnahmen. */
export interface RuleDraft {
  id: string | null;
  name: string;
  mode: "all" | "any";
  tests: RuleTest[];
  exceptions: RuleTest[];
  place: Place;
  folderId: string | null;
  markRead: boolean;
  flag: boolean;
  stop: boolean;
}

let nextKey = 1;

export function newTest(field: TestField = "from"): RuleTest {
  return {
    key: nextKey++,
    field,
    matching: "contains",
    values: [],
    pending: "",
    addressed: "direct",
    attachments: true,
    importance: "high",
  };
}

export function newDraft(): RuleDraft {
  return {
    id: null,
    name: "",
    mode: "all",
    tests: [newTest()],
    exceptions: [],
    place: "move",
    folderId: null,
    markRead: false,
    flag: false,
    stop: false,
  };
}

export function isTextField(field: TestField): field is TextField {
  return field === "from" || field === "to" || field === "subject";
}

/** Texte einer Zeile samt dem noch nicht übernommenen, ohne Leere und Doppelte. */
export function testValues(test: RuleTest): string[] {
  return [...new Set([...test.values, test.pending].map((v) => v.trim()).filter(Boolean))];
}

export function isComplete(test: RuleTest): boolean {
  return !isTextField(test.field) || testValues(test).length > 0;
}

/**
 * Was im Editor noch fehlt, oder `null`. Den Rest prüft der Rust-Kern beim
 * Speichern.
 */
export function draftProblem(draft: RuleDraft): string | null {
  if (draft.tests.length === 0) {
    return "Bitte mindestens eine Bedingung angeben.";
  }
  if (![...draft.tests, ...draft.exceptions].every(isComplete)) {
    return "Bei einer Bedingung fehlt noch der Text.";
  }
  if (draft.place === "move" && !draft.folderId) {
    return "Bitte einen Zielordner wählen.";
  }
  if (draft.place === "stay" && !draft.markRead && !draft.flag && !draft.stop) {
    return "Bitte wählen, was mit den Mails geschehen soll.";
  }
  return null;
}

/** Die Definition zum Entwurf; unvollständige Zeilen fehlen darin. */
export function toDefinition(draft: RuleDraft): RuleDefinition | null {
  const tests = draft.tests.filter(isComplete).map(toCondition);
  if (tests.length === 0) {
    return null;
  }
  const exceptions = draft.exceptions.filter(isComplete).map(toCondition);
  const items: Condition[] = [{ type: "group", mode: draft.mode, items: tests }];
  if (exceptions.length > 0) {
    items.push({ type: "group", mode: "none", items: exceptions });
  }
  return {
    version: 1,
    when: { type: "group", mode: "all", items },
    actions: toActions(draft),
    stop: draft.stop,
  };
}

function toCondition(test: RuleTest): Condition {
  switch (test.field) {
    case "addressed":
      return { type: "addressed", how: test.addressed };
    case "attachments":
      return { type: "attachments", present: test.attachments };
    case "importance":
      return { type: "importance", level: test.importance };
    default:
      return { type: test.field, matching: test.matching, values: testValues(test) };
  }
}

function toActions(draft: RuleDraft): RuleAction[] {
  const actions: RuleAction[] = [];
  if (draft.markRead) {
    actions.push({ action: "markRead" });
  }
  if (draft.flag) {
    actions.push({ action: "flag" });
  }
  if (draft.place === "archive" || draft.place === "trash") {
    actions.push({ action: draft.place });
  } else if (draft.place === "move" && draft.folderId) {
    actions.push({ action: "move", folderId: draft.folderId });
  }
  return actions;
}

/** Bedingungen und Ausnahmen einer Definition in der Form, die `toDefinition` erzeugt. */
interface Parts {
  mode: "all" | "any";
  tests: Exclude<Condition, { type: "group" }>[];
  exceptions: Exclude<Condition, { type: "group" }>[];
}

/** Zerlegt eine Definition; `null`, wenn sie tiefer verschachtelt ist, als der Editor zeigt. */
export function definitionParts({ when }: RuleDefinition): Parts | null {
  if (when.type !== "group" || when.mode !== "all") {
    return null;
  }
  const [main, except, ...more] = when.items;
  if (
    main?.type !== "group" ||
    main.mode === "none" ||
    more.length > 0 ||
    (except && (except.type !== "group" || except.mode !== "none"))
  ) {
    return null;
  }
  const leaves = (items: Condition[]) => items.filter((c) => c.type !== "group");
  const tests = leaves(main.items);
  const inExcept = except?.type === "group" ? except.items : [];
  const exceptions = leaves(inExcept);
  return tests.length === main.items.length && exceptions.length === inExcept.length
    ? { mode: main.mode, tests, exceptions }
    : null;
}

/** Entwurf zum Bearbeiten; `null`, wenn der Editor die Regel nicht darstellen kann. */
export function toDraft(rule: MailRule): RuleDraft | null {
  const parts = rule.definition && definitionParts(rule.definition);
  if (!rule.definition || !parts) {
    return null;
  }
  const { actions, stop } = rule.definition;
  const placing = actions.find((a) => a.action !== "markRead" && a.action !== "flag");
  return {
    id: rule.id,
    name: rule.name,
    mode: parts.mode,
    tests: parts.tests.map(toTest),
    exceptions: parts.exceptions.map(toTest),
    place: (placing?.action as Place | undefined) ?? "stay",
    folderId: placing?.action === "move" ? placing.folderId : null,
    markRead: actions.some((a) => a.action === "markRead"),
    flag: actions.some((a) => a.action === "flag"),
    stop,
  };
}

function toTest(condition: Parts["tests"][number]): RuleTest {
  const test = newTest(condition.type);
  switch (condition.type) {
    case "addressed":
      return { ...test, addressed: condition.how };
    case "attachments":
      return { ...test, attachments: condition.present };
    case "importance":
      return { ...test, importance: condition.level };
    default:
      return { ...test, matching: condition.matching, values: [...condition.values] };
  }
}
