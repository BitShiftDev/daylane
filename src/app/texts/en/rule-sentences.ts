import type { Addressing } from "../../features/rules/rules-api";
import type { ActionWords, ConditionWords, RuleSentences, StepWords } from "../de/rule-sentences";
import { formatList, plural } from "../format";

const FIELDS = {
  from: "the sender",
  to: "a recipient",
  subject: "the subject",
  body: "the message text",
};

const matchings = {
  contains: "contains",
  equals: "is exactly",
  startsWith: "starts with",
  endsWith: "ends with",
  domain: "is from the domain",
};
const NEGATED = {
  contains: "doesn’t contain",
  equals: "isn’t exactly",
  startsWith: "doesn’t start with",
  endsWith: "doesn’t end with",
  domain: "isn’t from the domain",
};
const addressings = {
  direct: "is in “To”",
  copy: "is only in “Cc”",
  unlisted: "isn’t listed (mailing list, Bcc)",
};
const contacts = { known: "include the sender", unknown: "don’t include the sender" };

const quoted = (text: string) => `“${text}”`;
const days = (n: number) => plural(n, { one: `${n} day`, other: `${n} days` });

/** Am Satzanfang groß, auch hinter einer Klammer. */
function capitalize(text: string): string {
  return text.replace(/^\(*./, (start) => start.toUpperCase());
}

/** Teile einer Aufzählung; `loose`: Einer zählt selbst etwas auf, dann trennt ein Komma vor dem Bindewort. */
interface Parts {
  link: "and" | "or";
  texts: string[];
  loose: boolean;
}

function join({ link, texts, loose }: Parts): string {
  return loose && texts.length > 1
    ? `${texts.slice(0, -1).join(", ")}, ${link} ${texts.at(-1)}`
    : formatList(texts, link === "and" ? "conjunction" : "disjunction");
}

const one = (text: string, loose = false): Parts => ({ link: "and", texts: [text], loose });

/** Fügt zusammen; Teile mit dem anderen Bindewort stehen in Klammern. */
function combine(link: Parts["link"], inner: readonly Parts[]): Parts {
  if (inner.length === 1) {
    return inner[0];
  }
  const fitting = inner.map((part) =>
    part.texts.length < 2 || part.link === link ? part : one(`(${join(part)})`),
  );
  return {
    link,
    texts: fitting.flatMap((part) => part.texts),
    loose: fitting.some((part) => part.loose),
  };
}

/**
 * Eine Bedingung oder ihr Gegenteil. „not (…)“ wäre kein Satz, deshalb verneint
 * jede Bedingung sich selbst, und in einer verneinten Gruppe wird aus „und“ „oder“
 * und umgekehrt.
 */
function parts(c: ConditionWords, not = false): Parts {
  switch (c.type) {
    case "group":
      return combine(
        (c.mode === "any") !== not ? "or" : "and",
        c.items.map((item) => parts(item, not !== (c.mode === "none"))),
      );
    case "contact":
      return one(`my contacts ${c.known !== not ? contacts.known : contacts.unknown}`);
    case "sender":
      return one((c.kind === "person") !== not ? "the sender is a person" : "the sender is automated");
    case "addressed":
      return not ? notAddressed(c.how) : one(`my address ${addressings[c.how]}`);
    case "attachments":
      return one(`the message has ${c.present !== not ? "an attachment" : "no attachment"}`);
    case "importance":
      return one(`the importance ${not ? "isn’t" : "is"} ${c.level}`);
    default: {
      const others = plural(c.more, { one: "1 other", other: `${c.more} others` });
      const values = [...c.values.map(quoted), ...(c.more > 0 ? [others] : [])];
      const text = formatList(values, "disjunction");
      // Bei mehreren Empfängern darf keiner passen.
      return not && c.type === "to"
        ? one(`no recipient ${matchings[c.matching]} ${text}`, values.length > 1)
        : one(`${FIELDS[c.type]} ${(not ? NEGATED : matchings)[c.matching]} ${text}`, values.length > 1);
    }
  }
}

function notAddressed(how: Addressing): Parts {
  switch (how) {
    case "direct":
      return one("my address isn’t in “To”");
    case "unlisted":
      return one("my address is listed");
    case "copy":
      // Das Gegenteil von „nur unter Cc“ ist zweierlei.
      return combine(
        "or",
        [addressings.direct, addressings.unlisted].map((place) => one(`my address ${place}`)),
      );
  }
}

function categoryList(categories: readonly string[]): string {
  return `${plural(categories.length, { one: "category", other: "categories" })} ${formatList(categories.map(quoted))}`;
}

/** `it` ist „the message“, bis der Satz sie einmal genannt hat. */
function action(a: ActionWords, it: string): string {
  switch (a.action) {
    case "markRead":
      return `mark ${it} as read`;
    case "flag":
      return `flag ${it}`;
    case "categorize":
      return `add the ${categoryList(a.categories)}${it === "it" ? "" : ` to ${it}`}`;
    case "archive":
      return `archive ${it}`;
    case "trash":
      return `move ${it} to ${a.folder}`;
    case "move":
      return a.folder === null ? `move ${it}` : `move ${it} to “${a.folder}”`;
  }
}

const several = (categories: readonly string[]) => categories.length > 1;

/** Je Wirkung ein Teil, hinter „was“ oder „will be“. */
function results(step: StepWords, toFolder: string | null): Parts {
  return {
    link: "and",
    texts: step.effects.map((effect) => {
      switch (effect) {
        case "read":
          return "marked as read";
        case "flag":
          return "flagged";
        case "categorize":
          return `given the ${categoryList(step.categories)}`;
        case "move":
          return toFolder ? `moved to “${toFolder}”` : "moved to a folder that has since been deleted";
      }
    }),
    loose: step.effects.includes("categorize") && several(step.categories),
  };
}

export const ruleSentences: RuleSentences = {
  fields: {
    from: "Sender",
    contact: "My contacts",
    sender: "Type of sender",
    to: "Recipient (To or Cc)",
    subject: "Subject",
    body: "Message text",
    addressed: "My address",
    attachments: "Attachment",
    importance: "Importance",
  },
  matchings,
  addressings,
  attachments: { present: "is included", missing: "is missing" },
  importances: { high: "is high", normal: "is normal", low: "is low" },
  contacts,
  senders: { automatic: "automated", person: "a person" },

  condition: (c) => capitalize(join(parts(c))),

  when: (conditions, exceptions) => {
    const when = join(parts(conditions));
    // Ausnahmen sind eine Gruppe mit `none`; hinter „unless“ stehen sie unverneint.
    return capitalize(
      exceptions ? `${when}, unless ${join(parts({ ...exceptions, mode: "any" }))}` : when,
    );
  },

  then: ({ actions, wait, stop }) => {
    const named = wait?.onlyRead === true;
    const texts = [
      ...actions.map((a, i) => action(a, named || i > 0 ? "it" : "the message")),
      ...(stop ? ["apply no further rules"] : []),
    ];
    const loose = actions.some((a) => a.action === "categorize" && several(a.categories));
    if (!wait) {
      return join({ link: "and", texts, loose });
    }
    return named
      ? `wait ${days(wait.days)} and, if the message has been read, ${join({ link: "and", texts, loose })}`
      : join({ link: "and", texts: [`wait ${days(wait.days)}`, ...texts], loose });
  },

  done: (step, toFolder) => join(results(step, toFolder)),
  wouldBeDone: (steps, toFolder) => {
    const all = steps.map((step) => results(step, toFolder));
    return `Will be ${join({
      link: "and",
      texts: all.flatMap((part) => part.texts),
      loose: all.some((part) => part.loose),
    })}`;
  },

  sorted: (rule, { effects, categories }, fromFolder, first) => {
    const texts = effects.map((effect, i) => {
      const it = first && i === 0 ? "this message" : "it";
      switch (effect) {
        case "read":
          return `marked ${it} as read`;
        case "flag":
          return `flagged ${it}`;
        case "categorize":
          return `added the ${categoryList(categories)} to ${it}`;
        case "move":
          return fromFolder ? `moved ${it} here from “${fromFolder}”` : `moved ${it} here`;
      }
    });
    const loose = effects.includes("categorize") && several(categories);
    return `The rule “${rule}” ${join({ link: "and", texts, loose })}`;
  },

  because: (conditions, waited) => {
    const wait = waited ? [one(`the rule waited ${days(waited)}`)] : [];
    const reasons = [...conditions.map((c) => parts(c)), ...wait];
    return reasons.length === 0 ? "" : join(combine("and", reasons));
  },
};
