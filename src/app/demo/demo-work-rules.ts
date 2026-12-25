import type { MailRule } from "../features/rules/rules-api";
import type { DemoLogEntry } from "./demo-rules";
import { say } from "./demo-text";

/** Beispielregeln des Kontos der Arbeit; die erste hat schon eine Mail sortiert. */
export const WORK_RULES: readonly MailRule[] = [
  {
    id: "demo-rule-1",
    name: say({ de: "Tickets nach Projekte", en: "Tickets to Projects" }),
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
            items: [{ type: "from", matching: "contains", values: [say({
              de: "ticketsystem",
              en: "ticket system",
            }), "noreply@"] }],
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
  {
    id: "demo-rule-2",
    name: say({ de: "Gelesene Newsletter archivieren", en: "Archive read newsletters" }),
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
            items: [
              { type: "sender", kind: "automatic" },
              {
                type: "group",
                mode: "any",
                items: [
                  { type: "from", matching: "contains", values: ["newsletter"] },
                  { type: "body", matching: "contains", values: [say({ de: "abbestellen", en: "unsubscribe" }), say({ de: "abmelden", en: "opt out" })] },
                ],
              },
            ],
          },
        ],
      },
      actions: [{ action: "archive" }],
      stop: false,
      wait: { days: 7, onlyRead: true },
    },
    problem: null,
  },
];

export const WORK_RULE_LOG: readonly DemoLogEntry[] = [
  {
    id: 1,
    messageId: "tickets-sorted",
    runId: null,
    at: new Date(Date.now() - 4 * 3_600_000).toISOString(),
    steps: [
      {
        ruleId: "demo-rule-1",
        ruleName: say({ de: "Tickets nach Projekte", en: "Tickets to Projects" }),
        effects: ["move", "read"],
        because: [{ type: "from", matching: "contains", values: [say({
          de: "ticketsystem",
          en: "ticket system",
        }), "noreply@"] }],
      },
    ],
    from: "inbox-id",
    to: "projects-id",
    undone: false,
  },
];
