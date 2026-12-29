import { inEnglish } from "../../testing/language";
import { FOLDERS, folder } from "../../testing/mock-commands";
import {
  automaticName,
  describeBecause,
  describeEffects,
  describePlanned,
  describeSorted,
  describeThen,
  describeWhen,
} from "./rule-text";
import type { Condition, GroupMode, RuleAction, RuleDefinition, RuleStep } from "./rules-api";

type Group = Extract<Condition, { type: "group" }>;
const group = (mode: GroupMode, ...items: Condition[]): Group => ({ type: "group", mode, items });
const all = (...items: Condition[]) => group("all", ...items);
const any = (...items: Condition[]) => group("any", ...items);
const none = (...items: Condition[]) => group("none", ...items);

const from = (...values: string[]): Condition => ({ type: "from", matching: "contains", values });
const subject = (...values: string[]): Condition => ({ type: "subject", matching: "contains", values });
const ATTACHED: Condition = { type: "attachments", present: true };
const HIGH: Condition = { type: "importance", level: "high" };
const AUTOMATIC: Condition = { type: "sender", kind: "automatic" };
const STRANGER: Condition = { type: "contact", known: false };

function rule(conditions: Group, change: Partial<RuleDefinition> & { except?: Condition[] } = {}): RuleDefinition {
  const { except, ...rest } = change;
  return {
    version: 1,
    when: all(conditions, ...(except ? [none(...except)] : [])),
    actions: [],
    stop: false,
    ...rest,
  };
}
const when = (conditions: Group, ...except: Condition[]) =>
  describeWhen(rule(conditions, except.length > 0 ? { except } : {}));
const then = (actions: RuleAction[], change: Partial<RuleDefinition> = {}) =>
  describeThen(rule(all(HIGH), { actions, ...change }), FOLDERS);

describe("Regeln als englische Sätze", () => {
  inEnglish();

  it("nennen jede Bedingung", () => {
    const text = (type: "from" | "to" | "subject" | "body", matching: string): Condition =>
      ({ type, matching, values: ["x"] }) as Condition;
    const sentences: [Condition, string, string][] = [
      [text("from", "contains"), "The sender contains “x”", "The sender doesn’t contain “x”"],
      [text("from", "equals"), "The sender is exactly “x”", "The sender isn’t exactly “x”"],
      [text("from", "startsWith"), "The sender starts with “x”", "The sender doesn’t start with “x”"],
      [text("from", "endsWith"), "The sender ends with “x”", "The sender doesn’t end with “x”"],
      [text("from", "domain"), "The sender is from the domain “x”", "The sender isn’t from the domain “x”"],
      [text("to", "contains"), "A recipient contains “x”", "No recipient contains “x”"],
      [text("to", "domain"), "A recipient is from the domain “x”", "No recipient is from the domain “x”"],
      [text("subject", "contains"), "The subject contains “x”", "The subject doesn’t contain “x”"],
      [text("body", "contains"), "The message text contains “x”", "The message text doesn’t contain “x”"],
      [{ type: "contact", known: true }, "My contacts include the sender", "My contacts don’t include the sender"],
      [STRANGER, "My contacts don’t include the sender", "My contacts include the sender"],
      [AUTOMATIC, "The sender is automated", "The sender is a person"],
      [{ type: "sender", kind: "person" }, "The sender is a person", "The sender is automated"],
      [{ type: "addressed", how: "direct" }, "My address is in “To”", "My address isn’t in “To”"],
      [
        { type: "addressed", how: "copy" },
        "My address is only in “Cc”",
        "My address is in “To” or my address isn’t listed (mailing list, Bcc)",
      ],
      [
        { type: "addressed", how: "unlisted" },
        "My address isn’t listed (mailing list, Bcc)",
        "My address is listed",
      ],
      [ATTACHED, "The message has an attachment", "The message has no attachment"],
      [{ type: "attachments", present: false }, "The message has no attachment", "The message has an attachment"],
      [HIGH, "The importance is high", "The importance isn’t high"],
      [{ type: "importance", level: "normal" }, "The importance is normal", "The importance isn’t normal"],
      [{ type: "importance", level: "low" }, "The importance is low", "The importance isn’t low"],
    ];
    for (const [condition, plain, negated] of sentences) {
      expect(when(all(condition))).toBe(plain);
      expect(when(all(none(condition)))).toBe(negated);
    }
  });

  it("zählen Texte und Bedingungen auf", () => {
    expect(when(all(from("a", "b")))).toBe("The sender contains “a” or “b”");
    expect(when(all(from("a", "b", "c", "d")))).toBe("The sender contains “a”, “b”, “c” or 1 other");
    expect(when(all(from("a", "b", "c", "d", "e")))).toBe(
      "The sender contains “a”, “b”, “c” or 2 others",
    );
    expect(when(all(AUTOMATIC, ATTACHED))).toBe(
      "The sender is automated and the message has an attachment",
    );
    expect(when(any(AUTOMATIC, ATTACHED, HIGH))).toBe(
      "The sender is automated, the message has an attachment or the importance is high",
    );
    // Zählt ein Teil selbst etwas auf, trennt ein Komma vor dem Bindewort.
    expect(when(any(from("a", "b"), ATTACHED))).toBe(
      "The sender contains “a” or “b”, or the message has an attachment",
    );
  });

  it("hängen Ausnahmen mit „unless“ an", () => {
    expect(when(all(from("shop")), ATTACHED)).toBe(
      "The sender contains “shop”, unless the message has an attachment",
    );
    expect(when(all(from("shop")), ATTACHED, HIGH)).toBe(
      "The sender contains “shop”, unless the message has an attachment or the importance is high",
    );
    expect(when(all(from("shop")), all(ATTACHED, HIGH), STRANGER)).toBe(
      "The sender contains “shop”, unless (the message has an attachment and the importance is high) or my contacts don’t include the sender",
    );
  });

  it("setzen Gruppen in Klammern, wo „and“ und „or“ aufeinandertreffen", () => {
    expect(when(all(AUTOMATIC, any(STRANGER, subject("offer")), none(HIGH)))).toBe(
      "The sender is automated, (my contacts don’t include the sender or the subject contains “offer”) and the importance isn’t high",
    );
    expect(when(any(all(AUTOMATIC, any(ATTACHED, HIGH)), subject("offer")))).toBe(
      "(The sender is automated and (the message has an attachment or the importance is high)) or the subject contains “offer”",
    );
    // Dasselbe Bindewort braucht keine.
    expect(when(all(AUTOMATIC, all(ATTACHED, HIGH)))).toBe(
      "The sender is automated, the message has an attachment and the importance is high",
    );
  });

  it("verneinen Gruppen, ohne ihre Bedeutung zu ändern", () => {
    expect(when(all(AUTOMATIC, none(ATTACHED, HIGH)))).toBe(
      "The sender is automated, the message has no attachment and the importance isn’t high",
    );
    expect(when(all(AUTOMATIC, none(all(ATTACHED, HIGH))))).toBe(
      "The sender is automated and (the message has no attachment or the importance isn’t high)",
    );
    expect(when(all(AUTOMATIC, none(none(ATTACHED, HIGH))))).toBe(
      "The sender is automated and (the message has an attachment or the importance is high)",
    );
    expect(when(all(AUTOMATIC, none(subject("a", "b"))))).toBe(
      "The sender is automated, and the subject doesn’t contain “a” or “b”",
    );
  });

  it("sagen, was mit der Mail geschieht", () => {
    expect(then([{ action: "archive" }])).toBe("archive the message");
    expect(then([{ action: "flag" }])).toBe("flag the message");
    expect(then([{ action: "trash" }])).toBe("move the message to “Deleted Items”");
    expect(then([{ action: "move", folderId: "news-id" }])).toBe("move the message to “Newsletter”");
    expect(then([{ action: "move", folderId: "gone" }])).toBe("move the message");
    expect(then([{ action: "categorize", categories: ["Bills"] }])).toBe(
      "add the category “Bills” to the message",
    );
    expect(then([], { stop: true })).toBe("apply no further rules");
    expect(
      then([{ action: "markRead" }, { action: "flag" }, { action: "move", folderId: "news-id" }], {
        stop: true,
      }),
    ).toBe("mark the message as read, flag it, move it to “Newsletter” and apply no further rules");
    expect(
      then([{ action: "markRead" }, { action: "categorize", categories: ["A", "B"] }, { action: "archive" }]),
    ).toBe("mark the message as read, add the categories “A” and “B”, and archive it");
  });

  it("nennen den Papierkorb, wie er in der Ordnerliste heißt", () => {
    const german = [folder({ id: "t", name: "Gelöschte Elemente", role: "deleteditems" })];
    expect(describeThen(rule(all(HIGH), { actions: [{ action: "trash" }] }), german)).toBe(
      "move the message to “Gelöschte Elemente”",
    );
  });

  it("nennen die Wartezeit", () => {
    const wait = (days: number, onlyRead: boolean) => ({ wait: { days, onlyRead } });
    expect(then([{ action: "archive" }], wait(1, false))).toBe("wait 1 day and archive the message");
    expect(then([{ action: "archive" }], wait(7, true))).toBe(
      "wait 7 days and, if the message has been read, archive it",
    );
    expect(then([{ action: "flag" }, { action: "archive" }], wait(7, false))).toBe(
      "wait 7 days, flag the message and archive it",
    );
    expect(
      then([{ action: "categorize", categories: ["A", "B"] }, { action: "archive" }], wait(7, true)),
    ).toBe(
      "wait 7 days and, if the message has been read, add the categories “A” and “B”, and archive it",
    );
  });

  describe("im Rückblick", () => {
    const step = (change: Partial<RuleStep> = {}): RuleStep => ({
      ruleId: "r",
      ruleName: "Tickets",
      effects: ["move", "read"],
      because: [from("noreply@")],
      ...change,
    });

    it("sagen, was geschah und was geschähe", () => {
      expect(describeEffects(step(), "Projects")).toBe("moved to “Projects” and marked as read");
      expect(describeEffects(step(), null)).toBe(
        "moved to a folder that has since been deleted and marked as read",
      );
      const tagged = step({ effects: ["flag", "categorize"], categories: ["A", "B"] });
      expect(describeEffects(tagged, null)).toBe("flagged, and given the categories “A” and “B”");
      expect(describePlanned([step(), step({ effects: ["flag"] })], "Projects")).toBe(
        "Will be moved to “Projects”, marked as read and flagged",
      );
    });

    it("sprechen in der offenen Mail von „this message“ und dann von „it“", () => {
      expect(describeSorted(step(), "Inbox", true)).toBe(
        "The rule “Tickets” moved this message here from “Inbox” and marked it as read",
      );
      expect(describeSorted(step({ effects: ["flag"] }), "Inbox", false)).toBe(
        "The rule “Tickets” flagged it",
      );
      expect(
        describeSorted(step({ effects: ["categorize", "move"], categories: ["A"] }), null, true),
      ).toBe("The rule “Tickets” added the category “A” to this message and moved it here");
    });

    it("nennen den Grund", () => {
      expect(describeBecause(step())).toBe("the sender contains “noreply@”");
      expect(describeBecause(step({ because: [AUTOMATIC], waited: 1 }))).toBe(
        "the sender is automated and the rule waited 1 day",
      );
      expect(describeBecause(step({ because: [], waited: 7 }))).toBe("the rule waited 7 days");
      expect(describeBecause(step({ because: [] }))).toBe("");
    });
  });

  it("geben einer Regel ohne Namen einen englischen", () => {
    expect(automaticName(rule(all(from("a", "b"), HIGH)))).toBe("The sender contains “a”");
    expect(automaticName(rule(all(none(HIGH), AUTOMATIC)))).toBe("The sender is automated");
    expect(automaticName(rule(all(from("x".repeat(200)))))).toHaveLength(100);
  });

  describe("mit amerikanischem System", () => {
    inEnglish("en-US");

    it("setzen vor das letzte Glied ein Komma", () => {
      expect(when(all(from("a", "b", "c")))).toBe("The sender contains “a”, “b”, or “c”");
    });
  });
});
