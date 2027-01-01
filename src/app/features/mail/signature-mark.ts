import { Extension, createDocument, isNodeEmpty } from "@tiptap/core";
import { Fragment, Node, Schema } from "@tiptap/pm/model";
import { EditorState, Plugin, Transaction } from "@tiptap/pm/state";

/** Eine Signatur mit dem Text, den sie beim Einsetzen hatte; in den Einstellungen kann er sich ändern. */
export interface PlacedSignature {
  id: string;
  html: string;
}

/** Was im Text einer Mail von einer Signatur steht. */
export interface TextSignature {
  /** Die unveränderte Signatur, `index` zählt die Absätze davor; `null`, wenn keine dasteht. */
  placed: (PlacedSignature & { index: number }) | null;
  /** Statt ihrer steht eine geänderte da, oder es ist nicht bekannt, ob eine dasteht. */
  changed: boolean;
  /** Es gab noch keine, und niemand hat „Keine“ gewählt: Ein anderer Absender setzt seine Vorgabe ein. */
  open: boolean;
  /** Außer der unveränderten Signatur steht nichts da. */
  alone: boolean;
}

/** Ein Text, von dem noch nicht bekannt ist, ob er mit einer Signatur endet. */
export const UNKNOWN_SIGNATURE: TextSignature = {
  placed: null,
  changed: true,
  open: false,
  alone: false,
};

/** Kennzeichnet einen Absatz als Teil einer Signatur. */
interface Mark {
  /** Für alle Absätze einer eingesetzten Signatur dasselbe Objekt. */
  source: PlacedSignature;
  part: number;
}

type State = "open" | "settled" | "changed";

interface Section {
  source: PlacedSignature;
  index: number;
  count: number;
  from: number;
  to: number;
}

const BLOCKS = ["paragraph", "bulletList", "orderedList", "blockquote", "horizontalRule"];

/**
 * Merkt sich am Absatz selbst, dass er zur Signatur gehört. Gleicher Wortlaut
 * an anderer Stelle bleibt so eigener Text, und Strg+Z bringt auch die
 * Kennzeichnung zurück. Im HTML steht davon nichts.
 */
export const SignatureMark = Extension.create({
  name: "signatureMark",

  addGlobalAttributes() {
    const hidden = { rendered: false, keepOnSplit: false, parseHTML: () => null };
    return [
      { types: BLOCKS, attributes: { signature: { ...hidden, default: null } } },
      { types: ["doc"], attributes: { signatureState: { ...hidden, default: "settled" } } },
    ];
  },

  addProseMirrorPlugins() {
    return [
      new Plugin({
        appendTransaction: (transactions, _before, state) =>
          transactions.some((tr) => tr.docChanged) ? dropStrayMarks(state) : null,
      }),
    ];
  },
});

/** Kennzeichnet beim Öffnen, was `start` über den Text sagt. */
export function restoreSignature(state: EditorState, start: TextSignature): Transaction {
  const { tr, doc, schema } = state;
  const { placed } = start;
  const marked = placed && markedContent(schema, placed);
  let next: State = start.changed ? "changed" : start.open ? "open" : "settled";
  if (placed && marked) {
    const found = matches(doc, createDocument(placed.html, schema).content, placed.index);
    next = found ? "settled" : "changed";
    if (found) {
      doc.forEach((_node, pos, i) => {
        const mark = marked.maybeChild(i - placed.index)?.attrs["signature"];
        if (mark) {
          tr.setNodeAttribute(pos, "signature", mark);
        }
      });
    }
  }
  return tr
    .setDocAttribute("signatureState", next)
    .setMeta("addToHistory", false)
    .setMeta("preventUpdate", true);
}

/**
 * Die Signatur, mit der ein fortgesetzter Entwurf endet, höchstens noch mit
 * leeren Zeilen darunter. Enthält eine die andere, zählt die längere, bei
 * gleichem Text die erste aus `saved`.
 */
export function recognizeSignature(
  { doc, schema }: EditorState,
  saved: readonly PlacedSignature[],
): TextSignature["placed"] {
  let best: TextSignature["placed"] = null;
  let bestCount = 0;
  for (const { id, html } of saved) {
    const { content } = createDocument(html, schema);
    for (let end = doc.childCount; end >= content.childCount; end--) {
      const index = end - content.childCount;
      if (content.childCount > bestCount && matches(doc, content, index)) {
        best = { id, html, index };
        bestCount = content.childCount;
      }
      if (!isNodeEmpty(doc.child(end - 1))) {
        break;
      }
    }
  }
  return best;
}

/**
 * Setzt `next` an die Stelle der unveränderten Signatur, sonst ans Ende; `null`
 * entfernt sie. Eine geänderte bleibt als eigener Text stehen. `open` wie in
 * `TextSignature`, falls danach keine dasteht. `null`, wenn sich nichts ändert.
 */
export function placeSignature(
  { doc, schema, tr }: EditorState,
  next: PlacedSignature | null,
  open: boolean,
): Transaction | null {
  const section = findSection(doc);
  if (section && next && section.source.id === next.id && section.source.html === next.html) {
    return null;
  }
  doc.descendants((node, pos) => {
    const inside = section && pos >= section.from && pos < section.to;
    if (!inside && node.attrs["signature"]) {
      tr.setNodeAttribute(pos, "signature", null);
    }
    return !inside && !node.isTextblock;
  });
  const size = doc.content.size;
  const { from, to } = section ?? { from: size, to: size };
  if (next) {
    tr.replaceWith(from, to, markedContent(schema, next));
  } else if (section) {
    // Ganz ohne Absatz geht es nicht.
    const all = from === 0 && to === size;
    tr.replaceWith(from, to, all ? createDocument("", schema).content : Fragment.empty);
  }
  const state: State = !next && open ? "open" : "settled";
  if (doc.attrs["signatureState"] !== state) {
    tr.setDocAttribute("signatureState", state);
  }
  return tr.docChanged ? tr.setMeta("preventAutolink", true) : null;
}

export function describeSignature(doc: Node): TextSignature {
  const section = findSection(doc);
  const state = doc.attrs["signatureState"] as State;
  let alone = true;
  doc.forEach((node, _pos, i) => {
    const inside = section && i >= section.index && i < section.index + section.count;
    alone &&= inside || isNodeEmpty(node);
  });
  return {
    placed: section && { ...section.source, index: section.index },
    changed: !section && !alone && (state === "changed" || hasMark(doc)),
    open: !section && state === "open",
    alone,
  };
}

/** Die unterste Signatur, deren Absätze alle noch so dastehen, wie sie eingesetzt wurden. */
function findSection(doc: Node): Section | null {
  let checked: PlacedSignature | null = null;
  for (let i = doc.childCount - 1; i >= 0; i--) {
    const source = markOf(doc.child(i))?.source;
    if (!source || source === checked) {
      continue;
    }
    checked = source;
    const content = markedContent(doc.type.schema, source);
    const count = content.childCount;
    for (let index = doc.childCount - count; index >= 0; index--) {
      if (matches(doc, content, index)) {
        const from = doc.content.content.slice(0, index).reduce((sum, n) => sum + n.nodeSize, 0);
        return { source, index, count, from, to: from + content.size };
      }
    }
  }
  return null;
}

/** Ob in `doc` ab dem Absatz `index` genau `content` steht. */
function matches(doc: Node, content: Fragment, index: number): boolean {
  return content.content.every((node, i) => doc.maybeChild(index + i)?.eq(node) ?? false);
}

/** Gekennzeichnete Absätze je eingesetzter Signatur, sonst läse jeder Tastendruck ihr HTML neu. */
const contents = new WeakMap<PlacedSignature, Fragment>();

function markedContent(schema: Schema, signature: PlacedSignature): Fragment {
  const known = contents.get(signature);
  if (known?.firstChild?.type.schema === schema) {
    return known;
  }
  const source: PlacedSignature = { id: signature.id, html: signature.html };
  const nodes = createDocument(source.html, schema).content.content.map((node, part) =>
    node.type.create({ ...node.attrs, signature: { source, part } satisfies Mark }, node.content),
  );
  const content = Fragment.from(nodes);
  contents.set(source, content);
  return content;
}

/**
 * Enter in der Signatur verdoppelt die Kennzeichnung, und ein geleerter Absatz
 * behielte sie: Was jemand dort schreibt, ist aber eigener Text.
 */
function dropStrayMarks(state: EditorState): Transaction | null {
  const { doc, tr, schema } = state;
  const seen = new Map<PlacedSignature, Set<number>>();
  let end = doc.content.size;
  for (let i = doc.childCount - 1; i >= 0; i--) {
    const node = doc.child(i);
    end -= node.nodeSize;
    const mark = markOf(node);
    if (!mark) {
      continue;
    }
    const parts = seen.get(mark.source) ?? new Set();
    seen.set(mark.source, parts);
    const original = markedContent(schema, mark.source).child(mark.part);
    if (parts.has(mark.part) || (isNodeEmpty(node) && !isNodeEmpty(original))) {
      tr.setNodeAttribute(end, "signature", null);
    }
    parts.add(mark.part);
  }
  return tr.docChanged ? tr : null;
}

function hasMark(doc: Node): boolean {
  let found = false;
  doc.descendants((node) => {
    found ||= markOf(node) !== null && !isNodeEmpty(node);
    return !found && !node.isTextblock;
  });
  return found;
}

function markOf(node: Node): Mark | null {
  return (node.attrs["signature"] as Mark | null | undefined) ?? null;
}
