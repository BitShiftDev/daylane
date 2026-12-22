import type { MessageDetail, MessageSummary, Recipient } from "../features/mail/mail-api";
import type {
  Condition,
  MailRule,
  RuleDefinition,
  RuleHit,
  RulePreview,
  TextCondition,
} from "../features/rules/rules-api";
import { DEMO_ACCOUNT } from "./demo-data";

type Detail = (messageId: string) => MessageDetail;

/**
 * Mail-Regeln im Demo-Modus: verwalten und Vorschau, angelehnt an
 * `src-tauri/src/rules.rs`. Neue Mails kommen in der Demo keine an, deshalb
 * sortieren die Regeln hier nichts.
 */
export class DemoRules {
  private rules: MailRule[] = [
    {
      id: "demo-rule-1",
      name: "Tickets nach Projekte",
      enabled: true,
      definition: {
        version: 1,
        when: {
          type: "group",
          mode: "all",
          items: [
            {
              type: "group",
              mode: "all",
              items: [{ type: "from", matching: "contains", values: ["ticketsystem", "noreply@"] }],
            },
            {
              type: "group",
              mode: "none",
              items: [{ type: "importance", level: "high" }],
            },
          ],
        },
        actions: [{ action: "markRead" }, { action: "move", folderId: "projects-id" }],
        stop: false,
      },
      problem: null,
    },
  ];
  private nextId = 2;

  list(): MailRule[] {
    return this.rules;
  }

  save(id: string | null, name: string, definition: RuleDefinition): string {
    if (id) {
      this.rules = this.rules.map((r) => (r.id === id ? { ...r, name, definition } : r));
      return id;
    }
    const created = `demo-rule-${this.nextId++}`;
    this.rules = [
      ...this.rules,
      { id: created, name, enabled: true, definition, problem: null },
    ];
    return created;
  }

  delete(id: string): null {
    this.rules = this.rules.filter((r) => r.id !== id);
    return null;
  }

  enable(id: string, enabled: boolean): null {
    this.rules = this.rules.map((r) => (r.id === id ? { ...r, enabled } : r));
    return null;
  }

  order(ids: string[]): null {
    this.rules = [...this.rules].sort((a, b) => ids.indexOf(a.id) - ids.indexOf(b.id));
    return null;
  }

  preview(
    id: string | null,
    definition: RuleDefinition,
    inbox: MessageSummary[],
    detail: Detail,
  ): RulePreview {
    const end = this.rules.findIndex((r) => r.id === id);
    const before = this.rules.slice(0, end === -1 ? undefined : end).filter((r) => r.enabled);
    const hits = inbox
      .filter((m) => matches(definition.when, m, detail(m.id)))
      .map((message): RuleHit => {
        const earlier = before.find(
          (r) =>
            r.definition &&
            (r.definition.stop || (moves(r.definition) && moves(definition))) &&
            matches(r.definition.when, message, detail(message.id)),
        );
        return { message, preemptedBy: earlier?.name ?? null };
      });
    return { checked: inbox.length, matched: hits.length, hits };
  }
}

function moves(definition: RuleDefinition): boolean {
  return definition.actions.some((a) => a.action !== "markRead" && a.action !== "flag");
}

function matches(condition: Condition, message: MessageSummary, detail: MessageDetail): boolean {
  const own = (list: Recipient[]) => list.some((r) => r.address === DEMO_ACCOUNT.email);
  switch (condition.type) {
    case "group": {
      const results = condition.items.map((c) => matches(c, message, detail));
      return condition.mode === "all"
        ? results.every(Boolean)
        : results.some(Boolean) === (condition.mode === "any");
    }
    case "attachments":
      return message.hasAttachments === condition.present;
    case "importance":
      // Die Beispielmails tragen keine Wichtigkeit.
      return condition.level === "normal";
    case "addressed": {
      const actual = own(detail.toRecipients)
        ? "direct"
        : own(detail.ccRecipients)
          ? "copy"
          : "unlisted";
      return actual === condition.how;
    }
    case "subject":
      return textMatches(condition, [message.subject]);
    case "from":
      return textMatches(condition, [message.fromAddress, message.fromName]);
    case "to":
      return textMatches(
        condition,
        [...detail.toRecipients, ...detail.ccRecipients].flatMap((r) => [r.address, r.name]),
      );
  }
}

function textMatches({ matching, values }: TextCondition, texts: (string | null)[]): boolean {
  return texts.some((raw) => {
    const text = (raw ?? "").trim().toLowerCase();
    return values.some((v) => {
      const value = v.trim().toLowerCase();
      switch (matching) {
        case "contains":
          return text.includes(value);
        case "equals":
          return text === value;
        case "startsWith":
          return text.startsWith(value);
        case "endsWith":
          return text.endsWith(value);
        case "domain": {
          const host = text.includes("@") ? text.slice(text.lastIndexOf("@") + 1) : "";
          const domain = value.replace(/^@+/, "");
          return host === domain || host.endsWith(`.${domain}`);
        }
      }
    });
  });
}
