import { IconName } from "../../shared/icons/icons";
import { collator } from "../../texts/format";
import { FolderRole, FolderSummary } from "./mail-api";

/** Reihenfolge der Standardordner oben in der Liste. */
const ROLE_ORDER: readonly FolderRole[] = [
  "inbox",
  "drafts",
  "sentitems",
  "outbox",
  "archive",
  "junkemail",
  "deleteditems",
];

const ROLE_ICONS: Record<FolderRole, IconName> = {
  inbox: "inbox",
  drafts: "draft",
  sentitems: "send",
  outbox: "outbox",
  archive: "archive",
  junkemail: "junk",
  deleteditems: "trash",
};

/** Eine sichtbare Zeile der Ordnerliste. */
export interface FolderRow {
  folder: FolderSummary;
  depth: number;
  hasChildren: boolean;
  expanded: boolean;
  icon: IconName;
}

const byName = collator({ sensitivity: "base", numeric: true });

function rank(folder: FolderSummary): number {
  const index = folder.role ? ROLE_ORDER.indexOf(folder.role) : -1;
  return index === -1 ? ROLE_ORDER.length : index;
}

function compareTopLevel(a: FolderSummary, b: FolderSummary): number {
  return rank(a) - rank(b) || byName.compare(a.name, b.name);
}

/**
 * Ordnet die flache Ordnerliste als Baum und gibt die sichtbaren Zeilen zurück.
 *
 * Oben stehen die Standardordner in fester Reihenfolge, danach die übrigen
 * nach Name. Unterordner folgen ihrem Elternordner nach Name, außer der
 * Elternordner ist in `collapsed`. Ordner, deren Elternordner unbekannt ist
 * (meist die unsichtbare Wurzel des Postfachs), stehen oben.
 */
export function folderRows(
  folders: readonly FolderSummary[],
  collapsed: ReadonlySet<string>,
): FolderRow[] {
  const ids = new Set(folders.map((f) => f.id));
  const children = new Map<string, FolderSummary[]>();
  const topLevel: FolderSummary[] = [];
  for (const folder of folders) {
    if (folder.parentId !== null && ids.has(folder.parentId)) {
      const siblings = children.get(folder.parentId) ?? [];
      siblings.push(folder);
      children.set(folder.parentId, siblings);
    } else {
      topLevel.push(folder);
    }
  }

  const rows: FolderRow[] = [];
  const visit = (folder: FolderSummary, depth: number): void => {
    const own = children.get(folder.id) ?? [];
    const expanded = !collapsed.has(folder.id);
    rows.push({
      folder,
      depth,
      hasChildren: own.length > 0,
      expanded,
      icon: folder.role ? ROLE_ICONS[folder.role] : "folder",
    });
    if (expanded) {
      [...own]
        .sort((a, b) => byName.compare(a.name, b.name))
        .forEach((child) => visit(child, depth + 1));
    }
  };
  [...topLevel].sort(compareTopLevel).forEach((folder) => visit(folder, 0));
  return rows;
}

/** Ordner unter `folderId`, auch tiefer verschachtelte, ohne ihn selbst. */
export function foldersBelow(
  folders: readonly FolderSummary[],
  folderId: string,
): ReadonlySet<string> {
  const below = new Set<string>();
  const parents = [folderId];
  for (let parent = parents.pop(); parent !== undefined; parent = parents.pop()) {
    for (const { id, parentId } of folders) {
      if (parentId === parent && id !== folderId && !below.has(id)) {
        below.add(id);
        parents.push(id);
      }
    }
  }
  return below;
}

/** Gelöschte Ordner, die noch unter „Gelöschte Elemente“ liegen. */
export function trashedFolders(folders: readonly FolderSummary[]): ReadonlySet<string> {
  const trash = folders.find((f) => f.role === "deleteditems");
  return trash ? foldersBelow(folders, trash.id) : new Set();
}

/** In diese Ordner verschiebt man keine empfangenen Mails. */
const NO_TARGET_ROLES = new Set<FolderRole>(["drafts", "outbox"]);

/** Ein Ziel zum Verschieben, eingerückt nach Tiefe im Baum. */
export interface MoveTarget {
  id: string;
  label: string;
  /** Bei einem Label der ganze Name, denn in der Zeile steht nur, was darüber noch fehlt. */
  title?: string;
}

/**
 * Zielordner für empfangene Mails als Baum; ohne `own`, den Ordner, in dem sie
 * schon stehen, und ohne gelöschte Ordner.
 */
export function moveTargets(folders: readonly FolderSummary[], own: string | null): MoveTarget[] {
  const trashed = trashedFolders(folders);
  return folderRows(folders, new Set())
    .filter(
      ({ folder }) =>
        folder.id !== own &&
        !trashed.has(folder.id) &&
        !(folder.role && NO_TARGET_ROLES.has(folder.role)),
    )
    .map((r) => ({ id: r.folder.id, label: "\u2003".repeat(r.depth) + r.folder.name }));
}
