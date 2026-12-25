import type { MessageDetail, Recipient } from "../features/mail/mail-api";
import type { RecipientSuggestion } from "../features/mail/suggestions-api";
import type { DemoAccount } from "./demo-accounts";
import { normalize } from "./demo-contacts";
import { say } from "./demo-text";

/** Erfundene Personen „vom Anbieter“, damit die Demo alle Herkünfte zeigt. */
const DEMO_PEOPLE: Recipient[] = [
  { name: say({ de: "Lea Brandt", en: "Leah Brand" }), address: say({ de: "lea.brandt@example.com", en: "leah.brand@example.com" }) },
  { name: "Leon Albers", address: "leon.albers@example.com" },
  { name: say({ de: "Besprechungsraum Elbe", en: "Lake meeting room" }), address: say({ de: "raum.elbe@example.com", en: "lake.room@example.com" }) },
];

/** Jedes getippte Wort beginnt ein Wort aus Name oder Adresse, wie im Rust-Kern. */
function matches(query: string, texts: (string | null)[]): boolean {
  const typed = normalize(query).split(/[^\p{L}\p{N}]+/u).filter(Boolean);
  const words = normalize(texts.filter(Boolean).join(" "))
    .split(/[^\p{L}\p{N}]+/u)
    .filter(Boolean);
  return typed.length > 0 && typed.every((t) => words.some((w) => w.startsWith(t)));
}

/**
 * Adressvorschläge der Demo, vereinfacht wie `src-tauri/src/commands/recipients.rs`:
 * erst Kontakte, dann Empfänger eigener Mails, dann Absender; ohne die eigene Adresse.
 */
export function demoSuggestions(
  query: string,
  limit: number,
  { account: { email: own }, contacts, messages }: DemoAccount,
  details: Readonly<Record<string, MessageDetail>>,
  sent: readonly Recipient[],
): RecipientSuggestion[] {
  const found = new Map<string, RecipientSuggestion & { score: number }>();
  const add = (r: Recipient, source: RecipientSuggestion["source"], score: number) => {
    const address = r.address?.trim();
    const key = address?.toLowerCase();
    if (!address || !key || key === own.toLowerCase() || !matches(query, [r.name, address])) {
      return;
    }
    const known = found.get(key);
    if (known) {
      known.score += score;
    } else {
      found.set(key, { name: r.name, address, source, score });
    }
  };
  for (const c of contacts) {
    for (const e of c.emailAddresses) {
      add({ name: c.name ?? e.name, address: e.address }, "contact", 20);
    }
  }
  for (const r of sent) {
    add(r, "recent", 10);
  }
  for (const m of messages) {
    if (m.fromAddress?.toLowerCase() === own.toLowerCase()) {
      const detail = details[m.id];
      for (const r of [...(detail?.toRecipients ?? []), ...(detail?.ccRecipients ?? [])]) {
        add(r, "recent", 10);
      }
    } else if (m.fromAddress) {
      add({ name: m.fromName, address: m.fromAddress }, "recent", 1);
    }
  }
  return [...found.values()]
    .sort((a, b) => b.score - a.score || (a.name ?? a.address).localeCompare(b.name ?? b.address))
    .slice(0, limit)
    .map(({ name, address, source }) => ({ name, address, source }));
}

/** „Vom Anbieter“: feste Personen, die zur Eingabe passen. */
export function demoPeople(query: string, limit: number): RecipientSuggestion[] {
  return DEMO_PEOPLE.filter((p) => matches(query, [p.name, p.address]))
    .slice(0, limit)
    .map((p) => ({ name: p.name, address: p.address ?? "", source: "directory" }));
}
