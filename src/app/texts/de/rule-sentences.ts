import type {
  Condition,
  GroupMode,
  RuleAction,
  RuleEffect,
  RuleWait,
  TextCondition,
} from "../../features/rules/rules-api";
import { plural } from "../format";
import type { TextsLike } from "../texts-like";

/**
 * Eine Bedingung für einen Satz. Von langen Listen stehen nur die ersten Texte
 * in `values`, `more` zählt die übrigen.
 */
export type ConditionWords =
  | { type: "group"; mode: GroupMode; items: ConditionWords[] }
  | (TextCondition & { more: number })
  | Exclude<Condition, TextCondition | { type: "group" }>;

/** Eine Aktion für einen Satz, mit dem Namen statt der ID des Ordners. */
export type ActionWords =
  | Exclude<RuleAction, { action: "move" | "trash" }>
  /** `null`: Den Ordner gibt es nicht (mehr). */
  | { action: "move"; folder: string | null }
  /** Name samt Anführungszeichen, aus `trashName`. */
  | { action: "trash"; folder: string };

/** Was eine Regel tut; `stop`: Danach gelten keine weiteren. */
export interface RuleWords {
  actions: readonly ActionWords[];
  wait: RuleWait | null;
  stop: boolean;
}

/** Was eine Regel getan hat. */
export interface StepWords {
  effects: readonly RuleEffect[];
  categories: readonly string[];
}

/** Auswahl im Editor; auf Deutsch stehen dieselben Wörter im Satz. */
const matchings = {
  contains: "enthält",
  equals: "ist genau",
  startsWith: "beginnt mit",
  endsWith: "endet mit",
  domain: "ist von der Domain",
};
const addressings = {
  direct: "steht unter „An“",
  copy: "steht nur unter „Cc“",
  unlisted: "steht nicht dabei (Verteiler, Bcc)",
};
const attachments = { present: "ist dabei", missing: "fehlt" };
const importances = { high: "ist hoch", normal: "ist normal", low: "ist niedrig" };
const contacts = {
  known: "enthalten den Absender",
  unknown: "enthalten den Absender nicht",
};
const senders = { automatic: "automatisch verschickt", person: "von einem Menschen" };

/** So heißen die Felder im Satz. */
const FIELDS = { from: "Absender", to: "Empfänger", subject: "Betreff", body: "Mailtext" };

const quoted = (text: string) => `„${text}“`;

function capitalize(text: string): string {
  return text.charAt(0).toUpperCase() + text.slice(1);
}

function condition(c: ConditionWords): string {
  switch (c.type) {
    case "group":
      return c.mode === "none" ? `nicht (${items(c)})` : items(c);
    case "contact":
      return `meine Kontakte ${c.known ? contacts.known : contacts.unknown}`;
    case "sender":
      return senders[c.kind];
    case "addressed":
      return `meine Adresse ${addressings[c.how]}`;
    case "attachments":
      return `Anhang ${c.present ? attachments.present : attachments.missing}`;
    case "importance":
      return `Wichtigkeit ${importances[c.level]}`;
    default: {
      const values = [...c.values.map(quoted), ...(c.more > 0 ? [`${c.more} weitere`] : [])];
      return `${FIELDS[c.type]} ${matchings[c.matching]} ${values.join(" oder ")}`;
    }
  }
}

/** Eine Gruppe mit nur einem Teil sagt dasselbe wie der Teil selbst; „nichts davon“ bleibt. */
function unwrapped(c: ConditionWords): ConditionWords {
  return c.type === "group" && c.mode !== "none" && c.items.length === 1 ? unwrapped(c.items[0]) : c;
}

/** Die Teile einer Gruppe; Untergruppen mit mehreren Teilen stehen in Klammern. */
function items({ mode, items }: Extract<ConditionWords, { type: "group" }>): string {
  return items
    .map(unwrapped)
    .map((item) => {
      const text = condition(item);
      const bare = item.type !== "group" || item.mode === "none" || item.items.length < 2;
      return bare || items.length < 2 ? text : `(${text})`;
    })
    .join(mode === "all" ? " und " : " oder ");
}

/** „Kategorie „A““, „Kategorien „A“ und „B““. */
function categoryList(categories: readonly string[]): string {
  const names = categories.map(quoted);
  return names.length > 1
    ? `Kategorien ${names.slice(0, -1).join(", ")} und ${names.at(-1)}`
    : `Kategorie ${names[0]}`;
}

function action(a: ActionWords): string {
  switch (a.action) {
    case "markRead":
      return "als gelesen markieren";
    case "flag":
      return "kennzeichnen";
    case "categorize":
      return `${categoryList(a.categories)} vergeben`;
    case "archive":
      return "archivieren";
    case "trash":
      return "in den Papierkorb";
    case "move":
      return a.folder === null ? "verschieben" : `nach „${a.folder}“ verschieben`;
  }
}

/** Je Wirkung ein Teil; `moved` nennt den Ortswechsel. */
function effects({ effects, categories }: StepWords, moved: string): string[] {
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

function done(step: StepWords, toFolder: string | null): string {
  const moved = toFolder
    ? `nach „${toFolder}“ verschoben`
    : "in einen inzwischen gelöschten Ordner verschoben";
  return effects(step, moved).join(", ");
}

/** Bedingungen und Aktionen einer Regel: Auswahl im Editor und die Sätze daraus. */
export const ruleSentences = {
  fields: {
    from: "Absender",
    contact: "Meine Kontakte",
    sender: "Art des Absenders",
    to: "Empfänger (An oder Cc)",
    subject: "Betreff",
    body: "Mailtext",
    addressed: "Meine Adresse",
    attachments: "Anhang",
    importance: "Wichtigkeit",
  },
  matchings,
  addressings,
  attachments,
  importances,
  contacts,
  senders,

  /** Eine Bedingung für sich, auch als Name einer Regel ohne eigenen. */
  condition: (c: ConditionWords) => capitalize(condition(c)),

  /** Etwa „Betreff enthält „Rechnung“, außer Anhang fehlt“; von `exceptions` genügt eine. */
  when: (
    conditions: Extract<ConditionWords, { type: "group" }>,
    exceptions: Extract<ConditionWords, { type: "group" }> | null,
  ) => {
    const when = items(conditions);
    return capitalize(exceptions ? `${when}, außer ${items(exceptions)}` : when);
  },

  /** Hinter „Dann“, etwa „nach 7 Tagen, wenn gelesen: archivieren“. */
  then: ({ actions, wait, stop }: RuleWords) => {
    const text = [...actions.map(action), ...(stop ? ["keine weiteren Regeln"] : [])].join(", ");
    if (!wait) {
      return text;
    }
    const days = plural(wait.days, { one: `${wait.days} Tag`, other: `${wait.days} Tagen` });
    return `nach ${days}${wait.onlyRead ? ", wenn gelesen" : ""}: ${text}`;
  },

  /** Im Verlauf hinter dem Namen der Regel: „nach „Projekte“ verschoben, als gelesen markiert“. */
  done,
  /** In der Vorschau beim Aufräumen; `steps` je Regel, die etwas ändern würde. */
  wouldBeDone: (steps: readonly StepWords[], toFolder: string | null) =>
    `Wird ${steps.map((step) => done(step, toFolder)).join(", ")}`,

  /**
   * In der offenen Mail, ohne Punkt: „Regel „Tickets“ hat diese Mail aus
   * „Posteingang“ hierher verschoben“. `first`: die erste von mehreren Regeln.
   */
  sorted: (rule: string, step: StepWords, fromFolder: string | null, first: boolean) => {
    const parts = effects(
      step,
      fromFolder ? `aus „${fromFolder}“ hierher verschoben` : "hierher verschoben",
    );
    const what = parts.length > 1 ? `${parts.slice(0, -1).join(", ")} und ${parts.at(-1)}` : parts[0];
    return `Regel „${rule}“ hat ${first ? "diese Mail" : "sie"} ${what}`;
  },

  /**
   * Hinter „Grund:“, etwa „Absender enthält „noreply@“, 7 Tage gewartet“; `waited`
   * in Tagen. Leer, wenn es nichts zu nennen gibt.
   */
  because: (conditions: readonly ConditionWords[], waited: number | null) => {
    const reasons = conditions.map(condition).join(" und ");
    const wait = waited ? plural(waited, { one: `${waited} Tag`, other: `${waited} Tage` }) : "";
    return capitalize([reasons, wait && `${wait} gewartet`].filter(Boolean).join(", "));
  },
};

export type RuleSentences = TextsLike<typeof ruleSentences>;
