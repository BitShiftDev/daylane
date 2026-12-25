import type { ActionWords, ConditionWords, StepWords } from "../../texts/de/rule-sentences";
import { texts } from "../../texts/texts";
import { trashName } from "../mail/folder-names";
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

/** Werte der Auswahllisten in ihrer Reihenfolge; die Texte dazu kommen erst beim Anzeigen. */
export const FIELDS: readonly TestField[] = [
  "from",
  "contact",
  "sender",
  "to",
  "subject",
  "body",
  "addressed",
  "attachments",
  "importance",
];
const MATCHINGS: readonly TextMatch[] = ["contains", "equals", "startsWith", "endsWith", "domain"];
const ADDRESSINGS: readonly Addressing[] = ["direct", "copy", "unlisted"];
const IMPORTANCES: readonly ImportanceLevel[] = ["high", "normal", "low"];
const SENDERS: readonly SenderKind[] = ["automatic", "person"];

export function labelled<T extends string>(
  values: readonly T[],
  labels: Readonly<Record<T, string>>,
): Choice<T>[] {
  return values.map((value) => ({ value, label: labels[value] }));
}

/** Vergleiche, die zu einem Feld passen; eine Domain hat nur eine Adresse. */
export function matchingsFor(field: TextField): readonly TextMatch[] {
  switch (field) {
    case "body":
      return ["contains"];
    case "subject":
      return MATCHINGS.filter((m) => m !== "domain");
    default:
      return MATCHINGS;
  }
}

/** Was sich im Editor hinter einem Feld auswählen lässt. */
export function choicesFor(field: TestField): readonly Choice<string | boolean>[] {
  const t = texts.ruleSentences;
  switch (field) {
    case "addressed":
      return labelled(ADDRESSINGS, t.addressings);
    case "attachments":
      return [
        { value: true, label: t.attachments.present },
        { value: false, label: t.attachments.missing },
      ];
    case "importance":
      return labelled(IMPORTANCES, t.importances);
    case "contact":
      return [
        { value: true, label: t.contacts.known },
        { value: false, label: t.contacts.unknown },
      ];
    case "sender":
      return labelled(SENDERS, t.senders);
    default:
      return labelled(matchingsFor(field), t.matchings);
  }
}

/** So viele Texte nennt eine Beschreibung einzeln. */
const SHOWN_VALUES = 3;

type Group = Extract<Condition, { type: "group" }>;
type GroupWords = Extract<ConditionWords, { type: "group" }>;

function groupWords(group: Group): GroupWords {
  return { ...group, items: group.items.map(conditionWords) };
}

function conditionWords(condition: Condition): ConditionWords {
  if (condition.type === "group") {
    return groupWords(condition);
  }
  if ("values" in condition) {
    const values = condition.values.slice(0, SHOWN_VALUES);
    return { ...condition, values, more: condition.values.length - values.length };
  }
  return condition;
}

function stepWords({ effects, categories = [] }: RuleStep): StepWords {
  return { effects, categories };
}

/** Die Bedingungen als Satz, etwa „Betreff enthält „Rechnung“, außer Anhang fehlt“. */
export function describeWhen(definition: RuleDefinition): string {
  const { conditions, exceptions } = definitionParts(definition);
  return texts.ruleSentences.when(groupWords(conditions), exceptions && groupWords(exceptions));
}

/** Die Aktionen als Aufzählung, etwa „nach „Rechnungen“, als gelesen markieren“. */
export function describeThen(
  { actions, wait, stop }: RuleDefinition,
  folders: readonly FolderSummary[],
): string {
  const words = actions.map((action): ActionWords => {
    switch (action.action) {
      case "move":
        return {
          action: "move",
          folder: folders.find((f) => f.id === action.folderId)?.name ?? null,
        };
      case "trash":
        return { action: "trash", folder: trashName(folders) };
      default:
        return action;
    }
  });
  return texts.ruleSentences.then({ actions: words, wait: wait ?? null, stop });
}

/** Was eine Regel getan hat, etwa „nach „Projekte“ verschoben, als gelesen markiert“. */
export function describeEffects(step: RuleStep, toFolder: string | null): string {
  return texts.ruleSentences.done(stepWords(step), toFolder);
}

/** Was mehrere Regeln zusammen an einer Mail ändern würden. */
export function describePlanned(steps: readonly RuleStep[], toFolder: string | null): string {
  return texts.ruleSentences.wouldBeDone(steps.map(stepWords), toFolder);
}

/** Satz in der offenen Mail, ohne Punkt; `first`: die erste von mehreren Regeln. */
export function describeSorted(step: RuleStep, fromFolder: string | null, first: boolean): string {
  return texts.ruleSentences.sorted(step.ruleName, stepWords(step), fromFolder, first);
}

/** Warum die Regel zutraf, etwa „Absender enthält „noreply@“, 7 Tage gewartet“. */
export function describeBecause({ because, waited }: RuleStep): string {
  return texts.ruleSentences.because(because.map(conditionWords), waited ?? null);
}

/** Längster Name, den der Rust-Kern annimmt. */
const MAX_NAME = 100;

/**
 * Name für eine Regel ohne eigenen: ihre erste Bedingung mit dem ersten Text.
 * Er wird in der Sprache der Oberfläche gespeichert und bleibt danach, wie er ist.
 */
export function automaticName(definition: RuleDefinition | null): string {
  const first = definition && firstTest(definitionParts(definition).conditions);
  if (!first) {
    return "";
  }
  const short = "values" in first ? { ...first, values: first.values.slice(0, 1) } : first;
  const name = texts.ruleSentences.condition(conditionWords(short));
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
