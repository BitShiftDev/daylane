import { texts } from "../../texts/texts";
import type { MessageSummary } from "../mail/mail-api";
import { conversationSubject } from "../mail/subject";
import {
  type RuleDraft,
  type RuleGroup,
  type RuleTest,
  isGroup,
  newDraft,
  newGroup,
  newTest,
} from "./rule-draft";
import type { RuleSuggestion } from "./rules-api";

/** Eine Bedingung aus der Mail, die der Editor mit einem Klick übernimmt. */
export interface RuleOffer {
  label: string;
  test: RuleTest;
}

/** Bei diesen Anbietern teilen sich Fremde eine Domain. */
const SHARED_DOMAINS =
  /^(?:(?:gmail|googlemail|icloud|me|mac|aol|proton|protonmail|mail|posteo|mailbox|web|freenet|t-online|arcor|online)\.[a-z]+|(?:gmx|outlook|hotmail|live|msn|yahoo)\.(?:co\.|com\.)?[a-z]+)$/;

/** Kürzer sagt ein Stück Betreff zu wenig aus. */
const MIN_SUBJECT = 4;

function test(change: Partial<RuleTest>): RuleTest {
  return { ...newTest(), ...change };
}

function fromAddress(address: string): RuleTest {
  return test({ field: "from", matching: "equals", values: [address] });
}

/** Lässt sich aus der Mail eine Regel machen? Nicht aus eigenen und solchen ohne Absender. */
export function canMakeRule(message: MessageSummary, ownAddress: string | null): boolean {
  const from = message.fromAddress?.trim().toLowerCase();
  return !!from && from !== ownAddress?.toLowerCase();
}

/** Entwurf für Mails dieses Absenders; `folderId` ist der Ordner, der dafür naheliegt. */
export function draftFromMail(message: MessageSummary, folderId: string | null): RuleDraft {
  return {
    ...newDraft(),
    conditions: newGroup("all", [fromAddress(message.fromAddress?.trim() ?? "")]),
    folderId,
  };
}

export function draftFromSuggestion({ address, place, folderId }: RuleSuggestion): RuleDraft {
  return {
    ...newDraft(),
    conditions: newGroup("all", [fromAddress(address)]),
    place,
    folderId: place === "move" ? folderId : null,
  };
}

/** Was sich aus der Mail sonst noch übernehmen lässt. */
export function offersFromMail(message: MessageSummary): RuleOffer[] {
  const t = texts.rules.editor.offers;
  const address = message.fromAddress?.trim() ?? "";
  const domain = address.split("@")[1]?.toLowerCase() ?? "";
  const subject = lastingSubject(message.subject);
  return [
    ...(address ? [{ label: t.address(address), test: fromAddress(address) }] : []),
    ...(domain && !SHARED_DOMAINS.test(domain)
      ? [
          {
            label: t.domain(domain),
            test: test({ field: "from", matching: "domain", values: [domain] }),
          },
        ]
      : []),
    ...(subject
      ? [{ label: t.subject(subject), test: test({ field: "subject", values: [subject] }) }]
      : []),
    ...(message.hasAttachments
      ? [{ label: t.attachment, test: test({ field: "attachments", attachments: true }) }]
      : []),
  ];
}

/** Steht die Bedingung schon da? */
export function hasOffer({ items }: RuleGroup, offer: RuleOffer): boolean {
  return items.some(
    (item) =>
      !isGroup(item) &&
      item.field === offer.test.field &&
      (item.field === "attachments"
        ? item.attachments === offer.test.attachments
        : item.matching === offer.test.matching && item.values.includes(offer.test.values[0])),
  );
}

/** Ergänzt die Bedingung; ein Absender ersetzt den bisherigen, denn beide zugleich engten nichts ein. */
export function takeOffer(group: RuleGroup, { test }: RuleOffer): RuleGroup {
  const own = { ...newTest(), ...test, key: newTest().key };
  const at = group.items.findIndex((item) => !isGroup(item) && item.field === test.field);
  if (test.field !== "from" || at === -1) {
    return { ...group, items: [...group.items, own] };
  }
  return { ...group, items: group.items.map((item, i) => (i === at ? own : item)) };
}

/**
 * Der Teil des Betreffs, der bei der nächsten Mail dieser Art wohl gleich
 * bleibt: ohne „AW:“ und das längste Stück ohne Zahlen, denn Nummern, Daten
 * und Beträge wechseln. Aus „Rechnung 4711 vom 12.12.“ wird „Rechnung“.
 */
export function lastingSubject(subject: string | null): string {
  const pieces = conversationSubject(subject)
    .split(/\S*\d\S*/)
    .map((piece) => piece.replace(/^[\s\p{P}\p{S}]+|[\s\p{P}\p{S}]+$/gu, ""));
  const longest = pieces.reduce((best, piece) => (piece.length > best.length ? piece : best), "");
  return longest.length >= MIN_SUBJECT ? longest : "";
}
