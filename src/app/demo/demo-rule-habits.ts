import type { MailAction, MessageSummary } from "../features/mail/mail-api";
import type { MailRule, RuleSuggestion } from "../features/rules/rules-api";
import { DEMO_ACCOUNT, DEMO_FOLDERS } from "./demo-data";

const INBOX = "inbox-id";

/** So oft hintereinander, wie `FILED` und `CLEARED` in `sync/rule_habits.rs`. */
const FILED = 3;
const CLEARED = 5;

interface Filing {
  address: string;
  name: string | null;
  folderId: string;
  unread: boolean;
}

/**
 * Vorschläge für Regeln im Demo-Modus, angelehnt an `sync/rule_habits.rs`.
 * Zwei Rechnungen gelten schon als nach „Projekte“ verschoben; mit der dritten
 * erscheint der Vorschlag.
 */
export class DemoRuleHabits {
  private filings: Filing[] = Array.from({ length: 2 }, () => ({
    address: "buchhaltung@example.org",
    name: "Buchhaltung",
    folderId: "projects-id",
    unread: false,
  }));
  private readonly declined = new Set<string>();

  /** `messages` sind die Mails, wie sie vor der Aktion waren. */
  remember(messages: readonly MessageSummary[], action: MailAction): void {
    const target = destination(action);
    const senders = new Map(messages.map((m) => [m.fromAddress?.toLowerCase(), m]));
    for (const [address, message] of senders) {
      if (!target || !address || address === DEMO_ACCOUNT.email) {
        continue;
      }
      if (target === INBOX && message.folderId !== INBOX) {
        const at = this.filings.findIndex((f) => f.address === address);
        this.filings = this.filings.filter((_, i) => i !== at);
      } else if (target !== INBOX && message.folderId === INBOX) {
        const unread = messages
          .filter((m) => m.fromAddress?.toLowerCase() === address)
          .every((m) => !m.isRead);
        const filing = { address, name: message.fromName, folderId: target, unread };
        this.filings = [filing, ...this.filings];
      }
    }
  }

  suggestion(
    names: (rule: MailRule, address: string, name: string | null) => boolean,
    rules: readonly MailRule[],
  ): RuleSuggestion | null {
    for (const address of new Set(this.filings.map((f) => f.address))) {
      const own = this.filings.filter((f) => f.address === address);
      const { folderId, name } = own[0];
      const end = own.findIndex((f) => f.folderId !== folderId);
      const streak = end === -1 ? own : own.slice(0, end);
      const role = DEMO_FOLDERS.find((f) => f.id === folderId)?.role ?? null;
      const habit =
        role === null
          ? streak.length >= FILED
          : (role === "archive" || role === "deleteditems") &&
            streak.length >= CLEARED &&
            streak.slice(0, CLEARED).every((f) => f.unread);
      if (habit && !this.declined.has(address) && !rules.some((r) => names(r, address, name))) {
        const place = role === null ? "move" : role === "archive" ? "archive" : "trash";
        return { address, name, place, folderId, count: streak.length };
      }
    }
    return null;
  }

  decline(address: string): null {
    this.declined.add(address);
    return null;
  }

  clear(): void {
    this.filings = [];
  }
}

function destination(action: MailAction): string | null {
  switch (action.action) {
    case "archive":
      return "archive-id";
    case "delete":
      return "deleted-id";
    case "move":
      return action.folderId;
    default:
      return null;
  }
}
