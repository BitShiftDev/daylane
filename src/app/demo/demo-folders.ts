import { foldersBelow, trashedFolders } from "../features/mail/folder-tree";
import type { FolderOrigin, FolderSummary, MessageSummary } from "../features/mail/mail-api";
import type { CommandError } from "../shared/command-error";
import { say } from "./demo-text";

const ROOT = "root";

function invalid(message: string): CommandError {
  return { kind: "invalid", message };
}

/** Ordner anlegen, umbenennen und löschen im Demo-Modus, wie `sync/folder_ops.rs`. */
export class DemoFolders {
  private nextId = 1;

  constructor(
    private readonly folders: FolderSummary[],
    private readonly messages: MessageSummary[],
  ) {}

  create(parentId: string | null, name: string): string {
    const parent = parentId ?? ROOT;
    const folder: FolderSummary = {
      id: `demo-folder-${this.nextId++}`,
      parentId: parent,
      name: this.freeName(name, parent, null),
      role: null,
      unreadCount: 0,
      totalCount: 0,
      olderMissing: false,
    };
    this.folders.push(folder);
    return folder.id;
  }

  rename(folderId: string, name: string): void {
    const folder = this.find(folderId);
    folder.name = this.freeName(name, folder.parentId, folderId);
  }

  trash(folderId: string): FolderOrigin {
    const folder = this.find(folderId);
    const origin = {
      name: folder.name,
      parentId: folder.parentId === ROOT ? null : folder.parentId,
    };
    const trashId = this.folders.find((f) => f.role === "deleteditems")!.id;
    for (let n = 2; this.isTaken(folder.name, trashId, folderId); n++) {
      folder.name = `${origin.name} (${n})`;
    }
    folder.parentId = trashId;
    return origin;
  }

  restore(folderId: string, parentId: string | null, name: string): void {
    const folder = this.find(folderId);
    const parent =
      parentId !== null &&
      this.folders.some((f) => f.id === parentId) &&
      !trashedFolders(this.folders).has(parentId)
        ? parentId
        : ROOT;
    folder.name = this.freeName(name, parent, folderId);
    folder.parentId = parent;
  }

  delete(folderId: string): void {
    const gone = new Set([...foldersBelow(this.folders, folderId), folderId]);
    remove(this.folders, (f) => gone.has(f.id));
    remove(this.messages, (m) => gone.has(m.folderId));
  }

  /** Papierkorb und Junk samt den Ordnern darunter. */
  discarded(): ReadonlySet<string> {
    const roots = this.folders.filter((f) => f.role === "deleteditems" || f.role === "junkemail");
    return new Set(roots.flatMap((f) => [f.id, ...foldersBelow(this.folders, f.id)]));
  }

  private find(folderId: string): FolderSummary {
    const folder = this.folders.find((f) => f.id === folderId);
    if (!folder) {
      throw { kind: "notFound", message: say({
        de: "Den Ordner gibt es nicht mehr.",
        en: "This folder no longer exists.",
      }) } satisfies CommandError;
    }
    return folder;
  }

  private isTaken(name: string, parentId: string | null, except: string | null): boolean {
    return this.folders.some(
      (f) =>
        f.id !== except &&
        f.parentId === parentId &&
        f.name.toLowerCase() === name.toLowerCase(),
    );
  }

  private freeName(input: string, parentId: string | null, except: string | null): string {
    const name = input.trim();
    if (!name) {
      throw invalid(say({ de: "Der Ordner braucht einen Namen.", en: "The folder needs a name." }));
    }
    if (this.isTaken(name, parentId, except)) {
      throw invalid(say({
        de: "An dieser Stelle gibt es schon einen Ordner mit diesem Namen.",
        en: "There’s already a folder with this name here.",
      }));
    }
    return name;
  }
}


function remove<T>(list: T[], gone: (item: T) => boolean): void {
  for (let i = list.length - 1; i >= 0; i--) {
    if (gone(list[i])) {
      list.splice(i, 1);
    }
  }
}
