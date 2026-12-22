import { Service } from "@angular/core";
import { invoke } from "@tauri-apps/api/core";

import type { MessageSummary } from "../mail/mail-api";

/** Spiegel der Typen in `src-tauri/src/rules.rs`. */
export type GroupMode = "all" | "any" | "none";
export type TextMatch = "contains" | "equals" | "startsWith" | "endsWith" | "domain";
export type ImportanceLevel = "low" | "normal" | "high";
export type Addressing = "direct" | "copy" | "unlisted";

/** Ein Vergleich mit Texten; bei mehreren `values` genügt einer. */
export interface TextCondition {
  type: "from" | "to" | "subject";
  matching: TextMatch;
  values: string[];
}

export type Condition =
  | { type: "group"; mode: GroupMode; items: Condition[] }
  | TextCondition
  | { type: "attachments"; present: boolean }
  | { type: "importance"; level: ImportanceLevel }
  | { type: "addressed"; how: Addressing };

export type RuleAction =
  | { action: "markRead" }
  | { action: "flag" }
  | { action: "archive" }
  | { action: "trash" }
  | { action: "move"; folderId: string };

export interface RuleDefinition {
  version: 1;
  when: Condition;
  actions: RuleAction[];
  /** Trifft die Regel zu, gelten die folgenden nicht mehr. */
  stop: boolean;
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
  /** Die neuesten Treffer. */
  hits: RuleHit[];
}

/** Tauri-Kommandos für die Mail-Regeln. */
@Service()
export class RulesApi {
  rules(): Promise<MailRule[]> {
    return invoke("mail_rules");
  }

  /** Ohne `id` entsteht eine neue Regel am Ende; zurück kommt ihre ID. */
  save(id: string | null, name: string, definition: RuleDefinition): Promise<string> {
    return invoke("save_mail_rule", { id, name, definition });
  }

  delete(id: string): Promise<void> {
    return invoke("delete_mail_rule", { id });
  }

  enable(id: string, enabled: boolean): Promise<void> {
    return invoke("enable_mail_rule", { id, enabled });
  }

  order(ids: string[]): Promise<void> {
    return invoke("order_mail_rules", { ids });
  }

  /** Welche Mails im Posteingang die Regel träfe; ändert nichts. */
  preview(id: string | null, definition: RuleDefinition): Promise<RulePreview> {
    return invoke("preview_mail_rule", { id, definition });
  }
}
