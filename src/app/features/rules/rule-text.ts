import type { FolderSummary } from "../mail/mail-api";
import { definitionParts, type TestField, type TextField } from "./rule-draft";
import type {
  Addressing,
  Condition,
  ImportanceLevel,
  RuleDefinition,
  RuleStep,
  SenderKind,
  TextMatch,
} from "./rules-api";

export interface Choice<T> {
  value: T;
  label: string;
}

export const FIELDS: readonly Choice<TestField>[] = [
  { value: "from", label: "Absender" },
  { value: "contact", label: "Meine Kontakte" },
  { value: "sender", label: "Art des Absenders" },
  { value: "to", label: "Empfänger (An oder Cc)" },
  { value: "subject", label: "Betreff" },
  { value: "body", label: "Mailtext" },
  { value: "addressed", label: "Meine Adresse" },
  { value: "attachments", label: "Anhang" },
  { value: "importance", label: "Wichtigkeit" },
];

const MATCHINGS: readonly Choice<TextMatch>[] = [
  { value: "contains", label: "enthält" },
  { value: "equals", label: "ist genau" },
  { value: "startsWith", label: "beginnt mit" },
  { value: "endsWith", label: "endet mit" },
  { value: "domain", label: "ist von der Domain" },
];

export const ADDRESSINGS: readonly Choice<Addressing>[] = [
  { value: "direct", label: "steht unter „An“" },
  { value: "copy", label: "steht nur unter „Cc“" },
  { value: "unlisted", label: "steht nicht dabei (Verteiler, Bcc)" },
];

export const ATTACHMENTS: readonly Choice<boolean>[] = [
  { value: true, label: "ist dabei" },
  { value: false, label: "fehlt" },
];

export const IMPORTANCES: readonly Choice<ImportanceLevel>[] = [
  { value: "high", label: "ist hoch" },
  { value: "normal", label: "ist normal" },
  { value: "low", label: "ist niedrig" },
];

export const CONTACTS: readonly Choice<boolean>[] = [
  { value: true, label: "enthalten den Absender" },
  { value: false, label: "enthalten den Absender nicht" },
];

export const SENDERS: readonly Choice<SenderKind>[] = [
  { value: "automatic", label: "automatisch verschickt" },
  { value: "person", label: "von einem Menschen" },
];

/** Vergleiche, die zu einem Feld passen; eine Domain hat nur eine Adresse. */
export function matchingsFor(field: TextField): readonly Choice<TextMatch>[] {
  switch (field) {
    case "body":
      return MATCHINGS.filter((m) => m.value === "contains");
    case "subject":
      return MATCHINGS.filter((m) => m.value !== "domain");
    default:
      return MATCHINGS;
  }
}

/** So viele Texte nennt eine Beschreibung einzeln. */
const SHOWN_VALUES = 3;

const FIELD_NAMES: Record<Exclude<TestField, "sender">, string> = {
  from: "Absender",
  to: "Empfänger",
  subject: "Betreff",
  body: "Mailtext",
  contact: "meine Kontakte",
  addressed: "meine Adresse",
  attachments: "Anhang",
  importance: "Wichtigkeit",
};

function label<T>(choices: readonly Choice<T>[], value: T): string {
  return choices.find((c) => c.value === value)?.label ?? "";
}

function describeCondition(condition: Condition): string {
  switch (condition.type) {
    case "group":
      return describeGroup(condition);
    case "contact":
      return `${FIELD_NAMES.contact} ${label(CONTACTS, condition.known)}`;
    case "sender":
      return label(SENDERS, condition.kind);
    case "addressed":
      return `${FIELD_NAMES.addressed} ${label(ADDRESSINGS, condition.how)}`;
    case "attachments":
      return `${FIELD_NAMES.attachments} ${label(ATTACHMENTS, condition.present)}`;
    case "importance":
      return `${FIELD_NAMES.importance} ${label(IMPORTANCES, condition.level)}`;
    default: {
      const quoted = condition.values.slice(0, SHOWN_VALUES).map((v) => `„${v}“`);
      const more = condition.values.length - quoted.length;
      const values = [...quoted, ...(more > 0 ? [`${more} weitere`] : [])].join(" oder ");
      return `${FIELD_NAMES[condition.type]} ${label(MATCHINGS, condition.matching)} ${values}`;
    }
  }
}

type Group = Extract<Condition, { type: "group" }>;

/** Die Teile einer Gruppe; Untergruppen mit mehreren Teilen stehen in Klammern. */
function describeItems({ mode, items }: Group): string {
  return items
    .map((item) => {
      const text = describeCondition(item);
      const bare = item.type !== "group" || item.mode === "none" || item.items.length < 2;
      return bare || items.length < 2 ? text : `(${text})`;
    })
    .join(mode === "all" ? " und " : " oder ");
}

function describeGroup(group: Group): string {
  return group.mode === "none" ? `nicht (${describeItems(group)})` : describeItems(group);
}

/** Die Bedingungen als Satz, etwa „Betreff enthält „Rechnung“, außer Anhang fehlt“. */
export function describeWhen(definition: RuleDefinition): string {
  const { conditions, exceptions } = definitionParts(definition);
  const when = describeItems(conditions);
  return capitalize(exceptions ? `${when}, außer ${describeItems(exceptions)}` : when);
}

/** „1 Tag“, „7 Tagen“ nach „nach“ oder „seit“. */
function dayCount(days: number): string {
  return `${days} ${days === 1 ? "Tag" : "Tagen"}`;
}

/** „Kategorie „A““, „Kategorien „A“ und „B““. */
function categoryList(categories: readonly string[]): string {
  const quoted = categories.map((c) => `„${c}“`);
  return quoted.length > 1
    ? `Kategorien ${quoted.slice(0, -1).join(", ")} und ${quoted.at(-1)}`
    : `Kategorie ${quoted[0]}`;
}

function capitalize(text: string): string {
  return text.charAt(0).toUpperCase() + text.slice(1);
}

/** Die Aktionen als Aufzählung, etwa „nach „Rechnungen“, als gelesen markieren“. */
export function describeThen(
  definition: RuleDefinition,
  folders: readonly FolderSummary[],
): string {
  const parts = definition.actions.map((action) => {
    switch (action.action) {
      case "markRead":
        return "als gelesen markieren";
      case "flag":
        return "kennzeichnen";
      case "categorize":
        return `${categoryList(action.categories)} vergeben`;
      case "archive":
        return "archivieren";
      case "trash":
        return "in den Papierkorb";
      case "move": {
        const folder = folders.find((f) => f.id === action.folderId);
        return folder ? `nach „${folder.name}“ verschieben` : "verschieben";
      }
    }
  });
  if (definition.stop) {
    parts.push("keine weiteren Regeln");
  }
  const text = parts.join(", ");
  const { wait } = definition;
  return wait ? `nach ${dayCount(wait.days)}${wait.onlyRead ? ", wenn gelesen" : ""}: ${text}` : text;
}

/** Was eine Regel getan hat, je Wirkung ein Teil; `moved` nennt den Ortswechsel. */
export function effectTexts({ effects, categories = [] }: RuleStep, moved: string): string[] {
  return effects.map((effect) => {
    switch (effect) {
      case "read":
        return "als gelesen markiert";
      case "flag":
        return "gekennzeichnet";
      case "categorize":
        return `mit ${categories.length === 1 ? "der" : "den"} ${categoryList(categories)} versehen`;
      case "move":
        return moved;
    }
  });
}

/** Was eine Regel getan hat, etwa „nach „Projekte“ verschoben, als gelesen markiert“. */
export function describeEffects(step: RuleStep, toFolder: string | null): string {
  const moved = toFolder
    ? `nach „${toFolder}“ verschoben`
    : "in einen inzwischen gelöschten Ordner verschoben";
  return effectTexts(step, moved).join(", ");
}

/** Warum die Regel zutraf, etwa „Absender enthält „noreply@“, 7 Tage gewartet“. */
export function describeBecause({ because, waited }: RuleStep): string {
  const reasons = because.map(describeCondition).join(" und ");
  const wait = waited ? `${waited} ${waited === 1 ? "Tag" : "Tage"} gewartet` : "";
  return capitalize([reasons, wait].filter(Boolean).join(", "));
}

/** „1 Mail“, „1.200 Mails“. */
export function mailCount(count: number): string {
  return `${count.toLocaleString("de-DE")} ${count === 1 ? "Mail" : "Mails"}`;
}

/** Warum Mails in einer Vorschau fehlen, deren Text Daylane noch nicht hat. */
export function missingText(count: number): string {
  return count === 1
    ? "Bei 1 Mail ist der Text noch nicht geladen, sie zählt hier nicht mit."
    : `Bei ${mailCount(count)} ist der Text noch nicht geladen, sie zählen hier nicht mit.`;
}

/** Längster Name, den der Rust-Kern annimmt. */
const MAX_NAME = 100;

/** Name für eine Regel ohne eigenen: ihre erste Bedingung mit dem ersten Text. */
export function automaticName(definition: RuleDefinition | null): string {
  const first = definition && firstTest(definitionParts(definition).conditions);
  if (!first) {
    return "";
  }
  const short = "values" in first ? { ...first, values: first.values.slice(0, 1) } : first;
  const name = capitalize(describeCondition(short));
  return name.length > MAX_NAME ? `${name.slice(0, MAX_NAME - 1)}…` : name;
}

/** Der erste Vergleich, der zutreffen muss. */
function firstTest(condition: Condition): Exclude<Condition, Group> | null {
  if (condition.type !== "group") {
    return condition;
  }
  if (condition.mode === "none") {
    return null;
  }
  for (const item of condition.items) {
    const test = firstTest(item);
    if (test) {
      return test;
    }
  }
  return null;
}
