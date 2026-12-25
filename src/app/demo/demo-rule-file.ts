import type { FolderSummary, SavedFile } from "../features/mail/mail-api";
import type { MailRule, ReadRule, RuleAction, RuleDefinition } from "../features/rules/rules-api";
import type { CommandError } from "../shared/command-error";
import { say } from "./demo-text";

const FORMAT = "daylane-mail-rules";

type FileAction = Exclude<RuleAction, { action: "move" }> | { action: "move"; folder: string[] };

interface FileRule {
  name: string;
  enabled: boolean;
  definition: Omit<RuleDefinition, "actions"> & { actions: FileAction[] };
}

/** Wie `backup_file` in `src-tauri/src/texts/rules.rs`. */
const FILE_NAMES = { de: "Daylane-Regeln.json", en: "Daylane rules.json" };

/** Sichert Regeln als Download des Browsers, im selben Format wie `rule_file.rs`. */
export function exportRules(
  rules: readonly MailRule[],
  folders: readonly FolderSummary[],
): SavedFile {
  const file = {
    format: FORMAT,
    version: 1,
    rules: rules.flatMap(({ name, enabled, definition }): FileRule[] =>
      definition
        ? [{ name, enabled, definition: { ...definition, actions: definition.actions.map((a) => toFile(a, folders)) } }]
        : [],
    ),
  };
  const name = say(FILE_NAMES);
  const link = document.createElement("a");
  link.href = URL.createObjectURL(
    new Blob([`${JSON.stringify(file, null, 2)}\n`], { type: "application/json" }),
  );
  link.download = name;
  link.click();
  URL.revokeObjectURL(link.href);
  return { path: `~/Downloads/${name}`, name, canOpen: false };
}

export function readRules(
  content: string,
  present: readonly MailRule[],
  folders: readonly FolderSummary[],
): ReadRule[] | Promise<never> {
  const file = parse(content);
  if (file?.format !== FORMAT || !Array.isArray(file.rules)) {
    return Promise.reject<never>({
      kind: "invalid",
      message: say({
        de: "Das ist keine Sicherung von Daylane-Regeln.",
        en: "This is not a backup of Daylane rules.",
      }),
    } satisfies CommandError);
  }
  return file.rules.map(({ name, enabled, definition: stored }): ReadRule => {
    const missing = stored.actions.find((a) => a.action === "move" && !folderAt(a.folder, folders));
    const definition = { ...stored, actions: stored.actions.map((a) => fromFile(a, folders)) };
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

function toFile(action: RuleAction, folders: readonly FolderSummary[]): FileAction {
  return action.action === "move"
    ? { action: "move", folder: pathOf(action.folderId, folders) }
    : action;
}

function fromFile(action: FileAction, folders: readonly FolderSummary[]): RuleAction {
  return action.action === "move"
    ? { action: "move", folderId: folderAt(action.folder, folders) ?? "" }
    : action;
}

function pathOf(id: string, folders: readonly FolderSummary[]): string[] {
  const folder = folders.find((f) => f.id === id);
  return folder ? [...pathOf(folder.parentId ?? "", folders), folder.name] : [];
}

function folderAt(path: string[], folders: readonly FolderSummary[]): string | null {
  const wanted = path.join("\n").toLowerCase();
  return folders.find((f) => pathOf(f.id, folders).join("\n").toLowerCase() === wanted)?.id ?? null;
}
