import type {
  MailAction,
  MessageDetail,
  MessageSummary,
  Recipient,
} from "../features/mail/mail-api";
import { MAIL_CHANGES_EVENT } from "../features/mail/mail-store";
import { trashedFolders } from "../features/mail/folder-tree";
import {
  RULE_JOB_EVENT,
  type Condition,
  type HistoryItem,
  type MailRule,
  type RuleDefinition,
  type RuleEffect,
  type RuleEntry,
  type RuleHistory,
  type RuleHit,
  type RuleJob,
  type RulePreview,
  type RuleRun,
  type RuleStep,
  type RuleToLoad,
  type RuleWait,
  type TextCondition,
  type TidyPreview,
} from "../features/rules/rules-api";
import type { CommandError } from "../shared/command-error";
import { DEMO_CONTACTS } from "./demo-contacts";
import { DEMO_ACCOUNT, DEMO_DETAILS, DEMO_FOLDERS } from "./demo-data";
import { emitForAccount } from "./demo-events";

type Detail = (messageId: string) => MessageDetail;

/** So lange braucht die Demo je Mail beim Aufräumen, damit der Fortschritt zu sehen ist. */
const TIDY_DELAY_MS = 700;

/** Was die Regeln von der übrigen Demo brauchen. */
export interface DemoMailbox {
  messages: readonly MessageSummary[];
  detail: Detail;
  isPlanned: (messageId: string) => boolean;
  apply: (messageId: string, action: MailAction) => void;
  categorize: (messageId: string, add: string[], remove: string[]) => void;
}

/** Ein Eintrag im Protokoll, wie `rule_log` in der Datenbank. */
interface DemoLogEntry {
  id: number;
  messageId: string;
  runId: string | null;
  at: string;
  steps: RuleStep[];
  from: string;
  to: string | null;
  undone: boolean;
}

/** Eine Mail, wie die Bedingungen sie sehen. */
interface Facts {
  message: MessageSummary;
  detail: MessageDetail;
  /** Mailtext ohne HTML; `null`, solange er nicht geladen ist. */
  text: string | null;
}

interface Change {
  message: MessageSummary;
  steps: RuleStep[];
  to: string | null;
}

/**
 * Mail-Regeln im Demo-Modus: verwalten, Vorschau, Verlauf und Aufräumen,
 * angelehnt an `src-tauri/src/rules.rs` und `sync/rules.rs`. Neue Mails kommen
 * in der Demo keine an; eine schon sortierte steht im Verlauf.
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
  private nextId = 3;

  private log: DemoLogEntry[] = [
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
  private nextEntry = 2;
  private readonly runs: Pick<RuleRun, "id" | "at" | "ruleName" | "folder">[] = [];
  private currentJob: RuleJob | null = null;
  private cancelled = false;
  /** Mails, deren Text die Demo als schon geladen behandelt. */
  private readonly loaded = new Set(Object.keys(DEMO_DETAILS));

  constructor(private readonly mailbox: DemoMailbox) {}

  list(): MailRule[] {
    const trashed = trashedFolders(DEMO_FOLDERS);
    return this.rules.map((rule) => ({ ...rule, problem: problemOf(rule, trashed) }));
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
  ): RulePreview {
    const end = this.rules.findIndex((r) => r.id === id);
    const before = this.rules.slice(0, end === -1 ? undefined : end).filter((r) => r.enabled);
    const results = inbox.map((m) => matches(definition.when, this.facts(m)));
    const hits = inbox
      .filter((_, i) => results[i])
      .map((message): RuleHit => {
        // Eine wartende Regel ist nie vor einer dran, die sofort gilt.
        const earlier = before.find(
          (r) =>
            r.definition &&
            !r.definition.wait &&
            (r.definition.stop || (moves(r.definition) && moves(definition))) &&
            matches(r.definition.when, this.facts(message)),
        );
        return { message, preemptedBy: earlier?.name ?? null };
      });
    const withoutText = results.filter((r) => r === null).length;
    return { checked: inbox.length, matched: hits.length, withoutText, hits };
  }

  /** Regeln aus einer Sicherung kommen ans Ende. */
  import(rules: readonly RuleToLoad[]): number {
    for (const { name, enabled, definition } of rules) {
      this.enable(this.save(null, name, definition), enabled);
    }
    return rules.length;
  }

  usedCategories(): string[] {
    const counts = new Map<string, number>();
    for (const c of this.mailbox.messages.flatMap((m) => m.categories)) {
      counts.set(c, (counts.get(c) ?? 0) + 1);
    }
    return [...counts].sort((a, b) => b[1] - a[1]).map(([name]) => name);
  }

  history(ruleId: string | null, limit: number): RuleHistory {
    const ofRule = (e: DemoLogEntry) => !ruleId || e.steps.some((s) => s.ruleId === ruleId);
    const mails = this.log
      .filter((e) => e.runId === null && ofRule(e))
      .flatMap((e) => this.entry(e) ?? [])
      .map((entry): HistoryItem => ({ kind: "mail", entry }));
    const runs = this.runs.flatMap((run): HistoryItem[] => {
      const own = this.log.filter((e) => e.runId === run.id);
      const entries = own.flatMap((e) => this.entry(e) ?? []);
      return entries.length > 0 && own.some(ofRule)
        ? [
            {
              kind: "run",
              run: {
                ...run,
                total: entries.length,
                undone: entries.filter((e) => e.undone).length,
                undoable: entries.filter((e) => e.undoable).length,
              },
            },
          ]
        : [];
    });
    const at = (item: HistoryItem) => (item.kind === "mail" ? item.entry.at : item.run.at);
    const items = [...mails, ...runs].sort((a, b) => at(b).localeCompare(at(a)));
    return { items: items.slice(0, limit), more: items.length > limit };
  }

  runEntries(runId: string): RuleEntry[] {
    return this.log.filter((e) => e.runId === runId).flatMap((e) => this.entry(e) ?? []);
  }

  messageEntry(messageId: string): RuleEntry | null {
    return (
      this.log
        .filter((e) => e.messageId === messageId)
        .reverse()
        .map((e) => this.entry(e))
        .find((e) => e?.undoable) ?? null
    );
  }

  undoEntry(id: number): null | Promise<never> {
    const entry = this.log.find((e) => e.id === id);
    if (!entry || !this.undoOne(entry)) {
      return reject("Die Mail wurde inzwischen verändert und bleibt, wie sie ist.");
    }
    return null;
  }

  previewRun(ruleId: string | null, folderId: string): TidyPreview {
    const { checked, planned, withoutText, changes } = this.changes(ruleId, folderId);
    const byRule = this.rules.flatMap(({ id, name }) => {
      const count = changes.filter((c) => c.steps.some((s) => s.ruleId === id)).length;
      return count > 0 ? [{ name, count }] : [];
    });
    return {
      checked,
      planned,
      withoutText: withoutText.length,
      matched: changes.length,
      byRule,
      hits: changes.map(({ message, steps, to }) => ({ message, steps, toFolder: folderName(to) })),
    };
  }

  startRun(ruleId: string | null, folderId: string): RuleJob | Promise<never> {
    const { changes } = this.changes(ruleId, folderId);
    const run = {
      id: `demo-run-${this.nextEntry++}`,
      at: new Date().toISOString(),
      ruleName: this.rules.find((r) => r.id === ruleId)?.name ?? null,
      folder: folderName(folderId),
    };
    this.runs.push(run);
    return this.begin(
      run.id,
      "sort",
      changes.map((change) => () => {
        this.applyChange(change, run.id);
        return true;
      }),
    );
  }

  loadTexts(ruleId: string | null, folderId: string): RuleJob | Promise<never> {
    const { withoutText } = this.changes(ruleId, folderId);
    return this.begin(
      `demo-load-${this.nextEntry++}`,
      "load",
      withoutText.map((id) => () => {
        this.loaded.add(id);
        return true;
      }),
    );
  }

  undoRun(runId: string): RuleJob | Promise<never> {
    const entries = this.log.filter((e) => e.runId === runId && this.entry(e)?.undoable);
    return this.begin(
      runId,
      "undo",
      entries.map((e) => () => this.undoOne(e)),
    );
  }

  job(): RuleJob | null {
    return this.currentJob;
  }

  cancelJob(): null {
    this.cancelled = true;
    return null;
  }

  /** Arbeitet einen Schritt nach dem anderen ab und meldet ihn wie der Rust-Kern. */
  private begin(
    runId: string,
    kind: RuleJob["kind"],
    steps: (() => boolean)[],
  ): RuleJob | Promise<never> {
    if (this.currentJob?.status === "running") {
      return reject("Daylane räumt gerade schon Mails auf.");
    }
    this.cancelled = false;
    let job: RuleJob = { runId, kind, status: "running", total: steps.length, done: 0, changed: 0 };
    this.currentJob = job;
    const next = () => {
      const finished = job.done === steps.length;
      if (this.cancelled || finished) {
        job = { ...job, status: finished ? "done" : "cancelled" };
      } else {
        const changed = steps[job.done]();
        job = { ...job, done: job.done + 1, changed: job.changed + (changed ? 1 : 0) };
        setTimeout(next, TIDY_DELAY_MS);
      }
      this.currentJob = job;
      emitForAccount(RULE_JOB_EVENT, job);
      emitForAccount(MAIL_CHANGES_EVENT);
    };
    setTimeout(next, TIDY_DELAY_MS);
    return job;
  }

  private changes(
    ruleId: string | null,
    folderId: string,
  ): { checked: number; planned: number; withoutText: string[]; changes: Change[] } {
    const rules = this.rules.filter((r) => (ruleId ? r.id === ruleId : r.enabled));
    const messages = this.mailbox.messages
      .filter((m) => m.folderId === folderId)
      .sort((a, b) => (b.receivedAt ?? "").localeCompare(a.receivedAt ?? ""));
    const results = messages.map((m) => this.change(rules, m));
    const withoutText = messages.filter((_, i) => results[i] === "withoutText").map((m) => m.id);
    const all = results.filter((c) => c !== null && c !== "withoutText");
    const changes = all.filter((c) => !this.mailbox.isPlanned(c.message.id));
    return {
      checked: messages.length,
      planned: all.length - changes.length,
      withoutText,
      changes,
    };
  }

  private facts(message: MessageSummary): Facts {
    const detail = this.mailbox.detail(message.id);
    const text = this.loaded.has(message.id)
      ? detail.body.content.replace(/<[^>]*>/g, " ").replace(/\s+/g, " ").toLowerCase()
      : null;
    return { message, detail, text };
  }

  /** Wie `rules::evaluate`: Das erste Verschieben gewinnt, Markieren dürfen alle. */
  private change(rules: MailRule[], message: MessageSummary): Change | "withoutText" | null {
    const facts = this.facts(message);
    const steps: RuleStep[] = [];
    const done = new Set<RuleEffect>();
    const categories = new Set(message.categories);
    let to: string | null = null;
    for (const { id, name, definition } of rules) {
      if (!definition || (definition.wait && !isOver(definition.wait, message))) {
        continue;
      }
      const result = matches(definition.when, facts);
      if (result === null) {
        return "withoutText";
      }
      if (!result) {
        continue;
      }
      const effects: RuleEffect[] = [];
      const added: string[] = [];
      for (const action of definition.actions) {
        if (action.action === "categorize") {
          added.push(...action.categories.filter((c) => !categories.has(c)));
          added.forEach((c) => categories.add(c));
          if (added.length > 0) {
            effects.push("categorize");
          }
          continue;
        }
        const effect: RuleEffect =
          action.action === "markRead" ? "read" : action.action === "flag" ? "flag" : "move";
        if (done.has(effect)) {
          continue;
        }
        done.add(effect);
        if (effect === "move") {
          const target = destination(action);
          to = target === message.folderId ? null : target;
        }
        const changes =
          effect === "read" ? !message.isRead : effect === "flag" ? !message.isFlagged : to !== null;
        if (changes) {
          effects.push(effect);
        }
      }
      if (effects.length > 0) {
        steps.push({
          ruleId: id,
          ruleName: name,
          effects,
          because: reasons(definition.when, facts),
          ...(added.length > 0 ? { categories: added } : {}),
          ...(definition.wait ? { waited: definition.wait.days } : {}),
        });
      }
      if (definition.stop) {
        break;
      }
    }
    return steps.length > 0 ? { message, steps, to } : null;
  }

  private applyChange({ message, steps, to }: Change, runId: string): void {
    const effects = new Set(steps.flatMap((s) => s.effects));
    if (effects.has("read")) {
      this.mailbox.apply(message.id, { action: "markRead" });
    }
    if (effects.has("flag")) {
      this.mailbox.apply(message.id, { action: "flag" });
    }
    if (effects.has("categorize")) {
      this.mailbox.categorize(message.id, addedCategories(steps), []);
    }
    if (to) {
      this.mailbox.apply(message.id, { action: "move", folderId: to });
    }
    this.log.push({
      id: this.nextEntry++,
      messageId: message.id,
      runId,
      at: new Date().toISOString(),
      steps,
      from: message.folderId,
      to,
      undone: false,
    });
  }

  private undoOne(entry: DemoLogEntry): boolean {
    if (!this.entry(entry)?.undoable) {
      return false;
    }
    entry.undone = true;
    const effects = new Set(entry.steps.flatMap((s) => s.effects));
    if (entry.to) {
      this.mailbox.apply(entry.messageId, { action: "move", folderId: entry.from });
    }
    if (effects.has("read")) {
      this.mailbox.apply(entry.messageId, { action: "markUnread" });
    }
    if (effects.has("flag")) {
      this.mailbox.apply(entry.messageId, { action: "unflag" });
    }
    if (effects.has("categorize")) {
      this.mailbox.categorize(entry.messageId, [], addedCategories(entry.steps));
    }
    return true;
  }

  /** `null`, wenn es die Mail nicht mehr gibt. */
  private entry(e: DemoLogEntry): RuleEntry | null {
    const message = this.mailbox.messages.find((m) => m.id === e.messageId);
    if (!message) {
      return null;
    }
    const effects = new Set(e.steps.flatMap((s) => s.effects));
    const untouched = e.to
      ? message.folderId === e.to
      : (effects.has("read") && message.isRead) || (effects.has("flag") && message.isFlagged) ||
        addedCategories(e.steps).some((c) => message.categories.includes(c));
    return {
      id: e.id,
      message,
      at: e.at,
      steps: e.steps,
      fromFolder: folderName(e.from),
      toFolder: folderName(e.to),
      undone: e.undone,
      undoable: !e.undone && untouched,
    };
  }
}

function addedCategories(steps: readonly RuleStep[]): string[] {
  return steps.flatMap((s) => s.categories ?? []);
}

/** Wie `Wait::is_over` in `rules.rs`. */
function isOver({ days, onlyRead }: RuleWait, message: MessageSummary): boolean {
  const age = Date.now() - Date.parse(message.receivedAt ?? "");
  return age >= days * 86_400_000 && (message.isRead || !onlyRead) && !message.isFlagged;
}

function folderName(id: string | null): string | null {
  return DEMO_FOLDERS.find((f) => f.id === id)?.name ?? null;
}

/** Wie `Targets::destination` in `rules.rs`. */
function problemOf({ definition }: MailRule, trashed: ReadonlySet<string>): string | null {
  for (const action of definition?.actions ?? []) {
    if (action.action === "move") {
      if (trashed.has(action.folderId)) {
        return "Der Zielordner liegt in „Gelöschte Elemente“.";
      }
      if (folderName(action.folderId) === null) {
        return "Den Zielordner gibt es nicht mehr.";
      }
    }
  }
  return null;
}

function destination(action: RuleDefinition["actions"][number]): string | null {
  switch (action.action) {
    case "move":
      return action.folderId;
    case "archive":
      return DEMO_FOLDERS.find((f) => f.role === "archive")?.id ?? null;
    case "trash":
      return DEMO_FOLDERS.find((f) => f.role === "deleteditems")?.id ?? null;
    default:
      return null;
  }
}

/** Wie `reasons` in `rules.rs`: zutreffende Vergleiche außerhalb der Ausnahmen. */
function reasons(condition: Condition, facts: Facts): Condition[] {
  if (!matches(condition, facts)) {
    return [];
  }
  if (condition.type === "group") {
    return condition.mode === "none"
      ? []
      : condition.items.flatMap((c) => reasons(c, facts));
  }
  if ("values" in condition) {
    const values = condition.values.filter((v) =>
      matches({ ...condition, values: [v] }, facts),
    );
    return [{ ...condition, values }];
  }
  return [condition];
}

function reject(message: string): Promise<never> {
  return Promise.reject<never>({ kind: "invalid", message } satisfies CommandError);
}

function moves(definition: RuleDefinition): boolean {
  return definition.actions.some((a) => ["move", "archive", "trash"].includes(a.action));
}

/** Wie `Definition::names_sender` in Rust, für Regeln, die auch verschieben. */
export function coversSender({ definition }: MailRule, address: string, name: string | null): boolean {
  const names = (condition: Condition): boolean =>
    condition.type === "group"
      ? condition.mode !== "none" && condition.items.some(names)
      : condition.type === "from" && textMatches(condition, [address, name]);
  return definition !== null && moves(definition) && names(definition.when);
}

/** `null`: Ohne den Mailtext lässt es sich nicht sagen. */
function matches(condition: Condition, facts: Facts): boolean | null {
  const { message, detail, text } = facts;
  const own = (list: Recipient[]) => list.some((r) => r.address === DEMO_ACCOUNT.email);
  switch (condition.type) {
    case "group": {
      const results = condition.items.map((c) => matches(c, facts));
      // Ein einziges Ergebnis entscheidet: bei „alle“ ein Nein, sonst ein Ja.
      const decisive = condition.mode !== "all";
      if (results.includes(decisive)) {
        return condition.mode === "any";
      }
      return results.includes(null) ? null : condition.mode !== "any";
    }
    case "contact":
      return condition.known === isContact(message.fromAddress);
    case "sender":
      return message.fromPerson === (condition.kind === "person");
    case "body":
      return text === null ? null : textMatches(condition, [text]);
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

function isContact(address: string | null): boolean {
  const wanted = address?.toLowerCase();
  return DEMO_CONTACTS.some((c) =>
    c.emailAddresses.some((e) => e.address?.toLowerCase() === wanted),
  );
}
