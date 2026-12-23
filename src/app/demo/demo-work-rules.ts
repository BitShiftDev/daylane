import type { MailRule } from "../features/rules/rules-api";
import type { DemoLogEntry } from "./demo-rules";

/** Beispielregeln des Kontos der Arbeit; die erste hat schon eine Mail sortiert. */
export const WORK_RULES: readonly MailRule[] = [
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
  {
    id: "demo-rule-2",
    name: "Gelesene Newsletter archivieren",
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
                  { type: "body", matching: "contains", values: ["abbestellen", "abmelden"] },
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
        ruleName: "Tickets nach Projekte",
        effects: ["move", "read"],
        because: [{ type: "from", matching: "contains", values: ["ticketsystem", "noreply@"] }],
      },
    ],
    from: "inbox-id",
    to: "projects-id",
    undone: false,
  },
];
