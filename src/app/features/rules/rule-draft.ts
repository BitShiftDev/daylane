import type {
  Addressing,
  Condition,
  GroupMode,
  ImportanceLevel,
  MailRule,
  RuleAction,
  RuleDefinition,
  SenderKind,
  TextCondition,
  TextMatch,
} from "./rules-api";

export type TextField = TextCondition["type"];
export type TestField =
  | TextField
  | "addressed"
  | "attachments"
  | "importance"
  | "contact"
  | "sender";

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
  contact: boolean;
  sender: SenderKind;
}

/** Zeilen und Untergruppen, die zusammen beurteilt werden. */
export interface RuleGroup {
  key: number;
  mode: GroupMode;
  items: RuleNode[];
}

export type RuleNode = RuleTest | RuleGroup;

/** Wo die Mail am Ende liegt. */
export type Place = "stay" | "move" | "archive" | "trash";

/** Eine Regel, wie der Editor sie zeigt: Bedingungen und Ausnahmen. */
export interface RuleDraft {
  id: string | null;
  name: string;
  conditions: RuleGroup;
  /** Gruppe mit `none`; leer, wenn es keine Ausnahmen gibt. */
  exceptions: RuleGroup;
  place: Place;
  folderId: string | null;
  markRead: boolean;
  flag: boolean;
  categories: string[];
  /** Getippte Kategorie, die noch nicht übernommen ist; zählt trotzdem mit. */
  pendingCategory: string;
  /** Erst nach `days` Tagen statt beim Eintreffen. */
  waits: boolean;
  days: number;
  onlyRead: boolean;
  stop: boolean;
}

/** So viele Ebenen Untergruppen bietet der Editor an; der Rust-Kern nimmt nicht mehr. */
export const MAX_GROUP_LEVEL = 3;

/** Längste Wartezeit, die der Rust-Kern annimmt. */
export const MAX_WAIT_DAYS = 365;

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
    contact: true,
    sender: "automatic",
  };
}

export function newGroup(mode: GroupMode, items: RuleNode[] = []): RuleGroup {
  return { key: nextKey++, mode, items };
}

export function newDraft(): RuleDraft {
  return {
    id: null,
    name: "",
    conditions: newGroup("all", [newTest()]),
    exceptions: newGroup("none"),
    place: "move",
    folderId: null,
    markRead: false,
    flag: false,
    categories: [],
    pendingCategory: "",
    waits: false,
    days: 7,
    onlyRead: true,
    stop: false,
  };
}

export function isGroup(node: RuleNode): node is RuleGroup {
  return "items" in node;
}

export function isTextField(field: TestField): field is TextField {
  return field === "from" || field === "to" || field === "subject" || field === "body";
}

/** Einträge samt dem noch nicht übernommenen, ohne Leere und Doppelte. */
function collected(values: readonly string[], pending: string): string[] {
  return [...new Set([...values, pending].map((v) => v.trim()).filter(Boolean))];
}

export function isComplete(test: RuleTest): boolean {
  return !isTextField(test.field) || collected(test.values, test.pending).length > 0;
}

/**
 * Was im Editor noch fehlt, oder `null`. Den Rest prüft der Rust-Kern beim
 * Speichern.
 */
export function draftProblem(draft: RuleDraft): string | null {
  const { conditions, exceptions } = draft;
  if (conditions.items.length === 0) {
    return "Bitte mindestens eine Bedingung angeben.";
  }
  if (!allComplete(conditions) || !allComplete(exceptions)) {
    return "Bei einer Bedingung fehlt noch der Text.";
  }
  if (!demandsSomething(conditions)) {
    return "„Nichts davon“ reicht allein nicht: Es braucht auch eine Bedingung, die zutreffen muss.";
  }
  if (draft.waits && !hasValidDays(draft)) {
    return `Bitte zwischen 1 und ${MAX_WAIT_DAYS} Tagen warten.`;
  }
  if (draft.place === "move" && !draft.folderId) {
    return "Bitte einen Zielordner wählen.";
  }
  if (toActions(draft).length === 0 && !stops(draft)) {
    return "Bitte wählen, was mit den Mails geschehen soll.";
  }
  return null;
}

function allComplete({ items }: RuleGroup): boolean {
  return items.every((item) => (isGroup(item) ? allComplete(item) : isComplete(item)));
}

/** Spiegel von `has_positive` in `rules.rs`: Nur Ausnahmen träfen fast jede Mail. */
function demandsSomething(node: RuleNode): boolean {
  if (!isGroup(node)) {
    return true;
  }
  switch (node.mode) {
    case "all":
      return node.items.some(demandsSomething);
    case "any":
      return node.items.every(demandsSomething);
    case "none":
      return false;
  }
}

export function hasValidDays({ days }: RuleDraft): boolean {
  return Number.isInteger(days) && days >= 1 && days <= MAX_WAIT_DAYS;
}

/** Eine wartende Regel hält keine anderen auf; die waren da längst an der Reihe. */
function stops(draft: RuleDraft): boolean {
  return draft.stop && !draft.waits;
}

/** Die Definition zum Entwurf; unvollständige Zeilen und Angaben fehlen darin. */
export function toDefinition(draft: RuleDraft): RuleDefinition | null {
  const conditions = toCondition(draft.conditions);
  if (!conditions) {
    return null;
  }
  const exceptions = toCondition(draft.exceptions);
  return {
    version: 1,
    when: { type: "group", mode: "all", items: exceptions ? [conditions, exceptions] : [conditions] },
    actions: toActions(draft),
    stop: stops(draft),
    ...(draft.waits && hasValidDays(draft) ? { wait: { days: draft.days, onlyRead: draft.onlyRead } } : {}),
  };
}

/** `null`, wenn eine Zeile unvollständig ist oder von einer Gruppe nichts übrig bleibt. */
function toCondition(node: RuleNode): Condition | null {
  if (isGroup(node)) {
    const items = node.items.flatMap((item) => toCondition(item) ?? []);
    return items.length > 0 ? { type: "group", mode: node.mode, items } : null;
  }
  switch (node.field) {
    case "addressed":
      return { type: "addressed", how: node.addressed };
    case "attachments":
      return { type: "attachments", present: node.attachments };
    case "importance":
      return { type: "importance", level: node.importance };
    case "contact":
      return { type: "contact", known: node.contact };
    case "sender":
      return { type: "sender", kind: node.sender };
    default: {
      const values = collected(node.values, node.pending);
      return values.length > 0 ? { type: node.field, matching: node.matching, values } : null;
    }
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
  const categories = collected(draft.categories, draft.pendingCategory);
  if (categories.length > 0) {
    actions.push({ action: "categorize", categories });
  }
  if (draft.place === "archive" || draft.place === "trash") {
    actions.push({ action: draft.place });
  } else if (draft.place === "move" && draft.folderId) {
    actions.push({ action: "move", folderId: draft.folderId });
  }
  return actions;
}

type ConditionGroup = Extract<Condition, { type: "group" }>;

/**
 * Trennt Bedingungen und Ausnahmen, wie `toDefinition` sie zusammensetzt. Ein
 * anders gebauter Baum gilt als Ganzes als Bedingung.
 */
export function definitionParts({ when }: RuleDefinition): {
  conditions: ConditionGroup;
  exceptions: ConditionGroup | null;
} {
  if (when.type === "group" && when.mode === "all" && when.items.length <= 2) {
    const [conditions, exceptions = null] = when.items;
    if (
      conditions?.type === "group" &&
      conditions.mode !== "none" &&
      (exceptions === null || (exceptions.type === "group" && exceptions.mode === "none"))
    ) {
      return { conditions, exceptions };
    }
  }
  const whole = when.type === "group" && when.mode !== "none";
  return {
    conditions: whole ? when : { type: "group", mode: "all", items: [when] },
    exceptions: null,
  };
}

/** Entwurf zum Bearbeiten; `null`, wenn diese Version die Regel nicht lesen kann. */
export function toDraft({ id, name, definition }: MailRule): RuleDraft | null {
  if (!definition) {
    return null;
  }
  const { conditions, exceptions } = definitionParts(definition);
  const draft: RuleDraft = {
    ...newDraft(),
    id,
    name,
    conditions: toGroup(conditions),
    exceptions: exceptions ? toGroup(exceptions) : newGroup("none"),
    place: "stay",
    stop: definition.stop,
  };
  if (definition.wait) {
    draft.waits = true;
    draft.days = definition.wait.days;
    draft.onlyRead = definition.wait.onlyRead;
  }
  for (const action of definition.actions) {
    switch (action.action) {
      case "markRead":
        draft.markRead = true;
        break;
      case "flag":
        draft.flag = true;
        break;
      case "categorize":
        draft.categories = [...draft.categories, ...action.categories];
        break;
      case "move":
        draft.place = "move";
        draft.folderId = action.folderId;
        break;
      default:
        draft.place = action.action;
    }
  }
  return draft;
}

function toGroup({ mode, items }: ConditionGroup): RuleGroup {
  return newGroup(
    mode,
    items.map((item) => (item.type === "group" ? toGroup(item) : toTest(item))),
  );
}

function toTest(condition: Exclude<Condition, ConditionGroup>): RuleTest {
  const test = newTest(condition.type);
  switch (condition.type) {
    case "addressed":
      return { ...test, addressed: condition.how };
    case "attachments":
      return { ...test, attachments: condition.present };
    case "importance":
      return { ...test, importance: condition.level };
    case "contact":
      return { ...test, contact: condition.known };
    case "sender":
      return { ...test, sender: condition.kind };
    default:
      return { ...test, matching: condition.matching, values: [...condition.values] };
  }
}
