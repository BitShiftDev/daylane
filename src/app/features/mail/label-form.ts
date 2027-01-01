import { allLabelRows, placeOf } from "./label-tree";
import type { LabelColor, LabelEdit, LabelSummary, NewLabel } from "./mail-api";
import type { MailLabel } from "./mail-label-store";

/** Was im Fenster zu einem Label steht (`LabelDialog`). */
export interface LabelForm {
  name: string;
  parentId: string | null;
  color: LabelColor | null;
  sidebar: LabelSummary["sidebar"];
  inLists: boolean;
}

/** Ein Label, unter dem ein anderes liegen kann; `name` ist nach Tiefe eingerückt. */
export interface ParentChoice {
  id: string;
  name: string;
  title: string;
}

export function newForm(name: string, parentId: string | null): LabelForm {
  return { name, parentId, color: null, sidebar: "show", inLists: true };
}

export function formOf(label: MailLabel, labels: readonly MailLabel[]): LabelForm {
  const { ownColor: color, sidebar, inLists } = label;
  return { ...placeOf(labels, label), color, sidebar, inLists };
}

export function toNewLabel({ name, parentId, ...rest }: LabelForm): NewLabel {
  return { place: { parentId, name }, ...rest };
}

/** Nur, was sich geändert hat; `null`, wenn alles blieb. Was im Browser eingestellt ist, bleibt so. */
export function editOf(before: LabelForm, after: LabelForm, formerName: string): LabelEdit | null {
  const edit: LabelEdit = {};
  if (after.name.trim() !== before.name || after.parentId !== before.parentId) {
    edit.place = { parentId: after.parentId, name: after.name };
    edit.formerName = formerName;
  }
  if (!sameColor(after.color, before.color)) {
    Object.assign(edit, after.color ? { color: after.color } : { removesColor: true });
  }
  if (after.sidebar !== before.sidebar) {
    edit.sidebar = after.sidebar;
  }
  if (after.inLists !== before.inLists) {
    edit.inLists = after.inLists;
  }
  return Object.keys(edit).length > 0 ? edit : null;
}

export function sameColor(a: LabelColor | null, b: LabelColor | null): boolean {
  return a?.backgroundColor === b?.backgroundColor && a?.textColor === b?.textColor;
}

/** Labels, unter denen `moving` liegen kann: alle außer ihm selbst und denen darunter. */
export function parentChoices(
  labels: readonly MailLabel[],
  moving: string | null,
): ParentChoice[] {
  const rows = allLabelRows(labels);
  const start = rows.findIndex(({ label }) => label.id === moving);
  if (start >= 0) {
    const next = rows.findIndex((row, i) => i > start && row.depth <= rows[start].depth);
    rows.splice(start, (next < 0 ? rows.length : next) - start);
  }
  return rows.map(({ label, name, depth }) => ({
    id: label.id,
    name: "\u2003".repeat(depth) + name,
    title: label.name,
  }));
}
