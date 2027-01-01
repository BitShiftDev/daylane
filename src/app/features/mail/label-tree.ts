import { collator } from "../../texts/format";
import type { MailLabel } from "./mail-label-store";

/** Eine Zeile der Labels in der Ordnerleiste oder einer Auswahl. */
export interface LabelRow {
  label: MailLabel;
  /** Was vom Namen nicht schon in der Zeile darüber steht. */
  name: string;
  depth: number;
  hasChildren: boolean;
  expanded: boolean;
}

interface Placed {
  label: MailLabel;
  name: string;
  parent: MailLabel | null;
}

const byName = collator({ sensitivity: "base", numeric: true });

/** Die Teile eines Namens; ein leerer, etwa in `Ablage/`, gliedert nichts. */
function partsOf(name: string): string[] {
  const parts = name.normalize("NFC").split("/").map((part) => part.trim());
  return parts.every(Boolean) ? parts : [name.normalize("NFC")];
}

const join = (parts: readonly string[]) => parts.join("/");

/** Ob ein Label in der Leiste steht. Das geöffnete tut es immer. */
function isVisible({ id, sidebar, unreadCount }: MailLabel, openId: string | null): boolean {
  return (
    id === openId || sidebar === "show" || (sidebar === "showIfUnread" && unreadCount > 0)
  );
}

const inSidebar = (labels: readonly MailLabel[], openId: string | null) =>
  labels.filter((label) => isVisible(label, openId));

/**
 * Sucht zu jedem dieser Labels das, unter dem es steht. Gmail kennt dafür nur den Namen:
 * `Verein/Chor` liegt unter `Verein`. Fehlt ein Label dazwischen, zählt das nächste darüber, und sein Name steht dann mit in der Zeile.
 */
function place(labels: readonly MailLabel[]): Placed[] {
  const visible = labels.map((label) => ({ label, parts: partsOf(label.name) }));
  const exact = new Map(visible.map(({ label, parts }) => [join(parts), label]));
  const folded = new Map(visible.map(({ label, parts }) => [join(parts).toLowerCase(), label]));
  return visible.map(({ label, parts }) => {
    for (let length = parts.length - 1; length > 0; length--) {
      const above = join(parts.slice(0, length));
      const parent = exact.get(above) ?? folded.get(above.toLowerCase());
      if (parent) {
        return { label, name: join(parts.slice(length)), parent };
      }
    }
    return { label, name: label.name, parent: null };
  });
}

/** Ordnet die Labels als Baum nach Name und gibt die Zeilen zurück, die in der Leiste zu sehen sind. */
export function labelRows(
  labels: readonly MailLabel[],
  openId: string | null,
  collapsed: ReadonlySet<string>,
): LabelRow[] {
  return treeOf(inSidebar(labels, openId), collapsed);
}

/** Derselbe Baum mit allen Labels, auch denen, die in der Leiste fehlen. */
export function allLabelRows(
  labels: readonly MailLabel[],
  collapsed: ReadonlySet<string> = new Set(),
): LabelRow[] {
  return treeOf(labels, collapsed);
}

/** Wie viele Labels in der Leiste fehlen. */
export function hiddenCount(labels: readonly MailLabel[], openId: string | null): number {
  return labels.length - inSidebar(labels, openId).length;
}

/** Unter welchem aller Labels eines liegt, und der Rest seines Namens. */
export function placeOf(
  labels: readonly MailLabel[],
  { id, name }: MailLabel,
): { parentId: string | null; name: string } {
  const placed = place(labels).find(({ label }) => label.id === id);
  return { parentId: placed?.parent?.id ?? null, name: placed?.name ?? name };
}

function treeOf(labels: readonly MailLabel[], collapsed: ReadonlySet<string>): LabelRow[] {
  const children = new Map<string | null, Placed[]>();
  for (const placed of place(labels)) {
    const key = placed.parent?.id ?? null;
    children.set(key, [...(children.get(key) ?? []), placed]);
  }
  const rowsBelow = (id: string | null, depth: number): LabelRow[] =>
    (children.get(id) ?? [])
      .sort((a, b) => byName.compare(a.name, b.name))
      .flatMap(({ label, name }) => {
        const expanded = !collapsed.has(label.id);
        return [
          { label, name, depth, hasChildren: children.has(label.id), expanded },
          ...(expanded ? rowsBelow(label.id, depth + 1) : []),
        ];
      });
  return rowsBelow(null, 0);
}

/** Die Labels, unter denen das geöffnete steht; `all`, wenn auch ausgeblendete zu sehen sind. */
export function labelsAbove(
  labels: readonly MailLabel[],
  openId: string | null,
  all = false,
): string[] {
  const placed = place(all ? labels : inSidebar(labels, openId));
  const parents = new Map(placed.map(({ label, parent }) => [label.id, parent?.id]));
  const above: string[] = [];
  for (let id = parents.get(openId ?? ""); id !== undefined; id = parents.get(id)) {
    above.push(id);
  }
  return above;
}
