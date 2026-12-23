import { Service } from "@angular/core";
import { invoke } from "@tauri-apps/api/core";

import type { MessageSummary, SavedFile } from "../mail/mail-api";

/** Spiegel der Typen in `src-tauri/src/rules.rs`. */
export type GroupMode = "all" | "any" | "none";
export type TextMatch = "contains" | "equals" | "startsWith" | "endsWith" | "domain";
export type ImportanceLevel = "low" | "normal" | "high";
export type Addressing = "direct" | "copy" | "unlisted";
export type SenderKind = "person" | "automatic";

/** Ein Vergleich mit Texten; bei mehreren `values` genügt einer. */
export interface TextCondition {
  type: "from" | "to" | "subject" | "body";
  matching: TextMatch;
  values: string[];
}

export type Condition =
  | { type: "group"; mode: GroupMode; items: Condition[] }
  | TextCondition
  | { type: "attachments"; present: boolean }
  | { type: "importance"; level: ImportanceLevel }
  | { type: "addressed"; how: Addressing }
  /** Steht die Adresse des Absenders in den Kontakten? */
  | { type: "contact"; known: boolean }
  | { type: "sender"; kind: SenderKind };

export type RuleAction =
  | { action: "markRead" }
  | { action: "flag" }
  | { action: "categorize"; categories: string[] }
  | { action: "archive" }
  | { action: "trash" }
  | { action: "move"; folderId: string };

/** Die Regel greift erst einige Tage nach dem Eintreffen. */
export interface RuleWait {
  days: number;
  /** Nur Mails, die bis dahin gelesen sind. */
  onlyRead: boolean;
}

export interface RuleDefinition {
  version: 1;
  when: Condition;
  actions: RuleAction[];
  /** Trifft die Regel zu, gelten die folgenden nicht mehr. */
  stop: boolean;
  /** Fehlt, wenn die Regel sofort gilt; verträgt sich nicht mit `stop`. */
  wait?: RuleWait;
}

export interface MailRule {
  id: string;
  name: string;
  enabled: boolean;
  /** `null`, wenn diese Version von Daylane die Regel nicht lesen kann. */
  definition: RuleDefinition | null;
  /** Warum die Regel gerade nichts tut, etwa weil ihr Zielordner fehlt. */
  problem: string | null;
}

/** Eine vorhandene Mail, auf die die Bedingungen zutreffen. */
export interface RuleHit {
  message: MessageSummary;
  /** Name der früheren Regel, die dieser hier zuvorkommt. */
  preemptedBy: string | null;
}

export interface RulePreview {
  /** Geprüfte Mails im Posteingang. */
  checked: number;
  matched: number;
  /** Nicht zu beurteilende Mails, deren Text noch nicht geladen ist. */
  withoutText: number;
  /** Die neuesten Treffer. */
  hits: RuleHit[];
}

export type RuleEffect = "read" | "flag" | "categorize" | "move";

/** Anteil einer Regel an dem, was mit einer Mail geschah. */
export interface RuleStep {
  ruleId: string;
  /** Name zu diesem Zeitpunkt. */
  ruleName: string;
  effects: RuleEffect[];
  /** Vergebene Kategorien, falls es welche gab. */
  categories?: string[];
  /** Bedingungen, die dafür zutrafen. */
  because: Condition[];
  /** So viele Tage nach dem Eintreffen, falls die Regel gewartet hat. */
  waited?: number;
}

/** Was die Regeln an einer Mail geändert haben. */
export interface RuleEntry {
  id: number;
  /** Die Mail, wie sie jetzt ist. */
  message: MessageSummary;
  at: string;
  steps: RuleStep[];
  /** Namen der Ordner; `null`, wenn es sie nicht mehr gibt oder nichts verschoben wurde. */
  fromFolder: string | null;
  toFolder: string | null;
  undone: boolean;
  /** Die Mail ist noch so, wie die Regeln sie hinterlassen haben. */
  undoable: boolean;
}

/** Ein Lauf über vorhandene Mails. */
export interface RuleRun {
  id: string;
  at: string;
  /** `null`: alle aktiven Regeln. */
  ruleName: string | null;
  folder: string | null;
  total: number;
  undone: number;
  undoable: number;
}

export type HistoryItem = { kind: "mail"; entry: RuleEntry } | { kind: "run"; run: RuleRun };

export interface RuleHistory {
  /** Neueste zuerst. */
  items: HistoryItem[];
  more: boolean;
}

/** Eine vorhandene Mail und was mit ihr geschähe. */
export interface TidyHit {
  message: MessageSummary;
  steps: RuleStep[];
  /** Name des Zielordners; `null`: Sie bleibt liegen. */
  toFolder: string | null;
}

export interface TidyPreview {
  checked: number;
  /** Eingeplante Mails, die deshalb liegen bleiben. */
  planned: number;
  /** Nicht zu beurteilende Mails, deren Text noch nicht geladen ist. */
  withoutText: number;
  matched: number;
  /** Wie viele Mails jede Regel verändern würde. */
  byRule: { name: string; count: number }[];
  /** Die neuesten Treffer. */
  hits: TidyHit[];
}

/** Stand des laufenden oder zuletzt beendeten Laufs, Spiegel von `RuleJob` in Rust. */
export interface RuleJob {
  runId: string;
  /** `load`: holt Mailtexte, die eine Regel zum Prüfen braucht. */
  kind: "sort" | "undo" | "load";
  /** `waiting`: Der Anbieter ist nicht erreichbar oder drosselt; es geht von selbst weiter. */
  status: "running" | "waiting" | "done" | "cancelled" | "failed";
  total: number;
  /** Schon geprüfte Mails. */
  done: number;
  /** Davon tatsächlich verändert; bei `load` geladen. */
  changed: number;
}

/** Eine Regel, die sich lohnen könnte, weil jemand immer wieder gleich aufräumt. */
export interface RuleSuggestion {
  address: string;
  name: string | null;
  place: "move" | "archive" | "trash";
  folderId: string;
  /** So oft hintereinander kam das zuletzt vor. */
  count: number;
}

/** Eine Regel aus einer Datei, vor dem Laden. */
export interface ReadRule {
  name: string;
  enabled: boolean;
  /** `null`, wenn diese Version von Daylane die Regel nicht lesen kann. */
  definition: RuleDefinition | null;
  /** Pfad des Zielordners, den es hier nicht gibt; leer, wenn er schon beim Sichern fehlte. */
  missingFolder: string | null;
  /** Eine Regel mit denselben Bedingungen und Aktionen gibt es schon. */
  known: boolean;
  /** Warum sie sich nicht laden lässt. */
  problem: string | null;
}

export interface RuleToLoad {
  name: string;
  enabled: boolean;
  definition: RuleDefinition;
}

/** Ereignis bei jedem Fortschritt eines Laufs; Spiegel von `RULE_JOB_EVENT`. */
export const RULE_JOB_EVENT = "rule-job";

/** Tauri-Kommandos für die Mail-Regeln. */
@Service()
export class RulesApi {
  rules(accountId: string): Promise<MailRule[]> {
    return invoke("mail_rules", { accountId });
  }

  /** Ohne `id` entsteht eine neue Regel am Ende; zurück kommt ihre ID. */
  save(
    accountId: string,
    id: string | null,
    name: string,
    definition: RuleDefinition,
  ): Promise<string> {
    return invoke("save_mail_rule", { accountId, id, name, definition });
  }

  delete(accountId: string, id: string): Promise<void> {
    return invoke("delete_mail_rule", { accountId, id });
  }

  enable(accountId: string, id: string, enabled: boolean): Promise<void> {
    return invoke("enable_mail_rule", { accountId, id, enabled });
  }

  order(accountId: string, ids: string[]): Promise<void> {
    return invoke("order_mail_rules", { accountId, ids });
  }

  /** Welche Mails im Posteingang die Regel träfe; ändert nichts. */
  preview(accountId: string, id: string | null, definition: RuleDefinition): Promise<RulePreview> {
    return invoke("preview_mail_rule", { accountId, id, definition });
  }

  /** Kategorien, die in Mails und Kontakten schon vorkommen, häufige zuerst. */
  usedCategories(accountId: string): Promise<string[]> {
    return invoke("used_categories", { accountId });
  }

  /** Höchstens ein Vorschlag; `null`, wenn es keinen gibt oder Vorschläge abgeschaltet sind. */
  suggestion(accountId: string): Promise<RuleSuggestion | null> {
    return invoke("rule_suggestion", { accountId });
  }

  declineSuggestion(accountId: string, address: string): Promise<void> {
    return invoke("decline_rule_suggestion", { accountId, address });
  }

  /** Eigener Ordner, in dem die meisten Mails dieses Absenders liegen. */
  senderFolder(accountId: string, address: string): Promise<string | null> {
    return invoke("sender_folder", { accountId, address });
  }

  /** Sichert alle Regeln als Datei im Download-Ordner. */
  exportRules(accountId: string): Promise<SavedFile> {
    return invoke("export_mail_rules", { accountId });
  }

  /** Liest den Inhalt einer Sicherung; ändert nichts. */
  readRules(accountId: string, content: string): Promise<ReadRule[]> {
    return invoke("read_mail_rules", { accountId, content });
  }

  /** Legt die Regeln am Ende an, alle oder keine; zurück kommt ihre Zahl. */
  importRules(accountId: string, rules: readonly RuleToLoad[]): Promise<number> {
    return invoke("import_mail_rules", { accountId, rules });
  }

  /** Was die Regeln getan haben; mit `ruleId` nur diese Regel. */
  history(accountId: string, ruleId: string | null, limit: number): Promise<RuleHistory> {
    return invoke("rule_history", { accountId, ruleId, limit });
  }

  /** Die Mails eines Laufs, neueste zuerst. */
  runEntries(accountId: string, runId: string, limit: number): Promise<RuleEntry[]> {
    return invoke("rule_run_entries", { accountId, runId, limit });
  }

  /** Warum eine Mail ist, wo und wie sie ist; `null`, wenn das an keiner Regel liegt. */
  messageEntry(accountId: string, messageId: string): Promise<RuleEntry | null> {
    return invoke("message_rule_entry", { accountId, messageId });
  }

  undoEntry(accountId: string, id: number): Promise<void> {
    return invoke("undo_rule_entry", { accountId, id });
  }

  /** Was Regeln an den Mails eines Ordners ändern würden; ohne `ruleId` alle aktiven. */
  previewRun(accountId: string, ruleId: string | null, folderId: string): Promise<TidyPreview> {
    return invoke("preview_rule_run", { accountId, ruleId, folderId });
  }

  startRun(accountId: string, ruleId: string | null, folderId: string): Promise<RuleJob> {
    return invoke("start_rule_run", { accountId, ruleId, folderId });
  }

  /** Lädt die Texte, ohne die sich Mails des Ordners nicht beurteilen lassen. */
  loadTexts(accountId: string, ruleId: string | null, folderId: string): Promise<RuleJob> {
    return invoke("load_rule_texts", { accountId, ruleId, folderId });
  }

  undoRun(accountId: string, runId: string): Promise<RuleJob> {
    return invoke("undo_rule_run", { accountId, runId });
  }

  job(accountId: string): Promise<RuleJob | null> {
    return invoke("rule_job", { accountId });
  }

  cancelJob(accountId: string): Promise<void> {
    return invoke("cancel_rule_job", { accountId });
  }
}
