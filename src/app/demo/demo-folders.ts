import { foldersBelow, trashedFolders } from "../features/mail/folder-tree";
import type { FolderOrigin, FolderSummary, MessageSummary } from "../features/mail/mail-api";
import type { CommandError } from "../shared/command-error";
import { DEMO_FOLDERS } from "./demo-data";

const ROOT = "root";

function invalid(message: string): CommandError {
  return { kind: "invalid", message };
}

/** Ordner anlegen, umbenennen und löschen im Demo-Modus, wie `sync/folder_ops.rs`. */
export class DemoFolders {
  private nextId = 1;

  constructor(private readonly messages: MessageSummary[]) {}

  create(parentId: string | null, name: string): string {
    const parent = parentId ?? ROOT;
    const folder: FolderSummary = {
      id: `demo-folder-${this.nextId++}`,
      parentId: parent,
      name: freeName(name, parent, null),
      role: null,
      unreadCount: 0,
      totalCount: 0,
    };
    DEMO_FOLDERS.push(folder);
    return folder.id;
  }

  rename(folderId: string, name: string): void {
    const folder = find(folderId);
    folder.name = freeName(name, folder.parentId, folderId);
  }

  trash(folderId: string): FolderOrigin {
    const folder = find(folderId);
    const origin = {
      name: folder.name,
      parentId: folder.parentId === ROOT ? null : folder.parentId,
    };
    const trashId = DEMO_FOLDERS.find((f) => f.role === "deleteditems")!.id;
    for (let n = 2; isTaken(folder.name, trashId, folderId); n++) {
      folder.name = `${origin.name} (${n})`;
    }
    folder.parentId = trashId;
    return origin;
  }

  restore(folderId: string, parentId: string | null, name: string): void {
    const folder = find(folderId);
    const parent =
      parentId !== null &&
      DEMO_FOLDERS.some((f) => f.id === parentId) &&
      !trashedFolders(DEMO_FOLDERS).has(parentId)
        ? parentId
        : ROOT;
    folder.name = freeName(name, parent, folderId);
    folder.parentId = parent;
  }

  delete(folderId: string): void {
    const gone = new Set([...foldersBelow(DEMO_FOLDERS, folderId), folderId]);
    remove(DEMO_FOLDERS, (f) => gone.has(f.id));
    remove(this.messages, (m) => gone.has(m.folderId));
  }
}

/** Papierkorb und Junk samt den Ordnern darunter. */
export function discardedFolders(): ReadonlySet<string> {
  const roots = DEMO_FOLDERS.filter((f) => f.role === "deleteditems" || f.role === "junkemail");
  return new Set(roots.flatMap((f) => [f.id, ...foldersBelow(DEMO_FOLDERS, f.id)]));
}

function find(folderId: string): FolderSummary {
  const folder = DEMO_FOLDERS.find((f) => f.id === folderId);
  if (!folder) {
    throw { kind: "notFound", message: "Den Ordner gibt es nicht mehr." } satisfies CommandError;
  }
  return folder;
}

function isTaken(name: string, parentId: string | null, except: string | null): boolean {
  return DEMO_FOLDERS.some(
    (f) =>
      f.id !== except &&
      f.parentId === parentId &&
      f.name.toLowerCase() === name.toLowerCase(),
  );
}

function freeName(input: string, parentId: string | null, except: string | null): string {
  const name = input.trim();
  if (!name) {
    throw invalid("Der Ordner braucht einen Namen.");
  }
  if (isTaken(name, parentId, except)) {
    throw invalid("An dieser Stelle gibt es schon einen Ordner mit diesem Namen.");
  }
  return name;
}

function remove<T>(list: T[], gone: (item: T) => boolean): void {
  for (let i = list.length - 1; i >= 0; i--) {
    if (gone(list[i])) {
      list.splice(i, 1);
    }
  }
}
