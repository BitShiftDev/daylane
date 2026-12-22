import type { SavedFile } from "../features/mail/mail-api";
import type { MailRule, ReadRule, RuleAction, RuleDefinition } from "../features/rules/rules-api";
import type { CommandError } from "../shared/command-error";
import { DEMO_FOLDERS } from "./demo-data";

const FORMAT = "daylane-mail-rules";
const FILE_NAME = "Daylane-Regeln.json";

type FileAction = Exclude<RuleAction, { action: "move" }> | { action: "move"; folder: string[] };

interface FileRule {
  name: string;
  enabled: boolean;
  definition: Omit<RuleDefinition, "actions"> & { actions: FileAction[] };
}

/** Sichert Regeln als Download des Browsers, im selben Format wie `rule_file.rs`. */
export function exportRules(rules: readonly MailRule[]): SavedFile {
  const file = {
    format: FORMAT,
    version: 1,
    rules: rules.flatMap(({ name, enabled, definition }): FileRule[] =>
      definition
        ? [{ name, enabled, definition: { ...definition, actions: definition.actions.map(toFile) } }]
        : [],
    ),
  };
  const link = document.createElement("a");
  link.href = URL.createObjectURL(
    new Blob([`${JSON.stringify(file, null, 2)}\n`], { type: "application/json" }),
  );
  link.download = FILE_NAME;
  link.click();
  URL.revokeObjectURL(link.href);
  return { path: `~/Downloads/${FILE_NAME}`, name: FILE_NAME, canOpen: false };
}

export function readRules(
  content: string,
  present: readonly MailRule[],
): ReadRule[] | Promise<never> {
  const file = parse(content);
  if (file?.format !== FORMAT || !Array.isArray(file.rules)) {
    return Promise.reject<never>({
      kind: "invalid",
      message: "Das ist keine Sicherung von Daylane-Regeln.",
    } satisfies CommandError);
  }
  return file.rules.map(({ name, enabled, definition: stored }): ReadRule => {
    const missing = stored.actions.find((a) => a.action === "move" && !folderAt(a.folder));
    const definition = { ...stored, actions: stored.actions.map(fromFile) };
    return {
      name,
      enabled,
      definition,
      missingFolder: missing?.action === "move" ? missing.folder.join(" / ") : null,
      known: present.some((r) => JSON.stringify(r.definition) === JSON.stringify(definition)),
      problem: null,
    };
  });
}

function parse(content: string): { format?: string; rules?: FileRule[] } | null {
  try {
    return JSON.parse(content) as ReturnType<typeof parse>;
  } catch {
    return null;
  }
}

function toFile(action: RuleAction): FileAction {
  return action.action === "move" ? { action: "move", folder: pathOf(action.folderId) } : action;
}

function fromFile(action: FileAction): RuleAction {
  return action.action === "move"
    ? { action: "move", folderId: folderAt(action.folder) ?? "" }
    : action;
}

function pathOf(id: string): string[] {
  const folder = DEMO_FOLDERS.find((f) => f.id === id);
  return folder ? [...pathOf(folder.parentId ?? ""), folder.name] : [];
}

function folderAt(path: string[]): string | null {
  const wanted = path.join("\n").toLowerCase();
  return DEMO_FOLDERS.find((f) => pathOf(f.id).join("\n").toLowerCase() === wanted)?.id ?? null;
}
