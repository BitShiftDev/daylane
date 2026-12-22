import type { FolderSummary } from "../mail/mail-api";
import { definitionParts, type TestField, type TextField } from "./rule-draft";
import type {
  Addressing,
  Condition,
  ImportanceLevel,
  RuleDefinition,
  RuleStep,
  TextMatch,
} from "./rules-api";

export interface Choice<T> {
  value: T;
  label: string;
}

export const FIELDS: readonly Choice<TestField>[] = [
  { value: "from", label: "Absender" },
  { value: "to", label: "Empfänger (An oder Cc)" },
  { value: "subject", label: "Betreff" },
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

/** Vergleiche, die zu einem Feld passen; eine Domain hat nur eine Adresse. */
export function matchingsFor(field: TextField): readonly Choice<TextMatch>[] {
  return field === "subject" ? MATCHINGS.filter((m) => m.value !== "domain") : MATCHINGS;
}

/** So viele Texte nennt eine Beschreibung einzeln. */
const SHOWN_VALUES = 3;

const FIELD_NAMES: Record<TestField, string> = {
  from: "Absender",
  to: "Empfänger",
  subject: "Betreff",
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
      return "";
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

/** Die Bedingungen als Satz, etwa „Betreff enthält „Rechnung“, außer Anhang fehlt“. */
export function describeWhen(definition: RuleDefinition): string {
  const parts = definitionParts(definition);
  if (!parts) {
    return "Verschachtelte Bedingungen";
  }
  const when = parts.tests.map(describeCondition).join(parts.mode === "all" ? " und " : " oder ");
  const except = parts.exceptions.map(describeCondition).join(" oder ");
  return capitalize(except ? `${when}, außer ${except}` : when);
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
  return parts.join(", ");
}

/** Was eine Regel getan hat, etwa „nach „Projekte“ verschoben, als gelesen markiert“. */
export function describeEffects({ effects }: RuleStep, toFolder: string | null): string {
  return effects
    .map((effect) => {
      switch (effect) {
        case "read":
          return "als gelesen markiert";
        case "flag":
          return "gekennzeichnet";
        case "move":
          return toFolder
            ? `nach „${toFolder}“ verschoben`
            : "in einen inzwischen gelöschten Ordner verschoben";
      }
    })
    .join(", ");
}

/** Warum die Regel zutraf, etwa „Absender enthält „noreply@““. */
export function describeBecause(step: RuleStep): string {
  return capitalize(step.because.map(describeCondition).join(" und "));
}

/** „1 Mail“, „1.200 Mails“. */
export function mailCount(count: number): string {
  return `${count.toLocaleString("de-DE")} ${count === 1 ? "Mail" : "Mails"}`;
}

/** Längster Name, den der Rust-Kern annimmt. */
const MAX_NAME = 100;

/** Name für eine Regel ohne eigenen: ihre erste Bedingung mit dem ersten Text. */
export function automaticName(definition: RuleDefinition | null): string {
  const first = definition && definitionParts(definition)?.tests[0];
  if (!first) {
    return "";
  }
  const short = "values" in first ? { ...first, values: first.values.slice(0, 1) } : first;
  const name = capitalize(describeCondition(short));
  return name.length > MAX_NAME ? `${name.slice(0, MAX_NAME - 1)}…` : name;
}
